//! Bounded lifecycle handling for the fixed acceptance fixture only.
//! No launch, arbitrary process control or process-tree reclamation API.
use pap_runtime::harness::{
    owned_child::{DirectChildExit, DirectChildState, OwnedDirectChild, REAP_BUDGET},
    transport::StdioTransport,
};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// The stop request is not evidence of exit. Consume only the retained
// direct child's status, within the existing absolute cleanup budget.
fn stop_and_reap(owner: &mut OwnedDirectChild) -> Result<DirectChildExit> {
    let deadline = Instant::now() + REAP_BUDGET;
    let mut state = owner
        .request_stop()
        .map_err(|e| format!("synthetic cleanup request: {e:?}"))?;
    loop {
        match state {
            DirectChildState::Reaped(exit) => return Ok(exit),
            DirectChildState::Running | DirectChildState::StopRequested => {}
            other => return Err(format!("synthetic cleanup not confirmed: {other:?}").into()),
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("synthetic cleanup deadline exceeded".into());
        }
        state = owner
            .poll_exit(remaining)
            .map_err(|e| format!("synthetic cleanup wait: {e:?}"))?;
    }
}

pub(super) fn cleanup_after_error(
    owner: &mut OwnedDirectChild,
    primary: Box<dyn std::error::Error>,
) -> Box<dyn std::error::Error> {
    // Even an observed normal exit cannot convert a failed preflight
    // into acceptance. If cleanup also fails, report both failures;
    // the disposable namespace's outer supervisor must tear it down.
    match stop_and_reap(owner) {
        Ok(_) => primary,
        Err(cleanup) => format!("{primary}; direct-child cleanup unconfirmed: {cleanup}").into(),
    }
}

fn drain_after_readiness(transport: &mut StdioTransport, deadline: Instant) -> Result<()> {
    while !transport.is_drained() {
        if Instant::now() >= deadline {
            return Err("synthetic output drain deadline".into());
        }
        let batch = transport
            .pump()
            .map_err(|e| format!("synthetic output drain: {e:?}"))?;
        if !batch.frames.is_empty() || transport.stderr_bytes() != 0 {
            return Err("unexpected output after synthetic readiness".into());
        }
    }
    Ok(())
}

pub(super) fn finish(owner: &mut OwnedDirectChild, transport: &mut StdioTransport) -> Result<()> {
    transport
        .close_input()
        .map_err(|e| format!("synthetic stdin close: {e:?}"))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    drain_after_readiness(transport, deadline)?;
    loop {
        match owner
            .poll_exit(Duration::from_millis(50))
            .map_err(|e| format!("synthetic child wait: {e:?}"))?
        {
            DirectChildState::Reaped(DirectChildExit::Exited(0)) => return Ok(()),
            DirectChildState::Running if Instant::now() < deadline => {}
            other => return Err(format!("synthetic direct child not reaped: {other:?}").into()),
        }
    }
}

pub(super) fn finish_rejected(
    owner: &mut OwnedDirectChild,
    transport: &mut StdioTransport,
) -> Result<()> {
    // The wrong-inode fixture waits for stdin EOF. Keep stdin open until
    // the actual signal exit is consumed, so natural EOF cannot pass
    // this negative test as evidence of explicit rejection cleanup.
    let exit = stop_and_reap(owner)?;
    if exit != DirectChildExit::Signaled(9) {
        return Err(format!("synthetic rejected child did not stop by SIGKILL: {exit:?}").into());
    }
    transport
        .close_input()
        .map_err(|e| format!("synthetic rejected stdin close: {e:?}"))?;
    drain_after_readiness(transport, Instant::now() + Duration::from_secs(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pap_runtime::harness::transport::TransportLimits;
    use std::process::{Command, Stdio};

    fn waiting_child() -> (OwnedDirectChild, StdioTransport) {
        let child = Command::new("/bin/cat")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut owner = OwnedDirectChild::adopt(child).unwrap();
        let transport = owner.take_transport(TransportLimits::default()).unwrap();
        (owner, transport)
    }

    #[test]
    fn rejected_child_requires_signal_exit_and_drained_output() {
        let (mut owner, mut transport) = waiting_child();
        finish_rejected(&mut owner, &mut transport).unwrap();
        assert_eq!(
            owner.state(),
            DirectChildState::Reaped(DirectChildExit::Signaled(9))
        );
        assert!(transport.is_drained());
    }

    #[test]
    fn preflight_failure_is_preserved_after_explicit_reap() {
        let (mut owner, _transport) = waiting_child();
        let error = cleanup_after_error(&mut owner, "fixed preflight rejected".into());
        assert_eq!(error.to_string(), "fixed preflight rejected");
        assert_eq!(
            owner.state(),
            DirectChildState::Reaped(DirectChildExit::Signaled(9))
        );
    }

    #[test]
    fn natural_exit_does_not_convert_rejection_to_success() {
        let mut child = Command::new("/bin/true").env_clear().spawn().unwrap();
        assert!(child.wait().unwrap().success());
        let mut owner = OwnedDirectChild::adopt(child).unwrap();
        let error = cleanup_after_error(&mut owner, "fixed preflight rejected".into());
        assert_eq!(error.to_string(), "fixed preflight rejected");
        assert_eq!(
            owner.state(),
            DirectChildState::Reaped(DirectChildExit::Exited(0))
        );
    }

    #[test]
    fn lost_wait_ownership_preserves_rejection_and_reports_unconfirmed_cleanup() {
        use rustix::io::Errno;
        use rustix::process::{
            pidfd_open, pidfd_send_signal, waitid, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions,
        };
        use std::os::fd::AsFd;

        // Only this test's own direct child. Deliberately consume the status
        // through a competing waiter to exercise the rejection boundary.
        let child = Command::new("/bin/cat")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
        let observer = pidfd_open(pid, PidfdFlags::empty()).unwrap();
        let mut owner = OwnedDirectChild::adopt(child).unwrap();
        pidfd_send_signal(&observer, Signal::KILL).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match waitid(
                WaitId::PidFd(observer.as_fd()),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG,
            ) {
                Ok(Some(_)) => break,
                Ok(None) | Err(Errno::INTR) => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("competing test waiter: {error:?}"),
            }
        }
        let error = cleanup_after_error(&mut owner, "fixed preflight rejected".into());
        assert_eq!(owner.state(), DirectChildState::OwnershipLost);
        assert_eq!(
            error.to_string(),
            "fixed preflight rejected; direct-child cleanup unconfirmed: synthetic cleanup not confirmed: OwnershipLost"
        );
    }
}

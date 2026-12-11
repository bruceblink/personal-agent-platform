use super::*;
use std::process::{Command, Stdio};
use std::thread;

fn cat() -> OwnedDirectChild {
    let child = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    OwnedDirectChild::adopt(child).unwrap()
}

fn await_exit(owner: &mut OwnedDirectChild) -> DirectChildExit {
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(exit) => return exit,
            DirectChildState::OwnershipLost => panic!("ownership lost"),
            _ if Instant::now() >= end => panic!("direct child not reaped"),
            _ => {}
        }
    }
}

#[test]
fn actual_pipe_transport_and_direct_child_normal_exit() {
    let mut owner = cat();
    assert_eq!(owner.state(), DirectChildState::Running);
    let mut transport = owner.take_transport(TransportLimits::default()).unwrap();
    assert!(matches!(
        owner.take_transport(TransportLimits::default()),
        Err(ChildError::TransportAlreadyTaken)
    ));
    let frame = b"{\"id\":1,\"result\":{}}\n".to_vec();
    transport.enqueue(frame.clone()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let mut received = 0;
    while transport.pending_bytes() != 0 || received == 0 {
        assert!(Instant::now() < end);
        received += transport.pump().unwrap().frames.len();
    }
    assert_eq!(received, 1);
    assert_eq!(transport.accepted_input_bytes(), frame.len());
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::Running)
    );
    transport.close_input().unwrap();
    assert_eq!(await_exit(&mut owner), DirectChildExit::Exited(0));
    while !transport.is_drained() {
        assert!(Instant::now() < end);
        transport.pump().unwrap();
    }
    assert_eq!(
        owner.request_stop(),
        Ok(DirectChildState::Reaped(DirectChildExit::Exited(0)))
    );
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::Reaped(DirectChildExit::Exited(0)))
    );
}

#[test]
fn real_pidfd_stop_and_reap_are_separate_from_request() {
    let mut owner = cat();
    let mut transport = owner.take_transport(TransportLimits::default()).unwrap();
    let fd = rustix::io::dup(owner.pidfd.as_ref().unwrap()).unwrap();
    let _ = owner.request_stop().unwrap();
    let deadline = owner.stop_deadline;
    let _ = owner.request_stop().unwrap();
    assert_eq!(owner.stop_deadline, deadline);
    assert_eq!(await_exit(&mut owner), DirectChildExit::Signaled(9));
    assert!(matches!(
        waitid(
            WaitId::PidFd(fd.as_fd()),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG
        ),
        Err(Errno::CHILD)
    ));
    let end = Instant::now() + Duration::from_secs(3);
    while !transport.is_drained() {
        assert!(Instant::now() < end);
        transport.pump().unwrap();
    }
}

#[test]
fn already_waited_child_keeps_cached_exit_without_pid_lookup() {
    let mut child = Command::new("/bin/true").spawn().unwrap();
    assert!(child.wait().unwrap().success());
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    assert!(owner.pidfd.is_none());
    assert_eq!(
        owner.request_stop(),
        Ok(DirectChildState::Reaped(DirectChildExit::Exited(0)))
    );
}

#[test]
fn missing_or_rejected_transport_never_releases_process_owner() {
    let child = Command::new("/bin/sleep")
        .arg("30")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    assert!(matches!(
        owner.take_transport(TransportLimits::default()),
        Err(ChildError::MissingPipes)
    ));
    owner.request_stop().unwrap();
    assert_eq!(await_exit(&mut owner), DirectChildExit::Signaled(9));
    let mut owner = cat();
    assert!(matches!(
        owner.take_transport(TransportLimits {
            wall_time: Duration::ZERO,
            ..TransportLimits::default()
        }),
        Err(ChildError::Transport(TransportError::InvalidLimits))
    ));
    assert!(matches!(
        owner.take_transport(TransportLimits::default()),
        Err(ChildError::TransportAlreadyTaken)
    ));
    // Closing the rejected transport can make cat exit normally before kill.
    owner.request_stop().unwrap();
    let _ = await_exit(&mut owner);
}

#[test]
fn deadline_expiry_keeps_handle_for_late_reap() {
    let mut owner = cat();
    // Deterministic state-boundary test: no signal sent yet; do not fake a
    // real kernel delay or claim this is a five-second shutdown measurement.
    owner.stop_deadline = Some(Instant::now());
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::ReapDeadlineExceeded)
    );
    assert!(owner.pidfd.is_some());
    owner.request_stop().unwrap();
    assert_eq!(await_exit(&mut owner), DirectChildExit::Signaled(9));
}

#[test]
fn competing_waiter_is_not_reported_as_successful_reap() {
    let mut owner = cat();
    let fd = rustix::io::dup(owner.pidfd.as_ref().unwrap()).unwrap();
    pidfd_send_signal(&fd, Signal::KILL).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        if waitid(
            WaitId::PidFd(fd.as_fd()),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG,
        )
        .unwrap()
        .is_some()
        {
            break;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::OwnershipLost)
    );
    assert_eq!(owner.request_stop(), Ok(DirectChildState::OwnershipLost));
}

#[test]
fn best_effort_drop_terminates_a_real_owned_child() {
    let owner = cat();
    let fd = rustix::io::dup(owner.pidfd.as_ref().unwrap()).unwrap();
    drop(owner);
    let mut p = [PollFd::new(&fd, PollFlags::IN)];
    let n = poll(
        &mut p,
        Some(&Timespec {
            tv_sec: 3,
            tv_nsec: 0,
        }),
    )
    .unwrap();
    assert_eq!(n, 1);
    assert!(p[0].revents().intersects(PollFlags::IN | PollFlags::HUP));
    // If a slow scheduler defeated the bounded Drop attempt, the test
    // supervisor still consumes the direct child status explicitly.
    match waitid(
        WaitId::PidFd(fd.as_fd()),
        WaitIdOptions::EXITED | WaitIdOptions::NOHANG,
    ) {
        Err(Errno::CHILD) | Ok(Some(_)) => {}
        other => panic!("drop did not leave an exited child: {other:?}"),
    }
}

#[test]
fn actual_pipe_eof_does_not_prove_child_exit_or_reclamation() {
    // A fixed test-only synthetic child closes both output pipes but
    // remains a direct child. exec replaces the shell, not a descendant.
    let child = Command::new("/bin/sh")
        .args(["-c", "exec 1>&- 2>&-; exec /bin/sleep 30"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    let mut transport = owner.take_transport(TransportLimits::default()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while !transport.is_drained() {
        assert!(Instant::now() < end);
        transport.pump().unwrap();
    }
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::Running)
    );
    owner.request_stop().unwrap();
    assert_eq!(await_exit(&mut owner), DirectChildExit::Signaled(9));
}

#[test]
fn cannot_attach_transport_to_stopping_or_reaped_owner() {
    let mut owner = cat();
    owner.request_stop().unwrap();
    assert!(matches!(
        owner.take_transport(TransportLimits::default()),
        Err(ChildError::NotRunning)
    ));
    let _ = await_exit(&mut owner);
    assert!(matches!(
        owner.take_transport(TransportLimits::default()),
        Err(ChildError::NotRunning)
    ));
}

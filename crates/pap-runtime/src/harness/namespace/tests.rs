use super::*;
use std::process::{Command, Stdio};

#[test]
fn observes_real_current_kernel_namespace_objects() {
    let observed = NamespaceSnapshot::capture_current().unwrap();
    let record = observed.to_handoff_record();
    assert_eq!(
        NamespaceSnapshot::from_trusted_handoff(&record),
        Ok(observed)
    );
    assert_eq!(NamespaceSnapshot::capture_current(), Ok(observed));
    assert_eq!(
        observed.require_distinct(observed),
        Err(NamespaceError::SharedNamespace("pid"))
    );
}

#[test]
fn every_fixed_namespace_must_differ_from_trusted_baseline() {
    let baseline = NamespaceSnapshot::capture_current().unwrap();
    let mut distinct = baseline;
    for identity in &mut distinct.0 {
        identity.inode ^= 1;
    }
    assert_eq!(distinct.require_distinct(baseline), Ok(()));
    for (index, name) in KINDS.iter().enumerate() {
        let mut mixed = distinct;
        mixed.0[index] = baseline.0[index];
        assert_eq!(
            mixed.require_distinct(baseline),
            Err(NamespaceError::SharedNamespace(name))
        );
    }
}

#[test]
fn rejects_noncanonical_truncated_and_oversized_handoffs() {
    let record = NamespaceSnapshot::capture_current()
        .unwrap()
        .to_handoff_record();
    for malformed in [
        "".to_owned(),
        format!("{record} "),
        format!("{record} 1:2"),
        record.replacen("pap-ns-v1", "pap-ns-v2", 1),
        "pap-ns-v1 1:2 1:2 1:2 1:2".to_owned(),
        "pap-ns-v1 01:2 1:2 1:2 1:2 1:2".to_owned(),
        "pap-ns-v1 1:0 1:2 1:2 1:2 1:2".to_owned(),
        "pap-ns-v1 1:+2 1:2 1:2 1:2 1:2".to_owned(),
        "pap-ns-v1 1:18446744073709551616 1:2 1:2 1:2 1:2".to_owned(),
        "a".repeat(MAX_RECORD_BYTES + 1),
    ] {
        assert_eq!(
            NamespaceSnapshot::from_trusted_handoff(&malformed),
            Err(NamespaceError::InvalidBaseline),
            "{malformed}"
        );
    }
}

#[test]
fn ordinary_process_cannot_claim_pid1_supervisor_scope() {
    let baseline = NamespaceSnapshot::capture_current().unwrap();
    assert!(matches!(
        SupervisorScope::verify_current(baseline),
        Err(NamespaceError::NotSupervisorPid1)
    ));
}

#[test]
fn actual_child_namespace_observation_uses_kernel_procfs() {
    let proc = current_procfs().unwrap();
    let expected = NamespaceSnapshot::capture_current().unwrap();
    let mut child = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let result = read_process(&proc, child.id());
    // Fixed test-only child; always close/reap before assertions.
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert_eq!(result, Ok(expected));
}

#[test]
fn owned_child_membership_failure_preserves_direct_child_owner() {
    use crate::harness::owned_child::{
        ChildError, DirectChildExit, DirectChildState, OwnedDirectChild,
    };
    use std::time::{Duration, Instant};
    let current = NamespaceSnapshot::capture_current().unwrap();
    // Internal negative fixture only: even an assembled scope cannot
    // bypass the real PID-1 recheck on an ordinary test process.
    let scope = SupervisorScope {
        baseline: current,
        current,
    };
    let child = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    assert_eq!(
        owner.verify_namespace_membership(&scope),
        Err(ChildError::Namespace(NamespaceError::NotSupervisorPid1))
    );
    assert_eq!(
        owner.poll_exit(Duration::ZERO),
        Ok(DirectChildState::Running)
    );
    owner.request_stop().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(DirectChildExit::Signaled(9)) => break,
            DirectChildState::Running | DirectChildState::StopRequested
                if Instant::now() < deadline => {}
            state => panic!("direct-child teardown failed: {state:?}"),
        }
    }
    assert_eq!(
        owner.verify_namespace_membership(&scope),
        Err(ChildError::Namespace(NamespaceError::ChildNotRunning))
    );
}

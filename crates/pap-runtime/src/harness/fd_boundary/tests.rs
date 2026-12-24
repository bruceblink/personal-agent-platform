use super::*;
use crate::harness::{
    owned_child::{DirectChildExit, DirectChildState, OwnedDirectChild},
    transport::{StdioTransport, TransportLimits},
};
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn fixture(extra: bool) -> (u32, OwnedDirectChild, StdioTransport) {
    pipe_fixture(extra.then_some(true))
}

fn pipe_fixture(inheritable: Option<bool>) -> (u32, OwnedDirectChild, StdioTransport) {
    // Sprite's test runner may pass unrelated non-CLOEXEC descriptors.
    // Clean only this synthetic child, then create one deliberate extra FD
    // for the negative case. Never change the test runner's descriptors.
    const CHILD: &str = r#"
import os, errno, sys
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
if len(sys.argv) == 2:
    fd = os.open('/dev/null', os.O_RDONLY)
    os.set_inheritable(fd, sys.argv[1] == 'inherit')
while True:
    data = os.read(0, 4096)
    if not data: break
    os.write(1, data)
"#;
    let mut cmd = Command::new("/usr/bin/python3");
    cmd.args(["-I", "-S", "-c", CHILD]).env_clear();
    if let Some(inherit) = inheritable {
        cmd.arg(if inherit { "inherit" } else { "cloexec" });
    }
    let child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    let mut io = owner.take_transport(TransportLimits::default()).unwrap();
    io.enqueue(b"{\"id\":1,\"result\":{}}\n".to_vec()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let mut frames = 0;
    while io.pending_bytes() != 0 || frames == 0 {
        assert!(Instant::now() < end);
        let batch = io.pump().unwrap();
        assert!(!batch.stdout_eof);
        frames += batch.frames.len();
    }
    assert_eq!(frames, 1);
    (pid, owner, io)
}
fn finish(mut owner: OwnedDirectChild, mut io: StdioTransport) {
    io.close_input().unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(DirectChildExit::Exited(0)) => return,
            DirectChildState::Running if Instant::now() < end => {}
            x => panic!("fixture failed: {x:?}"),
        }
    }
}
#[test]
fn pre_exec_only_allows_extra_descriptors_marked_close_on_exec() {
    for inherit in [false, true] {
        let (pid, owner, io) = pipe_fixture(Some(inherit));
        let proc = current_procfs().unwrap();
        let process = proc_directory(&proc, &pid.to_string()).unwrap();
        let observed = reject_inheritable_fds(&process);
        // At the post-exec checkpoint even a CLOEXEC extra FD is unexpected.
        let child = observe_owned_pid(pid, io.pipe_contract().unwrap());
        finish(owner, io);
        assert_eq!(child, Err(FdBoundaryError::UnexpectedDescriptor));
        if inherit {
            assert_eq!(observed, Err(FdBoundaryError::UnexpectedDescriptor));
        } else {
            assert_eq!(observed, Ok(()));
        }
    }
}

// A fixed test-only launcher. Never mutate descriptor flags in the
// parallel parent test process.
fn run_isolated_fd_test(test: &str, key: &str, mode: &str) {
    const CLEAN_EXEC: &str = r#"
import errno, os, sys
# Simulate a runner-provided inheritable descriptor even on a clean runner.
fixture_fd = os.open('/dev/null', os.O_RDONLY)
os.set_inheritable(fixture_fd, True)
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
os.execv(sys.argv[1], sys.argv[1:])
"#;
    let output = Command::new("/usr/bin/python3")
        .args(["-I", "-S", "-c", CLEAN_EXEC])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            test,
            "--nocapture",
            "--test-threads=1",
            "--color",
            "never",
        ])
        .env_clear()
        .env(key, mode)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success()
            && stdout.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"),
        "isolated FD probe {test} {mode} failed or did not run exactly one test: stdout={stdout}, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn supervisor_preflight_checks_its_own_descriptor_flags() {
    const SELF_TEST: &str =
        "harness::fd_boundary::tests::supervisor_preflight_checks_its_own_descriptor_flags";
    const MODE: &str = "PAP_FD_BOUNDARY_SELF_PROBE";

    match std::env::var(MODE).as_deref() {
        Ok("cloexec") | Ok("inheritable") => {
            let inheritable = std::env::var(MODE).unwrap() == "inheritable";
            let proc = current_procfs().unwrap();
            let process = proc_directory(&proc, &std::process::id().to_string()).unwrap();
            // The isolated fixture must start with no stray inheritable
            // descriptors; only the deliberate test descriptor may vary.
            assert_eq!(reject_inheritable_fds(&process), Ok(()));
            let descriptor =
                rustix::fs::open("/dev/null", OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty())
                    .unwrap();
            if inheritable {
                rustix::io::fcntl_setfd(&descriptor, FdFlags::empty()).unwrap();
            }

            let observed = reject_inheritable_fds(&process);

            if inheritable {
                assert_eq!(observed, Err(FdBoundaryError::UnexpectedDescriptor));
            } else {
                assert_eq!(observed, Ok(()));
            }
            // Restore the flag before the child test process exits.
            rustix::io::fcntl_setfd(&descriptor, FdFlags::CLOEXEC).unwrap();
            assert_eq!(reject_inheritable_fds(&process), Ok(()));
        }
        _ => {
            // CI and Sprite can supply non-CLOEXEC runner descriptors.
            // Normalize only a disposable fixture before exec, not the
            // supervisor or the parent Rust test process.
            for mode in ["cloexec", "inheritable"] {
                run_isolated_fd_test(SELF_TEST, MODE, mode);
            }
        }
    }
}

#[test]
fn actual_three_pipe_identities_and_directions_match() {
    let (pid, owner, io) = fixture(false);
    assert_eq!(observe_owned_pid(pid, io.pipe_contract().unwrap()), Ok(()));
    finish(owner, io);
}

#[test]
fn post_exec_stdio_check_allows_child_owned_runtime_descriptors() {
    let (pid, owner, io) = pipe_fixture(Some(false));
    let contract = io.pipe_contract().unwrap();
    assert_eq!(
        observe_owned_pid(pid, contract),
        Err(FdBoundaryError::UnexpectedDescriptor)
    );
    assert_eq!(observe_owned_standard_pipes(pid, contract), Ok(()));
    finish(owner, io);
}

#[test]
fn actual_extra_inherited_descriptor_rejected() {
    let (pid, owner, io) = fixture(true);
    assert_eq!(
        observe_owned_pid(pid, io.pipe_contract().unwrap()),
        Err(FdBoundaryError::UnexpectedDescriptor)
    );
    finish(owner, io);
}
#[test]
fn actual_wrong_pipe_contract_is_rejected() {
    let (pid, a, io) = fixture(false);
    let (_, b, other) = fixture(false);
    assert_ne!(io.pipe_contract().unwrap(), other.pipe_contract().unwrap());
    assert_eq!(
        observe_owned_pid(pid, other.pipe_contract().unwrap()),
        Err(FdBoundaryError::ChildPipeMismatch(0))
    );
    finish(a, io);
    finish(b, other);
}
#[test]
fn closed_transport_cannot_supply_a_live_pipe_contract() {
    let (_, mut owner, mut io) = fixture(false);
    io.close_input().unwrap();
    assert_eq!(
        io.pipe_contract(),
        Err(FdBoundaryError::TransportUnavailable)
    );
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(DirectChildExit::Exited(0)) => break,
            DirectChildState::Running if Instant::now() < end => {}
            x => panic!("fixture failed: {x:?}"),
        }
    }
}
#[test]
fn flags_require_exact_octal_and_unique_field() {
    assert_eq!(
        flags_from_fdinfo("pos:\t0\nflags:\t02000001\nmnt_id:\t1\n").unwrap() & OFlags::ACCMODE,
        OFlags::WRONLY
    );
    for bad in [
        "",
        "flags: 08",
        "flags: +1",
        "flags: 1\nflags: 1",
        "flags: 7777777777777777",
        "flags: ",
    ] {
        assert_eq!(flags_from_fdinfo(bad), Err(FdBoundaryError::InvalidFdinfo));
    }
}

#[test]
fn prepared_stdio_rejects_changed_pairing_and_flags() {
    const MODE: &str = "PAP_PREPARED_STDIO_PROBE";
    const TEST: &str =
        "harness::fd_boundary::tests::prepared_stdio_rejects_changed_pairing_and_flags";
    if std::env::var(MODE).as_deref() != Ok("run") {
        run_isolated_fd_test(TEST, MODE, "run");
        return;
    }
    let mut pipes = PreparedStdio::allocate().unwrap();
    assert_eq!(pipes.verify_endpoints(), Ok(()));
    pipes.child.swap(1, 2);
    assert_eq!(
        pipes.verify_endpoints(),
        Err(FdBoundaryError::ChildPipeMismatch(1))
    );
    pipes.child.swap(1, 2);
    rustix::io::fcntl_setfd(&pipes.child[0], FdFlags::empty()).unwrap();
    assert_eq!(
        pipes.verify_endpoints(),
        Err(FdBoundaryError::ChildPipeMismatch(0))
    );
    rustix::io::fcntl_setfd(&pipes.child[0], FdFlags::CLOEXEC).unwrap();
    assert_eq!(pipes.verify_endpoints(), Ok(()));
    pipes.parent.swap(1, 2);
    assert_eq!(
        pipes.verify_endpoints(),
        Err(FdBoundaryError::ParentPipeMismatch)
    );
    pipes.parent.swap(1, 2);
    assert_eq!(pipes.verify_endpoints(), Ok(()));
}

fn prepared_fixture() -> (u32, OwnedDirectChild, PreparedParentStdio) {
    let (parent, [input, output, errors]) = PreparedStdio::allocate().unwrap().split().unwrap();
    const CHILD: &str = r#"
import errno, os
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
os.write(2, b'ready')
data = os.read(0, 4096)
if data:
    os.write(1, data)
    os.write(2, b'probe')
while os.read(0, 4096): pass
"#;
    let child = Command::new("/usr/bin/python3")
        .args(["-I", "-S", "-c", CHILD])
        .env_clear()
        .stdin(input)
        .stdout(output)
        .stderr(errors)
        .spawn()
        .unwrap();
    let pid = child.id();
    let owner = OwnedDirectChild::adopt(child).unwrap();
    // The fixed ordinary fixture proves readiness before attempting binding.
    // This does not supply a production readiness protocol.
    let fd = &parent.parent[2];
    rustix::fs::fcntl_setfl(fd, fcntl_getfl(fd).unwrap() | OFlags::NONBLOCK).unwrap();
    let mut ready = [0u8; 5];
    let mut offset = 0;
    let end = Instant::now() + Duration::from_secs(3);
    while offset < ready.len() {
        assert!(Instant::now() < end);
        match rustix::io::read(fd, &mut ready[offset..]) {
            Ok(0) => panic!("fixture readiness closed"),
            Ok(n) => offset += n,
            Err(Errno::AGAIN | Errno::INTR) => std::thread::sleep(Duration::from_millis(1)),
            Err(e) => panic!("fixture readiness: {e}"),
        }
    }
    assert_eq!(&ready, b"ready");
    (pid, owner, parent)
}

#[test]
fn prepared_stdio_preserves_actual_child_pipe_identity_and_eof() {
    let (pid, mut owner, parent) = prepared_fixture();
    let contract = parent.contract;
    let mut io = owner
        .take_prepared_transport_for_fixture(parent, TransportLimits::default())
        .unwrap();
    assert_eq!(io.pipe_contract().unwrap(), contract);
    let (spare, streams) = PreparedStdio::allocate().unwrap().split().unwrap();
    drop(streams);
    assert!(matches!(
        owner.take_prepared_transport_for_fixture(spare, TransportLimits::default()),
        Err(crate::harness::owned_child::ChildError::TransportAlreadyTaken)
    ));
    io.enqueue(b"{\"id\":1,\"result\":{}}\n".to_vec()).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    let mut frames = 0;
    while io.pending_bytes() != 0 || frames == 0 || io.stderr_bytes() != 5 {
        assert!(Instant::now() < end);
        let batch = io.pump().unwrap();
        assert!(!batch.stdout_eof);
        frames += batch.frames.len();
    }
    assert_eq!(frames, 1);
    assert_eq!(observe_owned_pid(pid, contract), Ok(()));
    finish(owner, io);
}

#[test]
fn prepared_handoff_wrong_child_rejects_without_releasing_owner() {
    use crate::harness::owned_child::ChildError;
    let (_, mut first, first_parent) = prepared_fixture();
    let (_, mut second, second_parent) = prepared_fixture();
    assert!(matches!(
        first.take_prepared_transport_for_fixture(second_parent, TransportLimits::default()),
        Err(ChildError::FdBoundary(FdBoundaryError::ChildPipeMismatch(
            0
        )))
    ));
    assert!(matches!(
        first.take_prepared_transport_for_fixture(first_parent, TransportLimits::default()),
        Err(ChildError::TransportAlreadyTaken)
    ));
    for owner in [&mut first, &mut second] {
        owner.request_stop().unwrap();
        let end = Instant::now() + Duration::from_secs(3);
        loop {
            match owner.poll_exit(Duration::from_millis(50)).unwrap() {
                DirectChildState::Reaped(_) => break,
                DirectChildState::OwnershipLost => panic!("fixture child ownership lost"),
                _ if Instant::now() >= end => panic!("fixture child not reaped"),
                _ => {}
            }
        }
    }
}

#[test]
fn prepared_readiness_observes_without_consuming_and_rejects_early_error() {
    let pipes = PreparedStdio::allocate().unwrap();
    let PreparedStdio {
        parent,
        child,
        contract,
    } = pipes;
    let parent = PreparedParentStdio { parent, contract };
    let [input, output, errors] = child;
    assert_eq!(parent.poll_stdout_inner(Duration::ZERO), Ok(false));
    assert_eq!(rustix::io::write(&output, b"x").unwrap(), 1);
    assert_eq!(parent.poll_stdout_inner(Duration::ZERO), Ok(true));
    let mut data = [0];
    assert_eq!(rustix::io::read(&parent.parent[1], &mut data).unwrap(), 1);
    assert_eq!(&data, b"x");
    assert_eq!(parent.poll_stdout_inner(Duration::ZERO), Ok(false));
    assert_eq!(rustix::io::write(&errors, b"e").unwrap(), 1);
    assert_eq!(
        parent.poll_stdout_inner(Duration::ZERO),
        Err(FdBoundaryError::PreflightStreamUnexpected)
    );
    assert_eq!(rustix::io::read(&parent.parent[2], &mut data).unwrap(), 1);
    drop(output);
    // A concurrent fork may transiently retain a CLOEXEC writer until
    // exec, and an interrupted poll can return no readiness. Require the
    // actual HUP/error within a fixed deadline, not an immediate HUP.
    // Readable data or any other error is still a regression.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(Instant::now() < deadline, "stdout closure not observed");
        match parent.poll_stdout_inner(Duration::from_millis(20)) {
            Err(FdBoundaryError::PreflightStreamUnexpected) => break,
            Ok(false) => continue,
            other => panic!("unexpected stdout closure observation: {other:?}"),
        }
    }
    drop(input);
    drop(errors);
}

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
            for mode in ["cloexec", "inheritable"] {
                let output = Command::new("/usr/bin/python3")
                    .args(["-I", "-S", "-c", CLEAN_EXEC])
                    .arg(std::env::current_exe().unwrap())
                    .args(["--exact", SELF_TEST, "--nocapture", "--test-threads=1"])
                    .env_clear()
                    .env(MODE, mode)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "isolated self-FD probe {mode} failed: stdout={}, stderr={}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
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

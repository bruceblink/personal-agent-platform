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
    // Sprite's test runner may pass unrelated non-CLOEXEC descriptors.
    // Clean only this synthetic child, then create one deliberate extra FD
    // for the negative case. Never change the test runner's descriptors.
    const CLEAN: &str = r#"
import os, errno
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
while True:
    data = os.read(0, 4096)
    if not data: break
    os.write(1, data)
"#;
    const EXTRA: &str = r#"
import os, errno
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
fd = os.open('/dev/null', os.O_RDONLY)
os.set_inheritable(fd, True)
while True:
    data = os.read(0, 4096)
    if not data: break
    os.write(1, data)
"#;
    let mut cmd = Command::new("/usr/bin/python3");
    cmd.args(["-I", "-S", "-c", if extra { EXTRA } else { CLEAN }])
        .env_clear();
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

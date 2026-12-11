use super::*;
use crate::harness::owned_child::{DirectChildExit, DirectChildState, OwnedDirectChild};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[test]
fn actual_outer_root_record_roundtrip_and_shared_root_rejection() {
    let outer = OuterRoot::capture_current().unwrap();
    assert_eq!(
        OuterRoot::from_trusted_handoff(&outer.to_handoff_record()),
        Ok(outer)
    );
    assert_eq!(
        root_identity(&current_root().unwrap(), outer),
        Err(RootScopeError::SharedOuterRoot)
    );
}
#[test]
fn reject_malformed_outer_record() {
    for raw in [
        "",
        "pap-root-v2 1:2:3",
        "pap-root-v1 1:2:0",
        "pap-root-v1 01:2:3",
        "pap-root-v1 1:2:3:4",
        "pap-root-v1 4294967296:2:3",
        "pap-root-v1 1:2:18446744073709551616",
        "pap-root-v1 1:2:3 ",
    ] {
        assert_eq!(
            OuterRoot::from_trusted_handoff(raw),
            Err(RootScopeError::InvalidRecord)
        );
    }
    assert_eq!(
        OuterRoot::from_trusted_handoff(&"x".repeat(MAX_RECORD + 1)),
        Err(RootScopeError::InvalidRecord)
    );
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "pap-root-scope-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn actual_child_root_cwd_and_identity_mismatch() {
    let fixture = Fixture::new();
    let child = Command::new("/bin/cat")
        .current_dir(&fixture.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    let mut io = owner
        .take_transport(crate::harness::transport::TransportLimits::default())
        .unwrap();
    let root = observe(current_root().unwrap()).unwrap().0;
    let expected_work = observe(
        open(
            &fixture.0,
            OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap(),
    )
    .unwrap()
    .0;
    assert_eq!(verify_process(pid, root, expected_work), Ok(()));
    assert_eq!(
        verify_process(pid, expected_work, expected_work),
        Err(RootScopeError::ChildRootMismatch)
    );
    assert_eq!(
        verify_process(pid, root, root),
        Err(RootScopeError::ChildWorkingDirectoryMismatch)
    );
    io.close_input().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(DirectChildExit::Exited(0)) => break,
            DirectChildState::Running if Instant::now() < deadline => {}
            x => panic!("fixture failed to exit: {x:?}"),
        }
    }
}
#[test]
fn ordinary_directory_cannot_claim_private_root() {
    let f = Fixture::new();
    let fd = open(
        &f.0,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    assert_eq!(
        root_identity(&fd, OuterRoot::capture_current().unwrap()),
        Err(RootScopeError::InvalidRootMount)
    );
}
#[test]
fn work_lookup_rejects_symlink_and_missing_directory() {
    let f = Fixture::new();
    let fd = open(
        &f.0,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    assert!(work_directory(&fd).is_err());
    std::os::unix::fs::symlink("/", f.0.join("work")).unwrap();
    assert!(work_directory(&fd).is_err());
}

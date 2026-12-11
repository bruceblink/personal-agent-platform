use super::*;
const GOOD: &str = "40 1 0:12 / / rw,nosuid,nodev,noexec - tmpfs tmpfs rw,size=131072k\n41 40 0:13 / /opt/codex-package ro,nosuid,nodev,noexec - tmpfs tmpfs ro,size=786432k\n42 40 0:14 / /proc rw,nosuid,nodev,noexec - proc proc rw\n";

fn check(input: &str) -> Result<(), MountAllowlistError> {
    verify_policy(&parse_table_for(input, &FIXED_PATHS)?)
}

#[test]
fn fixed_package_mount_requires_noexec_and_superblock_ro() {
    assert_eq!(check(GOOD), Ok(()));
    assert_eq!(
        check(&GOOD.replace("tmpfs tmpfs ro,size=786432k", "tmpfs tmpfs rw,size=786432k")),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("ro,nosuid,nodev,noexec", "ro,nosuid,nodev")),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("rw,nosuid,nodev,noexec", "rw,nosuid,nodev")),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
}

#[test]
fn rejects_host_interpreter_mount_and_mismatched_paths() {
    assert_eq!(
        check(&format!(
            "{GOOD}43 40 8:1 /usr /usr ro,nosuid,nodev - ext4 disk rw\n"
        )),
        Err(MountAllowlistError::UnexpectedMount)
    );
    assert_eq!(
        check(&GOOD.replace("/opt/codex-package", "/usr")),
        Err(MountAllowlistError::UnexpectedMount)
    );
    assert_eq!(
        check(&GOOD.replace("/ /opt/codex-package", "/nested /opt/codex-package")),
        Err(MountAllowlistError::FilesystemMismatch)
    );
}

#[test]
fn rejects_alias_and_wrong_package_filesystem() {
    assert_eq!(
        check(&GOOD.replace("0:13 / /opt", "0:12 / /opt")),
        Err(MountAllowlistError::DuplicateMount)
    );
    assert_eq!(
        check(&GOOD.replace("tmpfs tmpfs ro", "ext4 disk ro")),
        Err(MountAllowlistError::FilesystemMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("41 40", "41 42")),
        Err(MountAllowlistError::TopologyMismatch)
    );
}

#[test]
fn ordinary_current_root_does_not_match_frozen_profile() {
    let info = read_mountinfo(std::process::id()).unwrap();
    assert!(check(&info).is_err());
}

#[test]
fn fixed_root_budget_rejects_overflow_and_different_bounds() {
    assert_eq!(verify_root_budget(32768, 4096, 256), Ok(()));
    for (blocks, bytes, inodes) in [
        (u64::MAX, 4096, 256),
        (32767, 4096, 256),
        (32769, 4096, 256),
        (32768, 4096, 0),
        (32768, 4096, 257),
    ] {
        assert_eq!(
            verify_root_budget(blocks, bytes, inodes),
            Err(MountAllowlistError::RootBudgetMismatch)
        );
    }
}

#[test]
fn real_directory_entries_must_match_fixed_root_and_opt_names() {
    use rustix::fs::open;
    use std::fs;
    use std::os::unix::fs::DirBuilderExt;
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("pap-frozen-shape-{}-{now}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let fixture = Cleanup(path);
    let root = open(
        &fixture.0,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    assert_eq!(
        require_names(&root, ["work", "opt", "proc"]),
        Err(MountAllowlistError::MissingRootEntry)
    );
    for name in ["work", "opt", "proc"] {
        fs::create_dir(fixture.0.join(name)).unwrap();
    }
    assert_eq!(require_names(&root, ["work", "opt", "proc"]), Ok(()));
    fs::create_dir(fixture.0.join("usr")).unwrap();
    assert_eq!(
        require_names(&root, ["work", "opt", "proc"]),
        Err(MountAllowlistError::UnexpectedRootEntry)
    );
    fs::remove_dir(fixture.0.join("usr")).unwrap();
    let opt = open(
        fixture.0.join("opt"),
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    fs::create_dir(fixture.0.join("opt/codex-package")).unwrap();
    assert_eq!(require_names(&opt, ["codex-package"]), Ok(()));
    fs::write(fixture.0.join("opt/unexpected"), b"fixture").unwrap();
    assert_eq!(
        require_names(&opt, ["codex-package"]),
        Err(MountAllowlistError::UnexpectedRootEntry)
    );
}

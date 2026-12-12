use super::*;

const GOOD: &str = concat!(
    "40 1 0:12 / / rw,nosuid,nodev,noexec - tmpfs tmpfs rw,size=131072k\n",
    "41 40 0:13 / /opt/codex-package ro,nosuid,nodev,noexec - tmpfs tmpfs ro,size=786432k\n",
    "42 40 0:14 / /proc rw,nosuid,nodev,noexec - proc proc rw\n",
    "43 40 0:13 / /opt/pap-exec ro,nosuid,nodev,noexec - tmpfs tmpfs ro,size=786432k\n",
    "44 43 0:13 /bin/codex /opt/pap-exec/bin/codex ro,nosuid,nodev - tmpfs tmpfs ro,size=786432k\n",
    "45 43 0:13 /bin/codex-exec-server /opt/pap-exec/bin/codex-exec-server ro,nosuid,nodev - tmpfs tmpfs ro,size=786432k\n",
    "46 43 0:13 /codex-resources/bwrap /opt/pap-exec/codex-resources/bwrap ro,nosuid,nodev - tmpfs tmpfs ro,size=786432k\n",
);

fn records(info: &str) -> Result<[MountRecord<'_>; 7], MountAllowlistError> {
    let mut slots: [Option<MountRecord<'_>>; 7] = [None; 7];
    for line in info.lines() {
        let record = parse_line(line)?;
        let index = FIXED_PATHS
            .iter()
            .position(|path| *path == record.path)
            .ok_or(MountAllowlistError::UnexpectedMount)?;
        if slots[index].replace(record).is_some() {
            return Err(MountAllowlistError::DuplicateMount);
        }
    }
    slots
        .map(|record| record.ok_or(MountAllowlistError::MissingMount))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| MountAllowlistError::MissingMount)
}

fn check(info: &str) -> Result<(), MountAllowlistError> {
    let records = records(info)?;
    verify_policy(&records)?;
    verify_topology(&records)
}

#[test]
fn original_package_and_alias_stay_noexec_while_only_three_files_are_exec() {
    assert_eq!(check(GOOD), Ok(()));
    assert_eq!(
        check(&GOOD.replace("tmpfs tmpfs ro,size=786432k", "tmpfs tmpfs rw,size=786432k")),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
    assert_eq!(
        check(&GOOD.replace(
            "ro,nosuid,nodev,noexec - tmpfs tmpfs ro",
            "ro,nosuid,nodev - tmpfs tmpfs ro"
        )),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
    assert_eq!(
        check(&GOOD.replace(
            "/opt/pap-exec/bin/codex ro,nosuid,nodev -",
            "/opt/pap-exec/bin/codex ro,nosuid,nodev,noexec -"
        )),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
    assert_eq!(
        check(&GOOD.replace(
            "/opt/pap-exec/bin/codex ro,nosuid,nodev -",
            "/opt/pap-exec/bin/codex rw,nosuid,nodev -"
        )),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
}

#[test]
fn rejects_host_interpreter_extra_mount_and_wrong_paths() {
    assert_eq!(
        check(&format!(
            "{GOOD}47 40 8:1 /usr /usr ro,nosuid,nodev - ext4 disk ro\n"
        )),
        Err(MountAllowlistError::UnexpectedMount)
    );
    assert_eq!(
        check(&GOOD.replace("/opt/pap-exec", "/usr")),
        Err(MountAllowlistError::UnexpectedMount)
    );
    assert_eq!(
        check(&GOOD.replace(
            "/codex-resources/bwrap /opt/pap-exec",
            "/tmp/bwrap /opt/pap-exec"
        )),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
}

#[test]
fn rejects_duplicate_mounts_wrong_filesystems_and_wrong_parent_ids() {
    assert_eq!(
        check(&format!(
            "{GOOD}48 40 0:13 / /opt/pap-exec ro,nosuid,nodev,noexec - tmpfs tmpfs ro\n"
        )),
        Err(MountAllowlistError::DuplicateMount)
    );
    assert_eq!(
        check(&GOOD.replace("44 43 0:13", "44 43 8:1")),
        Err(MountAllowlistError::IdentityMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("44 43", "44 40")),
        Err(MountAllowlistError::TopologyMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("tmpfs tmpfs ro,size=786432k", "ext4 disk ro,size=786432k")),
        Err(MountAllowlistError::MountFlagsMismatch)
    );
}

#[test]
fn ordinary_current_root_does_not_match_fixed_execution_profile() {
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
fn root_and_opt_names_are_exact() {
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
    fs::create_dir(fixture.0.join("opt/pap-exec")).unwrap();
    assert_eq!(require_names(&opt, ["codex-package", "pap-exec"]), Ok(()));
    fs::write(fixture.0.join("opt/unexpected"), b"fixture").unwrap();
    assert_eq!(
        require_names(&opt, ["codex-package", "pap-exec"]),
        Err(MountAllowlistError::UnexpectedRootEntry)
    );
}

#[test]
fn running_app_server_requires_exact_file_mount_identity() {
    assert_eq!(
        format!("/opt/pap-exec/{}", FILE_PATHS[0]),
        crate::harness::app_server_launch::APP_SERVER_PATH
    );

    let expected = ExecutableFileIdentity {
        device: (0, 13),
        inode: 101,
        mount: 44,
        uid: 0,
        gid: 0,
        mode: 0o555,
        links: 1,
        size: 1024,
    };
    assert_eq!(match_app_server_identity(expected, expected), Ok(()));
    // Same backing inode reached via the original noexec mount or via
    // an unapproved bind alias is not the approved executable mount.
    for other in [
        ExecutableFileIdentity {
            mount: 41,
            ..expected
        },
        ExecutableFileIdentity {
            mount: 99,
            ..expected
        },
        ExecutableFileIdentity {
            inode: 102,
            ..expected
        },
        ExecutableFileIdentity {
            device: (0, 14),
            ..expected
        },
        ExecutableFileIdentity {
            size: 1025,
            ..expected
        },
        ExecutableFileIdentity {
            uid: 65534,
            ..expected
        },
        ExecutableFileIdentity {
            gid: 65534,
            ..expected
        },
        ExecutableFileIdentity {
            links: 2,
            ..expected
        },
        ExecutableFileIdentity {
            mode: 0o755,
            ..expected
        },
    ] {
        assert_eq!(
            match_app_server_identity(expected, other),
            Err(MountAllowlistError::IdentityMismatch)
        );
    }
}

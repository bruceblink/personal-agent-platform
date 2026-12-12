use super::*;
const GOOD:&str="40 1 0:12 / / rw,nosuid,nodev - tmpfs tmpfs rw,size=131072k\n41 40 8:1 /usr /usr ro,nosuid,nodev - ext4 /dev/sda1 rw\n42 40 0:13 / /proc rw,nosuid,nodev,noexec - proc proc rw\n";
fn check(info: &str) -> Result<(), MountAllowlistError> {
    verify_record_policy(&parse_table(info)?, false)
}
#[test]
fn fixed_three_mounts_and_readonly_bind() {
    assert_eq!(check(GOOD), Ok(()));
    assert_eq!(check(&GOOD.replace("/usr /usr", "/ /usr")), Ok(()));
}
#[test]
fn unexpected_duplicate_missing_and_alias_rejected() {
    assert_eq!(
        check(&format!("{GOOD}43 40 0:14 / /extra rw - tmpfs tmpfs rw\n")),
        Err(MountAllowlistError::UnexpectedMount)
    );
    assert_eq!(
        check(&format!(
            "{GOOD}43 40 0:14 / /usr ro,nosuid,nodev - tmpfs tmpfs rw\n"
        )),
        Err(MountAllowlistError::DuplicateMount)
    );
    assert_eq!(
        check(&GOOD.replace(
            "42 40 0:13 / /proc rw,nosuid,nodev,noexec - proc proc rw\n",
            ""
        )),
        Err(MountAllowlistError::MissingMount)
    );
    assert_eq!(
        check(&GOOD.replace("8:1 /usr", "0:12 /usr")),
        Err(MountAllowlistError::DuplicateMount)
    );
    assert_eq!(
        check(&GOOD.replace("41 40", "42 40")),
        Err(MountAllowlistError::DuplicateMount)
    );
}
#[test]
fn parent_and_propagation_must_match() {
    assert_eq!(
        check(&GOOD.replace("41 40", "41 42")),
        Err(MountAllowlistError::TopologyMismatch)
    );
    assert_eq!(
        check(&GOOD.replace(
            "rw,nosuid,nodev - tmpfs",
            "rw,nosuid,nodev shared:3 - tmpfs"
        )),
        Err(MountAllowlistError::PropagationNotPrivate)
    );
    assert_eq!(
        check(&GOOD.replace("ro,nosuid,nodev - ext4", "ro,nosuid,nodev master:3 - ext4")),
        Err(MountAllowlistError::PropagationNotPrivate)
    );
}
#[test]
fn mount_and_superblock_flags_checked_separately() {
    for (old, new) in [
        ("ro,nosuid,nodev - ext4", "rw,nosuid,nodev - ext4"),
        ("ro,nosuid,nodev - ext4", "ro,nodev - ext4"),
        ("rw,nosuid,nodev,noexec - proc", "rw,nosuid,nodev - proc"),
        ("tmpfs tmpfs rw", "tmpfs tmpfs ro"),
        ("proc proc rw", "proc proc ro"),
        ("ro,nosuid,nodev - ext4", "ro,rw,nosuid,nodev - ext4"),
    ] {
        assert_eq!(
            check(&GOOD.replace(old, new)),
            Err(MountAllowlistError::MountFlagsMismatch)
        );
    }
}
#[test]
fn malformed_or_wrong_filesystem_rejected() {
    for text in [
        "",
        "bad record",
        "040 1 0:12 / / rw - tmpfs tmpfs rw",
        "40 1 0:4294967296 / / rw - tmpfs tmpfs rw",
    ] {
        assert!(check(text).is_err());
    }
    assert_eq!(
        check(&GOOD.replace("proc proc rw", "sysfs proc rw")),
        Err(MountAllowlistError::FilesystemMismatch)
    );
    assert_eq!(
        check(&GOOD.replace("/usr /usr", "/home /usr")),
        Err(MountAllowlistError::FilesystemMismatch)
    );
}
#[test]
fn kernel_mountinfo_from_actual_process_is_readable_but_not_assumed_allowed() {
    let data = read_mountinfo(std::process::id()).unwrap();
    assert!(!data.is_empty());
    // The ordinary test process has not entered the fixed synthetic root.
    assert!(parse_table(&data).is_err());
}

#[test]
fn frozen_root_requires_readonly_mount_and_superblock_without_relaxing_legacy() {
    let frozen = GOOD
        .replace(" / / rw,nosuid,nodev", " / / ro,nosuid,nodev")
        .replace("tmpfs tmpfs rw", "tmpfs tmpfs ro");
    let check_frozen = |info: &str| verify_record_policy(&parse_table(info)?, true);
    assert_eq!(check_frozen(&frozen), Ok(()));
    assert_eq!(check(&frozen), Err(MountAllowlistError::MountFlagsMismatch));
    for bad in [
        GOOD.to_owned(),
        frozen.replace("tmpfs tmpfs ro", "tmpfs tmpfs rw"),
        frozen.replace(" / / ro,nosuid,nodev", " / / rw,nosuid,nodev"),
        frozen.replace(" / / ro,nosuid,nodev", " / / ro,nosuid,nodev,noexec"),
        frozen.replace(" / / ro,nosuid,nodev", " / / ro,nodev"),
    ] {
        assert_eq!(
            check_frozen(&bad),
            Err(MountAllowlistError::MountFlagsMismatch)
        );
    }
}

use super::*;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const META: &str = r#"{"layoutVersion":1,"target":"x86_64-unknown-linux-musl","variant":"codex","version":"0.167.0","entrypoint":"bin/codex","execServer":"bin/codex-exec-server","resourcesDir":"codex-resources","pathDir":"codex-path"}"#;
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let parent = std::env::temp_dir();
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = parent.join(format!("pap-package-{}-{n}", std::process::id()));
            match fs::create_dir(&root) {
                Ok(()) => {
                    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
                    let fixture = Self(root);
                    fs::create_dir(fixture.0.join("bin")).unwrap();
                    fs::create_dir(fixture.0.join("codex-resources")).unwrap();
                    fs::write(fixture.0.join("codex-package.json"), META).unwrap();
                    for path in [
                        "bin/codex",
                        "bin/codex-exec-server",
                        "codex-resources/bwrap",
                    ] {
                        let p = fixture.0.join(path);
                        fs::write(&p, b"abc").unwrap();
                        fs::set_permissions(p, fs::Permissions::from_mode(0o500)).unwrap();
                    }
                    return fixture;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }

    fn dir(&self) -> OwnedFd {
        File::open(&self.0).unwrap().into()
    }

    fn file(&self, path: &str) -> File {
        File::open(self.0.join(path)).unwrap()
    }

    fn verify_synthetic(&self) -> Result<VerifiedEntrypointDigests, PackageError> {
        verify_entrypoints(
            self.dir(),
            ExpectedDigests {
                codex: ABC_SHA256,
                exec_server: ABC_SHA256,
                bwrap: ABC_SHA256,
            },
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn sha256_known_vector_and_exact_size_bound() {
    let f = Fixture::new();
    assert_eq!(verify_file(f.file("bin/codex"), 3, true, ABC_SHA256), Ok(3));
    assert_eq!(
        verify_file(f.file("bin/codex"), 2, true, ABC_SHA256),
        Err(PackageError::FileTooLarge)
    );
    assert_eq!(
        verify_pinned_archive(f.file("bin/codex")),
        Err(PackageError::DigestMismatch)
    );
}

#[test]
fn archive_hash_reads_from_byte_zero() {
    let f = Fixture::new();
    let mut file = f.file("bin/codex");
    file.seek(SeekFrom::Start(1)).unwrap();
    assert_eq!(verify_file(file, 3, false, ABC_SHA256), Ok(3));
}

#[test]
fn fixture_checks_all_three_but_cannot_pass_production_identity() {
    let f = Fixture::new();
    assert_eq!(f.verify_synthetic().unwrap().executable_sizes(), [3, 3, 3]);
    assert_eq!(
        verify_pinned_entrypoints(f.dir()),
        Err(PackageError::DigestMismatch)
    );
}

fn replace(path: &Path, data: &[u8], mode: u32) {
    fs::remove_file(path).unwrap();
    fs::write(path, data).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn every_companion_digest_is_independently_required() {
    for path in [
        "bin/codex",
        "bin/codex-exec-server",
        "codex-resources/bwrap",
    ] {
        let f = Fixture::new();
        replace(&f.0.join(path), b"abd", 0o500);
        assert_eq!(
            f.verify_synthetic(),
            Err(PackageError::DigestMismatch),
            "{path}"
        );
    }
}

#[test]
fn executable_mode_and_nonempty_regular_file_required() {
    let f = Fixture::new();
    fs::set_permissions(f.0.join("bin/codex"), fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(f.verify_synthetic(), Err(PackageError::MissingExecuteBit));
    replace(&f.0.join("bin/codex"), b"", 0o500);
    assert_eq!(f.verify_synthetic(), Err(PackageError::InvalidFile));
}

#[test]
fn metadata_exact_layout_version_paths_and_duplicate_fields() {
    for wrong in [
        META.replace("0.167.0", "0.167.1"),
        META.replace("bin/codex\"", "../codex\""),
        META.replace("x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"),
        META.replace("\"layoutVersion\":1", "\"layoutVersion\":2"),
        META.replace(
            "\"layoutVersion\":1",
            "\"layoutVersion\":1,\"layoutVersion\":1",
        ),
        META.replace("\"layoutVersion\":1", "\"layoutVersion\":1,\"extra\":1"),
    ] {
        let f = Fixture::new();
        fs::write(f.0.join("codex-package.json"), wrong).unwrap();
        assert_eq!(f.verify_synthetic(), Err(PackageError::InvalidMetadata));
    }
}

#[test]
fn metadata_byte_limit_and_missing_file() {
    let f = Fixture::new();
    fs::write(
        f.0.join("codex-package.json"),
        vec![b'x'; MAX_METADATA_BYTES as usize + 1],
    )
    .unwrap();
    assert_eq!(f.verify_synthetic(), Err(PackageError::FileTooLarge));
    fs::remove_file(f.0.join("codex-package.json")).unwrap();
    assert!(matches!(
        f.verify_synthetic(),
        Err(PackageError::Io(io::ErrorKind::NotFound))
    ));
}

#[test]
fn symlink_file_and_directory_are_not_followed() {
    let f = Fixture::new();
    fs::rename(f.0.join("bin/codex"), f.0.join("other")).unwrap();
    symlink("../other", f.0.join("bin/codex")).unwrap();
    assert!(f.verify_synthetic().is_err());
    let f = Fixture::new();
    fs::rename(f.0.join("bin"), f.0.join("actual-bin")).unwrap();
    symlink("actual-bin", f.0.join("bin")).unwrap();
    assert!(f.verify_synthetic().is_err());
}

#[test]
fn nonregular_input_rejected_before_reading() {
    let f = Fixture::new();
    assert_eq!(
        verify_pinned_archive(File::open(&f.0).unwrap()),
        Err(PackageError::InvalidFile)
    );
    assert_eq!(
        verify_pinned_entrypoints(f.file("bin/codex").into()),
        Err(PackageError::InvalidDirectory)
    );
    fs::remove_file(f.0.join("bin/codex")).unwrap();
    rustix::fs::mknodat(
        f.dir(),
        "bin/codex",
        FileType::Fifo,
        Mode::RUSR | Mode::WUSR,
        0,
    )
    .unwrap();
    assert_eq!(f.verify_synthetic(), Err(PackageError::InvalidFile));
}

#[test]
fn stat_change_between_observation_and_completion_is_rejected() {
    let f = Fixture::new();
    let file = f.file("bin/codex");
    let stat = checked_stat(&file, 10, true).unwrap();
    fs::set_permissions(f.0.join("bin/codex"), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        unchanged(&file, &stat, 3, 10, true),
        Err(PackageError::ChangedDuringRead)
    );
}

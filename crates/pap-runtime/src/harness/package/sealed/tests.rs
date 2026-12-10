use super::*;
use rustix::fs::{fchmod, fcntl_get_seals, Mode};
use rustix::io::{fcntl_getfd, FdFlags};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(bytes: &[u8]) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("pap-seal-{}-{stamp}-{n}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("archive"), bytes).unwrap();
        Self(path)
    }

    fn open(&self) -> File {
        File::open(self.0.join("archive")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn verifies_sealed_bytes_and_returns_a_rewound_reader() {
    let fixture = Fixture::new(b"abc");
    let mut source = fixture.open();
    source.seek(SeekFrom::Start(2)).unwrap();
    let mut sealed = seal_archive(source, 3, ABC).unwrap();
    assert_eq!(sealed.byte_len(), 3);
    assert!(fcntl_get_seals(&sealed.file)
        .unwrap()
        .contains(required_seals()));
    assert!(fcntl_getfd(&sealed.file)
        .unwrap()
        .contains(FdFlags::CLOEXEC));
    assert_eq!(fstat(&sealed.file).unwrap().st_mode & 0o111, 0);
    let mut bytes = Vec::new();
    sealed.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"abc");
    assert_eq!(sealed.seek(SeekFrom::Start(0)).unwrap(), 0);
    let mut first = [0];
    sealed.read_exact(&mut first).unwrap();
    assert_eq!(first, [b'a']);
}

#[test]
fn kernel_denies_writes_growth_shrink_and_execute_bit() {
    let fixture = Fixture::new(b"abc");
    let mut sealed = seal_archive(fixture.open(), 3, ABC).unwrap();
    let mut alias = sealed.file.try_clone().unwrap();
    assert!(alias.write_all(b"X").is_err());
    assert!(alias.set_len(4).is_err());
    assert!(alias.set_len(2).is_err());
    assert!(fchmod(&alias, Mode::RUSR | Mode::WUSR | Mode::XUSR).is_err());
    drop(alias);
    sealed.seek(SeekFrom::Start(0)).unwrap();
    let mut bytes = Vec::new();
    sealed.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"abc");
}

#[test]
fn source_mutation_and_unlink_do_not_change_verified_reader() {
    let fixture = Fixture::new(b"abc");
    let mut sealed = seal_archive(fixture.open(), 3, ABC).unwrap();
    fs::write(fixture.0.join("archive"), b"changed").unwrap();
    fs::remove_file(fixture.0.join("archive")).unwrap();
    let mut bytes = Vec::new();
    sealed.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"abc");
}

#[test]
fn wrong_digest_and_size_fail_without_returning_a_reader() {
    let fixture = Fixture::new(b"abd");
    assert!(matches!(
        seal_archive(fixture.open(), 3, ABC),
        Err(PackageError::DigestMismatch)
    ));
    assert!(matches!(
        seal_archive(fixture.open(), 4, ABC),
        Err(PackageError::ArchiveSizeMismatch)
    ));
    assert!(matches!(
        seal_archive(fixture.open(), 2, ABC),
        Err(PackageError::FileTooLarge)
    ));
    assert!(matches!(
        seal_archive(fixture.open(), 0, ABC),
        Err(PackageError::FileTooLarge)
    ));
    assert!(matches!(
        seal_archive(fixture.open(), MAX_ARCHIVE_BYTES + 1, ABC),
        Err(PackageError::FileTooLarge)
    ));
    assert!(matches!(
        seal_pinned_archive(fixture.open()),
        Err(PackageError::ArchiveSizeMismatch)
    ));
}

#[test]
fn directory_and_empty_input_are_rejected() {
    let fixture = Fixture::new(b"");
    assert!(matches!(
        seal_archive(File::open(&fixture.0).unwrap(), 3, ABC),
        Err(PackageError::InvalidFile)
    ));
    assert!(matches!(
        seal_archive(fixture.open(), 3, ABC),
        Err(PackageError::InvalidFile)
    ));
}

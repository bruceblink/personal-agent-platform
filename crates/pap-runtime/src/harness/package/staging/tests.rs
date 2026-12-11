use super::*;
use flate2::{write::GzEncoder, Compression};
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::{symlink, DirBuilderExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const TAIL: usize = 1024;
const DIR_PREFIX: [u8; PREFIX_BYTES] = [1; PREFIX_BYTES];
const FILE_PREFIX: [u8; PREFIX_BYTES] = [2; PREFIX_BYTES];

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("pap-stage-{}-{stamp}-{n}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&p).unwrap();
        Self(p)
    }
    fn root(&self) -> OwnedFd {
        File::open(&self.0).unwrap().into()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // The test-created tree is private; restore directory traversal and
        // removal permissions only for directories, never follow symlinks.
        fn unlock(p: &std::path::Path) {
            if fs::symlink_metadata(p).unwrap().is_dir() {
                fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
                for child in fs::read_dir(p).unwrap() {
                    unlock(&child.unwrap().path());
                }
            }
        }
        unlock(&self.0);
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn entries() -> Vec<Entry> {
    let d: &'static str = Box::leak(digest(&DIR_PREFIX).into_boxed_str());
    let f: &'static str = Box::leak(digest(&FILE_PREFIX).into_boxed_str());
    vec![
        Entry {
            path: "bin",
            directory: true,
            size: 0,
            archive_mode: 0o755,
            prefix_sha256: d,
            content_sha256: EMPTY,
        },
        Entry {
            path: "bin/example",
            directory: false,
            size: 3,
            archive_mode: 0o755,
            prefix_sha256: f,
            content_sha256: ABC,
        },
    ]
}
fn raw() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&DIR_PREFIX);
    out.extend_from_slice(&FILE_PREFIX);
    out.extend_from_slice(b"abc");
    out.extend_from_slice(&[0; 509]);
    out.extend_from_slice(&[0; TAIL]);
    out
}
fn gzip(raw: &[u8]) -> Vec<u8> {
    let mut g = GzEncoder::new(Vec::new(), Compression::fast());
    g.write_all(raw).unwrap();
    g.finish().unwrap()
}
fn stage(f: &Fixture, raw: &[u8], entries: &[Entry]) -> Result<u64, StageError> {
    stage_records(Cursor::new(gzip(raw)), &f.root(), entries, TAIL)
}
#[test]
fn fixed_manifest_matches_all_payload_budgets() {
    assert_eq!(manifest::ENTRIES.len(), 52);
    assert_eq!(manifest::ENTRIES.iter().filter(|e| e.directory).count(), 8);
    assert_eq!(
        validate_manifest(manifest::ENTRIES, manifest::TAIL_BYTES),
        Ok(540_530_246)
    );
    assert_eq!(manifest::TAIL_BYTES, 9728);
    assert_eq!(
        manifest::ENTRIES
            .iter()
            .find(|e| e.path == "bin/codex")
            .unwrap()
            .content_sha256,
        super::super::PINNED_CODEX_SHA256
    );
    assert_eq!(
        manifest::ENTRIES
            .iter()
            .find(|e| e.path == "bin/codex-exec-server")
            .unwrap()
            .content_sha256,
        super::super::PINNED_EXEC_SERVER_SHA256
    );
    assert_eq!(
        manifest::ENTRIES
            .iter()
            .find(|e| e.path == "codex-resources/bwrap")
            .unwrap()
            .content_sha256,
        super::super::PINNED_BWRAP_SHA256
    );
}

#[test]
fn stage_and_recheck_all_files_remain_non_executable() {
    let f = Fixture::new();
    let e = entries();
    assert_eq!(stage(&f, &raw(), &e), Ok(3));
    assert_eq!(fs::read(f.0.join("bin/example")).unwrap(), b"abc");
    assert_eq!(
        fs::metadata(&f.0).unwrap().permissions().mode() & 0o7777,
        0o500
    );
    assert_eq!(
        fs::metadata(f.0.join("bin/example"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o400
    );
    assert_eq!(verify_tree(&f.root(), &e), Ok(()));
}

#[test]
fn tampered_prefix_payload_and_padding_fail_closed() {
    let e = entries();
    for (offset, error) in [
        (0, StageError::UnexpectedPrefix),
        (PREFIX_BYTES * 2, StageError::PayloadDigestMismatch),
        (PREFIX_BYTES * 2 + 3, StageError::InvalidPadding),
    ] {
        let f = Fixture::new();
        let mut data = raw();
        data[offset] ^= 1;
        assert_eq!(stage(&f, &data, &e), Err(error));
        if let Ok(stat) = fs::metadata(f.0.join("bin/example")) {
            assert_eq!(stat.permissions().mode() & 0o111, 0);
        }
    }
}

#[test]
fn refuses_nonempty_root_and_unsafe_manifest_paths() {
    let f = Fixture::new();
    fs::write(f.0.join("sentinel"), b"unchanged").unwrap();
    assert!(stage(&f, &raw(), &entries()).is_err());
    assert_eq!(fs::read(f.0.join("sentinel")).unwrap(), b"unchanged");
    assert!(!f.0.join("bin").exists());
    for path in [
        "/bin",
        "../escape",
        "bin//example",
        "bin/../example",
        "bin\\example",
        "unlisted/example",
    ] {
        let f = Fixture::new();
        let mut e = entries();
        e[1].path = path;
        assert_eq!(stage(&f, &raw(), &e), Err(StageError::InvalidManifest));
        assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
    }
}

#[test]
fn duplicate_missing_parent_and_invalid_mode_are_rejected() {
    let mut e = entries();
    e[1].path = "bin";
    assert_eq!(
        validate_manifest(&e, TAIL),
        Err(StageError::InvalidManifest)
    );
    let mut e = entries();
    e.reverse();
    assert_eq!(
        validate_manifest(&e, TAIL),
        Err(StageError::InvalidManifest)
    );
    let mut e = entries();
    e[1].archive_mode = 0o4755;
    assert_eq!(
        validate_manifest(&e, TAIL),
        Err(StageError::InvalidManifest)
    );
}

#[test]
fn expanded_or_compressed_trailing_data_and_truncation_are_rejected() {
    let e = entries();
    let f = Fixture::new();
    let mut expanded = raw();
    expanded.push(0);
    assert_eq!(stage(&f, &expanded, &e), Err(StageError::TrailingData));
    let f = Fixture::new();
    let mut compressed = gzip(&raw());
    compressed.extend_from_slice(&gzip(b"extra"));
    assert_eq!(
        stage_records(Cursor::new(compressed), &f.root(), &e, TAIL),
        Err(StageError::TrailingData)
    );
    let f = Fixture::new();
    let mut compressed = gzip(&raw());
    compressed.pop();
    assert!(stage_records(Cursor::new(compressed), &f.root(), &e, TAIL).is_err());
}

#[test]
fn complete_tree_recheck_rejects_owner_tamper_extra_and_symlink() {
    let e = entries();
    let f = Fixture::new();
    stage(&f, &raw(), &e).unwrap();
    let file = f.0.join("bin/example");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&file, b"abd").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    assert_eq!(verify_tree(&f.root(), &e), Err(StageError::InvalidTree));
    let f = Fixture::new();
    stage(&f, &raw(), &e).unwrap();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(f.0.join("extra"), b"abc").unwrap();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(verify_tree(&f.root(), &e), Err(StageError::InvalidTree));
    let f = Fixture::new();
    stage(&f, &raw(), &e).unwrap();
    fs::set_permissions(f.0.join("bin"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_file(f.0.join("bin/example")).unwrap();
    symlink("/dev/null", f.0.join("bin/example")).unwrap();
    fs::set_permissions(f.0.join("bin"), fs::Permissions::from_mode(0o500)).unwrap();
    assert!(verify_tree(&f.root(), &e).is_err());
}

#[test]
fn chmod_only_staging_is_not_a_readonly_mount() {
    let f = Fixture::new();
    let e = entries();
    stage(&f, &raw(), &e).unwrap();
    let root = f.root();
    let original = TreeIdentity::capture(&root).unwrap();
    assert_eq!(verify_tree(&root, &e), Ok(()));
    assert!(matches!(
        mount_view::verify_mounted_view(original, f.root()),
        Err(StageError::ReadOnlyMountRequired)
    ));
    // Failure does not turn the staging directory into an executable tree.
    assert_eq!(
        fs::metadata(f.0.join("bin/example"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o400
    );
}

#[test]
fn hard_link_alias_is_rejected_even_with_exact_content_and_mode() {
    let f = Fixture::new();
    let e = entries();
    stage(&f, &raw(), &e).unwrap();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o700)).unwrap();
    let outside = Fixture::new();
    let file = f.0.join("bin/example");
    fs::hard_link(&file, outside.0.join("alias")).unwrap();
    fs::set_permissions(&f.0, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(verify_tree(&f.root(), &e), Err(StageError::InvalidTree));
}

#[test]
fn special_file_type_is_rejected_before_content_io() {
    let f = Fixture::new();
    let e = entries();
    stage(&f, &raw(), &e).unwrap();
    let bin = f.0.join("bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    fs::remove_file(bin.join("example")).unwrap();
    let dir = File::open(&bin).unwrap();
    rustix::fs::mknodat(&dir, "example", FileType::Fifo, Mode::RUSR, 0).unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(verify_tree(&f.root(), &e), Err(StageError::InvalidTree));
}

#[test]
fn permission_preparation_rejects_ordinary_staging_without_changing_modes() {
    let f = Fixture::new();
    let e = entries();
    stage(&f, &raw(), &e).unwrap();
    let root = f.root();
    let identity = TreeIdentity::capture(&root).unwrap();
    let staged = StagedPackage {
        root,
        identity,
        entries: e.len(),
        payload_bytes: 3,
    };
    assert!(matches!(
        staged.prepare_minimal_layout(),
        Err(StageError::DedicatedInstallMountRequired)
    ));
    assert_eq!(
        fs::metadata(f.0.join("bin/example"))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777,
        0o400
    );
    assert_eq!(
        fs::metadata(&f.0).unwrap().permissions().mode() & 0o7777,
        0o500
    );
}

//! Fixed-layout extraction, not a general tar installer.
//!
//! Paths and layout come only from the compiled manifest of the pinned
//! release. Each raw PAX/USTAR prefix is authenticated without interpreting
//! its metadata. All staged files remain non-executable. The trusted host
//! owns an exclusive fresh private directory and must discard any partial
//! tree on failure. This is not an immutable installation or launch permit.
use super::{verify_file, SealedArchive, CHUNK, MAX_ENTRYPOINT_BYTES};
use flate2::bufread::GzDecoder;
use rustix::fs::{fchmod, fstat, mkdirat, openat2, Dir, FileType, Mode, OFlags, ResolveFlags};
use rustix::io::Errno;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};

mod elf_profile;
mod install_layout;
mod manifest;
pub(in crate::harness) use install_layout::BoundEntrypoints;
pub use install_layout::{PreparedPackageLayout, ReadOnlyPreparedLayout};
mod mount_view;
pub use mount_view::ReadOnlyPackageView;
use mount_view::TreeIdentity;
const PREFIX_BYTES: usize = 3 * 512;
const MAX_TAIL: usize = 16 * 1024;
const MAX_ENTRIES: usize = 128;
const MAX_PAYLOAD: u64 = 1024 * 1024 * 1024;
const STAGING_DIR: u32 = 0o700;
const STAGING_FILE: u32 = 0o600;
const FINAL_DIR: u32 = 0o500;
const FINAL_FILE: u32 = 0o400;

#[derive(Clone, Copy)]
struct Entry {
    path: &'static str,
    directory: bool,
    size: u64,
    archive_mode: u32,
    prefix_sha256: &'static str,
    content_sha256: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StageError {
    InvalidManifest,
    InvalidDestination,
    UnexpectedPrefix,
    PayloadDigestMismatch,
    InvalidPadding,
    TrailingData,
    InvalidTree,
    MountIdentityUnavailable,
    ReadOnlyMountRequired,
    DedicatedInstallMountRequired,
    InvalidInstallLayout,
    InvalidExecutableProfile,
    Io(io::ErrorKind),
}
impl From<io::Error> for StageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value.kind())
    }
}
impl From<Errno> for StageError {
    fn from(value: Errno) -> Self {
        Self::from(io::Error::from_raw_os_error(value.raw_os_error()))
    }
}

/// Evidence of a fully checked, non-executable staging tree. The descriptor
/// remains private. An owner can still change mode bits; even this result is
/// not proof of immutable mount isolation or authority to execute.
pub struct StagedPackage {
    root: OwnedFd,
    identity: TreeIdentity,
    entries: usize,
    payload_bytes: u64,
}

impl StagedPackage {
    pub fn entries(&self) -> usize {
        self.entries
    }
    pub fn payload_bytes(&self) -> u64 {
        self.payload_bytes
    }
    pub fn verify_integrity(&self) -> Result<(), StageError> {
        self.identity.check_root(&self.root)?;
        verify_tree(&self.root, manifest::ENTRIES)
    }

    /// Read-only diagnostic of the fixed pinned entrypoint ELF profile.
    /// The stage remains non-executable and requires an exclusive trusted
    /// parent. This is not a launch authorization.
    pub fn verify_executable_profiles(&self) -> Result<(), StageError> {
        self.verify_integrity()?;
        install_layout::verify_executable_profiles(&self.root, self.identity, false)?;
        self.verify_integrity()
    }

    /// Project the fixed minimal permissions only on a trusted host's
    /// dedicated root-owned tmpfs that is still mounted noexec. No process
    /// is started and no mount flags are changed. On any failure discard
    /// the private backing filesystem; the partially prepared tree is not
    /// reusable and no launch authority is returned.
    pub fn prepare_minimal_layout(self) -> Result<PreparedPackageLayout, StageError> {
        install_layout::prepare(self)
    }

    /// Consume the original staging handle and verify a freshly opened root
    /// of a trusted host's read-only, non-executable mount of this same tree.
    /// The host must ensure there are no writable aliases and no competing
    /// mount mutations. This verifies only the actual supplied mounted view,
    /// not the host's global namespace or future process isolation.
    pub fn into_readonly_view(
        self,
        mounted_root: OwnedFd,
    ) -> Result<ReadOnlyPackageView, StageError> {
        self.verify_integrity()?;
        let view = mount_view::verify_mounted_view(self.identity, mounted_root)?;
        // self and its original (potentially writable-mount) FD are dropped.
        Ok(view)
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn validate_manifest(entries: &[Entry], tail: usize) -> Result<u64, StageError> {
    if entries.is_empty()
        || entries.len() > MAX_ENTRIES
        || !(1024..=MAX_TAIL).contains(&tail)
        || !tail.is_multiple_of(512)
    {
        return Err(StageError::InvalidManifest);
    }
    let mut seen = BTreeMap::new();
    let mut payload = 0_u64;
    for entry in entries {
        if entry.path.len() > 256
            || entry.path.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || part.len() > 100
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
            || entry.archive_mode & !0o777 != 0
            || (entry.directory && entry.size != 0)
            || (!entry.directory && (entry.size == 0 || entry.size > MAX_ENTRYPOINT_BYTES))
            || [entry.prefix_sha256, entry.content_sha256]
                .iter()
                .any(|hash| {
                    hash.len() != 64
                        || !hash
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
        {
            return Err(StageError::InvalidManifest);
        }
        if entry
            .path
            .rsplit_once('/')
            .is_some_and(|(parent, _)| seen.get(parent) != Some(&true))
        {
            return Err(StageError::InvalidManifest);
        }
        if seen.insert(entry.path, entry.directory).is_some() {
            return Err(StageError::InvalidManifest);
        }
        payload = payload
            .checked_add(entry.size)
            .filter(|n| *n <= MAX_PAYLOAD)
            .ok_or(StageError::InvalidManifest)?;
    }
    Ok(payload)
}

fn resolution() -> ResolveFlags {
    ResolveFlags::BENEATH
        | ResolveFlags::NO_XDEV
        | ResolveFlags::NO_SYMLINKS
        | ResolveFlags::NO_MAGICLINKS
}

fn open_directory(fd: impl AsFd, name: &str) -> Result<OwnedFd, StageError> {
    Ok(openat2(
        fd,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        resolution(),
    )?)
}

/// Traverse only validated, single manifest components using directory FDs.
fn parent_dir<'a>(root: &OwnedFd, path: &'a str) -> Result<(OwnedFd, &'a str), StageError> {
    let mut parent = open_directory(root, ".")?;
    let mut components = path.split('/').peekable();
    while let Some(part) = components.next() {
        if components.peek().is_none() {
            return Ok((parent, part));
        }
        parent = open_directory(&parent, part)?;
    }
    Err(StageError::InvalidManifest)
}

fn mode_matches(
    fd: impl AsFd,
    directory: bool,
    mode: u32,
    size: Option<u64>,
) -> Result<(), StageError> {
    let s = fstat(fd)?;
    let kind = if directory {
        FileType::Directory
    } else {
        FileType::RegularFile
    };
    if FileType::from_raw_mode(s.st_mode) != kind
        || s.st_mode & 0o7777 != mode
        || (!directory && s.st_nlink != 1)
        || size.is_some_and(|n| u64::try_from(s.st_size).ok() != Some(n))
    {
        return Err(StageError::InvalidTree);
    }
    Ok(())
}

fn directory_names(fd: impl AsFd, limit: usize) -> Result<BTreeSet<Vec<u8>>, StageError> {
    let mut names = BTreeSet::new();
    for result in Dir::read_from(fd)? {
        let entry = result?;
        let name = entry.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        if names.len() >= limit || !names.insert(name.to_vec()) {
            return Err(StageError::InvalidTree);
        }
    }
    Ok(names)
}

fn exact_children(
    root: &OwnedFd,
    scope: TreeIdentity,
    directory: &str,
    entries: &[Entry],
    directory_mode: u32,
) -> Result<(), StageError> {
    let mut expected = BTreeSet::new();
    for entry in entries {
        let (parent, name) = entry.path.rsplit_once('/').unwrap_or(("", entry.path));
        if parent == directory {
            expected.insert(name.as_bytes().to_vec());
        }
    }
    let fd = if directory.is_empty() {
        open_directory(root, ".")?
    } else {
        let (parent, name) = parent_dir(root, directory)?;
        open_directory(&parent, name)?
    };
    scope.check_member(&fd)?;
    mode_matches(&fd, true, directory_mode, None)?;
    if directory_names(&fd, expected.len())? != expected {
        return Err(StageError::InvalidTree);
    }
    Ok(())
}

fn open_file(parent: &OwnedFd, name: &str) -> Result<File, StageError> {
    // O_PATH observes the entry without opening a device/FIFO for I/O.
    // A trusted host must still prevent concurrent replacement of names;
    // compare the subsequently opened descriptor to the observed inode.
    let observed = openat2(
        parent,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        resolution(),
    )?;
    let before = fstat(&observed)?;
    if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile || before.st_nlink != 1 {
        return Err(StageError::InvalidTree);
    }
    let file = File::from(openat2(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
        resolution(),
    )?);
    let after = fstat(&file)?;
    if before.st_dev != after.st_dev
        || before.st_ino != after.st_ino
        || before.st_mode != after.st_mode
        || before.st_uid != after.st_uid
        || before.st_gid != after.st_gid
        || before.st_size != after.st_size
        || before.st_nlink != after.st_nlink
    {
        return Err(StageError::InvalidTree);
    }
    Ok(file)
}

fn verify_tree(root: &OwnedFd, entries: &[Entry]) -> Result<(), StageError> {
    verify_tree_modes(root, entries, |_| FINAL_DIR, |_| FINAL_FILE)
}

fn verify_tree_modes(
    root: &OwnedFd,
    entries: &[Entry],
    directory_mode: impl Fn(&str) -> u32,
    file_mode: impl Fn(&Entry) -> u32,
) -> Result<(), StageError> {
    let scope = TreeIdentity::capture(root)?;
    exact_children(root, scope, "", entries, directory_mode(""))?;
    for entry in entries {
        if entry.directory {
            exact_children(root, scope, entry.path, entries, directory_mode(entry.path))?;
        } else {
            let (parent, name) = parent_dir(root, entry.path)?;
            let file = open_file(&parent, name)?;
            scope.check_member(&file)?;
            mode_matches(&file, false, file_mode(entry), Some(entry.size))?;
            let bytes = verify_file(file, entry.size, false, entry.content_sha256)
                .map_err(|_| StageError::InvalidTree)?;
            if bytes != entry.size {
                return Err(StageError::InvalidTree);
            }
        }
    }
    Ok(())
}

fn zeros(reader: &mut impl Read, count: usize) -> Result<(), StageError> {
    let mut buffer = [0_u8; 512];
    let mut remaining = count;
    while remaining != 0 {
        let size = remaining.min(buffer.len());
        reader.read_exact(&mut buffer[..size])?;
        if buffer[..size].iter().any(|byte| *byte != 0) {
            return Err(StageError::InvalidPadding);
        }
        remaining -= size;
    }
    Ok(())
}

fn copy_entry(
    reader: &mut impl Read,
    root: &OwnedFd,
    scope: TreeIdentity,
    entry: &Entry,
) -> Result<(), StageError> {
    let mut prefix = [0u8; PREFIX_BYTES];
    reader.read_exact(&mut prefix)?;
    // No archive-controlled fields are ever used as a path, size, link, mode,
    // UID, GID, timestamp or extended attribute.
    if digest(&prefix) != entry.prefix_sha256 {
        return Err(StageError::UnexpectedPrefix);
    }
    let (parent, name) = parent_dir(root, entry.path)?;
    scope.check_member(&parent)?;
    if entry.directory {
        mkdirat(&parent, name, Mode::from_bits_retain(STAGING_DIR))?;
        let fd = open_directory(&parent, name)?;
        scope.check_member(&fd)?;
        mode_matches(&fd, true, STAGING_DIR, None)?;
        if entry.content_sha256 != digest(&[]) {
            return Err(StageError::InvalidManifest);
        }
    } else {
        let mut file = File::from(openat2(
            &parent,
            name,
            OFlags::CREATE
                | OFlags::EXCL
                | OFlags::WRONLY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::NOCTTY
                | OFlags::CLOEXEC,
            Mode::from_bits_retain(STAGING_FILE),
            resolution(),
        )?);
        scope.check_member(&file)?;
        mode_matches(&file, false, STAGING_FILE, Some(0))?;
        let mut hash = Sha256::new();
        let mut remaining = entry.size;
        let mut buffer = [0_u8; CHUNK];
        while remaining > 0 {
            let count = remaining.min(CHUNK as u64) as usize;
            reader.read_exact(&mut buffer[..count])?;
            hash.update(&buffer[..count]);
            file.write_all(&buffer[..count])?;
            remaining -= count as u64;
        }
        if format!("{:x}", hash.finalize()) != entry.content_sha256 {
            return Err(StageError::PayloadDigestMismatch);
        }
        mode_matches(&file, false, STAGING_FILE, Some(entry.size))?;
        fchmod(&file, Mode::from_bits_retain(FINAL_FILE))?;
        // All payloads stay non-executable, even if the archive mode had X.
    }
    zeros(reader, ((512 - entry.size % 512) % 512) as usize)
}

fn stage_records(
    compressed: impl BufRead,
    root: &OwnedFd,
    entries: &[Entry],
    tail: usize,
) -> Result<u64, StageError> {
    let payload = validate_manifest(entries, tail)?;
    mode_matches(root, true, STAGING_DIR, None).map_err(|_| StageError::InvalidDestination)?;
    if !directory_names(root, 1)?.is_empty() {
        return Err(StageError::InvalidDestination);
    }
    let scope = TreeIdentity::capture(root)?;
    let mut reader = GzDecoder::new(compressed);
    for entry in entries {
        copy_entry(&mut reader, root, scope, entry)?;
    }
    zeros(&mut reader, tail)?;
    let mut extra = [0];
    // Read through the gzip trailer (CRC/length validation). Reject extra
    // expanded data, extra members and any trailing compressed bytes.
    if reader.read(&mut extra)? != 0 || !reader.into_inner().fill_buf()?.is_empty() {
        return Err(StageError::TrailingData);
    }
    for entry in entries.iter().rev().filter(|e| e.directory) {
        let (parent, name) = parent_dir(root, entry.path)?;
        let fd = open_directory(&parent, name)?;
        scope.check_member(&fd)?;
        fchmod(&fd, Mode::from_bits_retain(FINAL_DIR))?;
    }
    scope.check_root(root)?;
    fchmod(root, Mode::from_bits_retain(FINAL_DIR))?;
    verify_tree(root, entries)?;
    Ok(payload)
}

/// Extract the exact fixed package into a new private 0700 directory, supplied
/// as an owned FD by a trusted host. The host must control the parent, umask
/// (no restrictive owner bits) and all directory mutation for this operation.
/// No pathname is returned, no program is executed, and no installation is
/// authorized. On ANY error, discard the staging directory and do not reuse it.
pub fn stage_pinned_package(
    mut archive: SealedArchive,
    root: OwnedFd,
) -> Result<StagedPackage, StageError> {
    archive.seek(SeekFrom::Start(0))?;
    let identity = TreeIdentity::capture(&root)?;
    let payload_bytes = stage_records(
        BufReader::new(archive),
        &root,
        manifest::ENTRIES,
        manifest::TAIL_BYTES,
    )?;
    identity.check_root(&root)?;
    Ok(StagedPackage {
        root,
        identity,
        entries: manifest::ENTRIES.len(),
        payload_bytes,
    })
}

#[cfg(test)]
mod tests;

//! Verify pinned Linux release bytes before constructing any trusted launcher.
//!
//! Verification is a diagnostic/preflight contract, not authority to execute.
//! The trusted host must provide a stable local regular archive and an already
//! opened, stable extracted package directory. A later launcher must bind the
//! verified archive to its extraction, reject unsafe archive entries, ensure
//! the complete package is immutable throughout execution and independently
//! verify the OS isolation. No process is started by this module.
mod sealed;
mod staging;
pub use sealed::{seal_pinned_archive, SealedArchive, PINNED_LINUX_ARCHIVE_BYTES};
pub(in crate::harness) use staging::BoundEntrypoints;
pub use staging::{
    stage_pinned_package, PreparedPackageLayout, ReadOnlyPackageView, ReadOnlyPreparedLayout,
    StageError, StagedPackage,
};

use super::framing::parse_unique_json;
use super::{PINNED_CODEX_VERSION, PINNED_LINUX_ARCHIVE_SHA256};
use rustix::fs::{fstat, openat, FileType, Mode, OFlags};
use rustix::io::Errno;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::fd::{AsFd, OwnedFd};

pub const PINNED_CODEX_SHA256: &str =
    "cdcb45aaa01d0f14e298985e09465aebccd47f64ecd298aea44814af7b62bbda";
pub const PINNED_EXEC_SERVER_SHA256: &str =
    "43376b1af843ffc71726a35d53b6e2241cbe1e8c9e8ec758402460295eec2107";
pub const PINNED_BWRAP_SHA256: &str =
    "77360cb751ccedc5971391444ac86a8a33c15b04d6b4a6fe45f5d25496e62c4c";
pub const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ENTRYPOINT_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_COMPANION_BYTES: u64 = 128 * 1024 * 1024;
const MAX_METADATA_BYTES: u64 = 16 * 1024;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageError {
    InvalidDirectory,
    InvalidFile,
    FileTooLarge,
    ChangedDuringRead,
    MissingExecuteBit,
    DigestMismatch,
    ArchiveSizeMismatch,
    SealUnavailable,
    InvalidMetadata,
    Io(io::ErrorKind),
}

impl From<io::Error> for PackageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value.kind())
    }
}

impl From<Errno> for PackageError {
    fn from(value: Errno) -> Self {
        Self::from(io::Error::from_raw_os_error(value.raw_os_error()))
    }
}

/// Successful checks of a single archive's observed bytes, not extraction
/// identity, immutability, or authority to execute.
#[derive(Debug, Eq, PartialEq)]
pub struct VerifiedArchiveDigest {
    bytes: u64,
}

impl VerifiedArchiveDigest {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

/// Successful checks of the three fixed executable files and metadata in
/// the supplied directory. This does not attest other files or later opens.
#[derive(Debug, Eq, PartialEq)]
pub struct VerifiedEntrypointDigests {
    codex_bytes: u64,
    exec_server_bytes: u64,
    bwrap_bytes: u64,
}

impl VerifiedEntrypointDigests {
    pub fn executable_sizes(&self) -> [u64; 3] {
        [self.codex_bytes, self.exec_server_bytes, self.bwrap_bytes]
    }
}

fn directory(fd: impl AsFd) -> Result<(), PackageError> {
    if FileType::from_raw_mode(fstat(fd)?.st_mode) != FileType::Directory {
        return Err(PackageError::InvalidDirectory);
    }
    Ok(())
}

fn child_directory(parent: impl AsFd, name: &'static str) -> Result<OwnedFd, PackageError> {
    let fd = openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    directory(&fd)?;
    Ok(fd)
}

fn child_file(parent: impl AsFd, name: &'static str) -> Result<File, PackageError> {
    // Fixed single components only. NONBLOCK prevents a FIFO open from
    // waiting for a peer; NOCTTY avoids acquiring a terminal. The host must
    // provide a trusted local directory, not an arbitrary device filesystem.
    Ok(File::from(openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

fn checked_stat(
    file: &File,
    limit: u64,
    executable: bool,
) -> Result<rustix::fs::Stat, PackageError> {
    let stat = fstat(file)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile || stat.st_size <= 0 {
        return Err(PackageError::InvalidFile);
    }
    if u64::try_from(stat.st_size).map_err(|_| PackageError::InvalidFile)? > limit {
        return Err(PackageError::FileTooLarge);
    }
    if executable && stat.st_mode & 0o111 == 0 {
        return Err(PackageError::MissingExecuteBit);
    }
    Ok(stat)
}

fn unchanged(
    file: &File,
    before: &rustix::fs::Stat,
    read_bytes: u64,
    limit: u64,
    executable: bool,
) -> Result<(), PackageError> {
    let after = checked_stat(file, limit, executable)?;
    if read_bytes != before.st_size as u64
        || before.st_dev != after.st_dev
        || before.st_ino != after.st_ino
        || before.st_size != after.st_size
        || before.st_mode != after.st_mode
        || before.st_mtime != after.st_mtime
        || before.st_mtime_nsec != after.st_mtime_nsec
        || before.st_ctime != after.st_ctime
        || before.st_ctime_nsec != after.st_ctime_nsec
    {
        return Err(PackageError::ChangedDuringRead);
    }
    Ok(())
}

/// Hash from byte zero, rejecting growth past the hard limit even if the
/// initial stat was smaller. Do not map large files or retain raw bytes.
fn verify_file(
    mut file: File,
    limit: u64,
    executable: bool,
    expected: &str,
) -> Result<u64, PackageError> {
    let before = checked_stat(&file, limit, executable)?;
    file.seek(SeekFrom::Start(0))?;
    let mut digest = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; CHUNK];
    loop {
        let remaining = limit - bytes;
        // At the exact limit, read a single byte to distinguish EOF from
        // growth without consuming another full chunk.
        let max = (remaining + 1).min(CHUNK as u64) as usize;
        let n = match file.read(&mut buffer[..max]) {
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > limit {
            return Err(PackageError::FileTooLarge);
        }
        digest.update(&buffer[..n]);
    }
    unchanged(&file, &before, bytes, limit, executable)?;
    if format!("{:x}", digest.finalize()) != expected {
        return Err(PackageError::DigestMismatch);
    }
    Ok(bytes)
}

fn validate_metadata(mut file: File) -> Result<(), PackageError> {
    let before = checked_stat(&file, MAX_METADATA_BYTES, false)?;
    let mut raw = Vec::new();
    file.by_ref()
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_METADATA_BYTES {
        return Err(PackageError::FileTooLarge);
    }
    unchanged(&file, &before, raw.len() as u64, MAX_METADATA_BYTES, false)?;
    let metadata = parse_unique_json(&raw).map_err(|_| PackageError::InvalidMetadata)?;
    if metadata
        != json!({
            "layoutVersion": 1,
            "target": "x86_64-unknown-linux-musl",
            "variant": "codex",
            "version": PINNED_CODEX_VERSION,
            "entrypoint": "bin/codex",
            "execServer": "bin/codex-exec-server",
            "resourcesDir": "codex-resources",
            "pathDir": "codex-path"
        })
    {
        return Err(PackageError::InvalidMetadata);
    }
    Ok(())
}

struct ExpectedDigests<'a> {
    codex: &'a str,
    exec_server: &'a str,
    bwrap: &'a str,
}

fn verify_entrypoints(
    package_dir: OwnedFd,
    expected: ExpectedDigests<'_>,
) -> Result<VerifiedEntrypointDigests, PackageError> {
    directory(&package_dir)?;
    validate_metadata(child_file(&package_dir, "codex-package.json")?)?;
    let bin = child_directory(&package_dir, "bin")?;
    let resources = child_directory(&package_dir, "codex-resources")?;
    let codex_bytes = verify_file(
        child_file(&bin, "codex")?,
        MAX_ENTRYPOINT_BYTES,
        true,
        expected.codex,
    )?;
    let exec_server_bytes = verify_file(
        child_file(&bin, "codex-exec-server")?,
        MAX_COMPANION_BYTES,
        true,
        expected.exec_server,
    )?;
    let bwrap_bytes = verify_file(
        child_file(&resources, "bwrap")?,
        MAX_COMPANION_BYTES,
        true,
        expected.bwrap,
    )?;
    Ok(VerifiedEntrypointDigests {
        codex_bytes,
        exec_server_bytes,
        bwrap_bytes,
    })
}

/// Only the fixed archive digest is accepted. The host must separately
/// extract this exact artifact into an isolated, stable package directory.
pub fn verify_pinned_archive(archive: File) -> Result<VerifiedArchiveDigest, PackageError> {
    let bytes = verify_file(
        archive,
        MAX_ARCHIVE_BYTES,
        false,
        PINNED_LINUX_ARCHIVE_SHA256,
    )?;
    Ok(VerifiedArchiveDigest { bytes })
}

/// Fixed paths and fixed digests, with no caller-selected expected identity.
/// This function checks three executable bytes and metadata, not every
/// archive entry or runtime dependency. It does not start any executable.
pub fn verify_pinned_entrypoints(
    package_dir: OwnedFd,
) -> Result<VerifiedEntrypointDigests, PackageError> {
    verify_entrypoints(
        package_dir,
        ExpectedDigests {
            codex: PINNED_CODEX_SHA256,
            exec_server: PINNED_EXEC_SERVER_SHA256,
            bwrap: PINNED_BWRAP_SHA256,
        },
    )
}

#[cfg(test)]
mod tests;

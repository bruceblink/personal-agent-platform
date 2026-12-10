//! Bind the fixed release digest to a kernel-sealed archive reader.
//!
//! This component verifies the exact bytes that a future extractor will read.
//! It neither decompresses nor installs the package, and it does not authorize
//! or launch any executable. The caller still needs a bounded extraction
//! policy, immutable installed tree, and the approved isolated launcher.
use super::{checked_stat, unchanged, verify_file, PackageError, CHUNK, MAX_ARCHIVE_BYTES};
use crate::harness::PINNED_LINUX_ARCHIVE_SHA256;
use rustix::fs::{fcntl_add_seals, fcntl_get_seals, fstat, memfd_create, MemfdFlags, SealFlags};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

/// Exact compressed size observed for the already pinned official archive.
pub const PINNED_LINUX_ARCHIVE_BYTES: u64 = 200_178_910;

/// Sole owner of the verified, non-executable, sealed archive descriptor.
/// No path, writable descriptor, or unsealed clone is exposed. The public
/// reader is intentionally a data-only interface for a future extractor.
/// Kernel seals protect bytes, not all process memory or execution authority.
pub struct SealedArchive {
    file: File,
    bytes: u64,
}

impl SealedArchive {
    pub fn byte_len(&self) -> u64 {
        self.bytes
    }
}

impl Read for SealedArchive {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Seek for SealedArchive {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

fn required_seals() -> SealFlags {
    SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::EXEC | SealFlags::SEAL
}

/// Read a bounded, stable local archive from byte zero into a non-executable
/// Linux memfd. Seal it before hashing, so verification and subsequent reads
/// refer to precisely the same immutable byte sequence. Unsupported kernels
/// and any failed/missing seal are rejected; there is no unsealed fallback.
///
/// This holds at most PINNED_LINUX_ARCHIVE_BYTES of compressed file data in
/// a kernel-backed anonymous file plus a fixed copy buffer. A trusted host
/// must budget this storage/memory and provide a regular local source. This
/// is not an I/O watchdog or a protection against a hostile host process.
pub fn seal_pinned_archive(archive: File) -> Result<SealedArchive, PackageError> {
    seal_archive(
        archive,
        PINNED_LINUX_ARCHIVE_BYTES,
        PINNED_LINUX_ARCHIVE_SHA256,
    )
}

fn seal_archive(
    mut source: File,
    expected_size: u64,
    expected_digest: &str,
) -> Result<SealedArchive, PackageError> {
    if expected_size == 0 || expected_size > MAX_ARCHIVE_BYTES {
        return Err(PackageError::FileTooLarge);
    }
    let before = checked_stat(&source, expected_size, false)?;
    if u64::try_from(before.st_size).ok() != Some(expected_size) {
        return Err(PackageError::ArchiveSizeMismatch);
    }
    source.seek(SeekFrom::Start(0))?;

    // MFD_NOEXEC_SEAL requires Linux support (introduced in Linux 6.3).
    // The returned descriptor is anonymous and close-on-exec. Do not
    // replace a missing feature with a pathname or executable memfd.
    let fd = memfd_create(
        "pap-verified-release",
        MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING | MemfdFlags::NOEXEC_SEAL,
    )
    .map_err(|_| PackageError::SealUnavailable)?;
    let mut file = File::from(fd);

    let mut bytes = 0_u64;
    let mut buffer = [0_u8; CHUNK];
    loop {
        let remaining = expected_size - bytes;
        let max = (remaining + 1).min(CHUNK as u64) as usize;
        let read = match source.read(&mut buffer[..max]) {
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        if read == 0 {
            break;
        }
        bytes += read as u64;
        if bytes > expected_size {
            return Err(PackageError::ArchiveSizeMismatch);
        }
        file.write_all(&buffer[..read])?;
    }
    if bytes != expected_size {
        return Err(PackageError::ArchiveSizeMismatch);
    }
    unchanged(&source, &before, bytes, expected_size, false)?;
    drop(source);

    let required = required_seals();
    fcntl_add_seals(&file, required).map_err(|_| PackageError::SealUnavailable)?;
    let seals = fcntl_get_seals(&file).map_err(|_| PackageError::SealUnavailable)?;
    let stat = fstat(&file).map_err(|_| PackageError::SealUnavailable)?;
    if !seals.contains(required) || stat.st_mode & 0o111 != 0 {
        return Err(PackageError::SealUnavailable);
    }

    // Hash the SEALED destination, not the original file. The verification
    // clone is closed before returning and shares only the file position.
    let verified = verify_file(file.try_clone()?, expected_size, false, expected_digest)?;
    if verified != expected_size {
        return Err(PackageError::ArchiveSizeMismatch);
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(SealedArchive {
        file,
        bytes: verified,
    })
}

#[cfg(test)]
mod tests;

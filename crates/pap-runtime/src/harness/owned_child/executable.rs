//! Identity observation of the one fixed synthetic executable, not launch
//! authority. The owning supervisor must retain exclusive child ownership,
//! the checked frozen mount scope and the original digest-verified file.
use super::super::namespace::{current_procfs, proc_directory, NamespaceError};
use rustix::fs::{
    fstatfs, fstatvfs, open, openat, openat2, statx, AtFlags, FileType, Mode, OFlags, ResolveFlags,
    StatVfsMountFlags, StatxFlags,
};
use rustix::io::Errno;
use std::{fs::File, io, os::fd::AsFd};

const TMPFS_MAGIC: i64 = 0x0102_1994;
const MAX_BYTES: u64 = 65536;
const NAME: &str = "entry-fixture";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutableIdentityError {
    NotFrozenRoot,
    InvalidFile,
    ExpectedMismatch,
    RunningMismatch,
    Namespace(NamespaceError),
    Io(io::ErrorKind),
}

impl From<NamespaceError> for ExecutableIdentityError {
    fn from(error: NamespaceError) -> Self {
        Self::Namespace(error)
    }
}
impl From<Errno> for ExecutableIdentityError {
    fn from(error: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(error.raw_os_error()).kind())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Identity {
    device: (u32, u32),
    inode: u64,
    mount: u64,
    size: u64,
}

fn identity(fd: impl AsFd) -> Result<Identity, ExecutableIdentityError> {
    let required = StatxFlags::TYPE
        | StatxFlags::MODE
        | StatxFlags::INO
        | StatxFlags::MNT_ID
        | StatxFlags::UID
        | StatxFlags::GID
        | StatxFlags::NLINK
        | StatxFlags::SIZE;
    let s = statx(
        &fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        required,
    )?;
    if !StatxFlags::from_bits_retain(s.stx_mask).contains(required)
        || FileType::from_raw_mode(u32::from(s.stx_mode)) != FileType::RegularFile
        || s.stx_mode & 0o7777 != 0o555
        || s.stx_uid != 0
        || s.stx_gid != 0
        || s.stx_nlink != 1
        || s.stx_ino == 0
        || s.stx_mnt_id == 0
        || !(1..=MAX_BYTES).contains(&s.stx_size)
        || fstatfs(&fd)?.f_type as i64 != TMPFS_MAGIC
    {
        return Err(ExecutableIdentityError::InvalidFile);
    }
    let flags = fstatvfs(&fd)?.f_flag;
    if !flags
        .contains(StatVfsMountFlags::RDONLY | StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
        || flags.contains(StatVfsMountFlags::NOEXEC)
    {
        return Err(ExecutableIdentityError::NotFrozenRoot);
    }
    Ok(Identity {
        device: (s.stx_dev_major, s.stx_dev_minor),
        inode: s.stx_ino,
        mount: s.stx_mnt_id,
        size: s.stx_size,
    })
}

fn match_identity(
    expected: Identity,
    installed: Identity,
    running: Identity,
) -> Result<(), ExecutableIdentityError> {
    if installed != expected {
        return Err(ExecutableIdentityError::ExpectedMismatch);
    }
    if running != expected {
        return Err(ExecutableIdentityError::RunningMismatch);
    }
    Ok(())
}

/// The only PID input comes from OwnedDirectChild while its pidfd and
/// exclusive waiter are retained. The fixed kernel exe link is observed
/// with O_PATH; it is never opened for content or accepted as a path input.
pub(super) fn observe_owned_pid(
    pid: u32,
    verified_file: &File,
) -> Result<(), ExecutableIdentityError> {
    let expected = identity(verified_file)?;
    let root = open(
        "/",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let installed = openat2(
        &root,
        NAME,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    let installed_identity = identity(&installed)?;
    if installed_identity != expected {
        return Err(ExecutableIdentityError::ExpectedMismatch);
    }
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    // Follow only the fixed procfs magic link to the kernel's executable
    // object. O_PATH avoids reopening it for I/O. Retain every descriptor
    // until comparison and repeat the observation before returning.
    for _ in 0..2 {
        let exe = openat(
            &process,
            "exe",
            OFlags::PATH | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        match_identity(expected, identity(&installed)?, identity(&exe)?)?;
    }
    match_identity(expected, identity(&installed)?, identity(verified_file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Identity = Identity {
        device: (0, 5),
        inode: 9,
        mount: 10,
        size: 4096,
    };

    #[test]
    fn exact_identity_includes_device_inode_mount_and_size() {
        assert_eq!(match_identity(BASE, BASE, BASE), Ok(()));
        for other in [
            Identity {
                device: (0, 6),
                ..BASE
            },
            Identity { inode: 12, ..BASE },
            Identity { mount: 11, ..BASE },
            Identity { size: 4097, ..BASE },
        ] {
            assert_eq!(
                match_identity(BASE, other, BASE),
                Err(ExecutableIdentityError::ExpectedMismatch)
            );
            assert_eq!(
                match_identity(BASE, BASE, other),
                Err(ExecutableIdentityError::RunningMismatch)
            );
        }
    }

    #[test]
    fn ordinary_file_is_not_a_frozen_synthetic_executable() {
        let file = File::open("/proc/self/status").unwrap();
        assert_eq!(identity(file), Err(ExecutableIdentityError::InvalidFile));
    }
}

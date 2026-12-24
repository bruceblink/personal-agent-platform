//! Point-in-time identity checks for an isolated filesystem root and /work.
//! A trusted host must create the root, detach the old root, control its
//! mounts and quiesce the child. This module neither mounts nor launches.
//! It does not certify all descendant mounts, inherited descriptors, network
//! access, subsequent mutations, or complete process-tree reclamation.
use super::namespace::{current_procfs, proc_directory, NamespaceError, SupervisorScope};
use rustix::fs::{
    fstatfs, fstatvfs, open, openat, openat2, statx, AtFlags, FileType, Mode, OFlags, ResolveFlags,
    StatVfsMountFlags, Statx, StatxAttributes, StatxFlags,
};
use rustix::io::Errno;
use std::{
    io,
    os::fd::{AsFd, OwnedFd},
};

const TMPFS_MAGIC: i64 = 0x0102_1994;
const RECORD_PREFIX: &str = "pap-root-v1";
const MAX_RECORD: usize = 96;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootScopeError {
    Namespace(NamespaceError),
    InvalidRecord,
    InvalidDirectory,
    SharedOuterRoot,
    InvalidRootMount,
    InvalidWorkingDirectory,
    ScopeChanged,
    ChildRootMismatch,
    ChildWorkingDirectoryMismatch,
    Io(io::ErrorKind),
}
impl From<NamespaceError> for RootScopeError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}
impl From<Errno> for RootScopeError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ObjectIdentity {
    device: (u32, u32),
    inode: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DirectoryIdentity {
    object: ObjectIdentity,
    mount: u64,
    uid: u32,
    gid: u32,
    mode: u16,
}

fn observe(fd: impl AsFd) -> Result<(DirectoryIdentity, Statx), RootScopeError> {
    let required = StatxFlags::TYPE
        | StatxFlags::MODE
        | StatxFlags::INO
        | StatxFlags::MNT_ID
        | StatxFlags::UID
        | StatxFlags::GID;
    let s = statx(
        fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        required,
    )?;
    if !StatxFlags::from_bits_retain(s.stx_mask).contains(required)
        || FileType::from_raw_mode(u32::from(s.stx_mode)) != FileType::Directory
        || s.stx_ino == 0
        || s.stx_mnt_id == 0
    {
        return Err(RootScopeError::InvalidDirectory);
    }
    Ok((
        DirectoryIdentity {
            object: ObjectIdentity {
                device: (s.stx_dev_major, s.stx_dev_minor),
                inode: s.stx_ino,
            },
            mount: s.stx_mnt_id,
            uid: s.stx_uid,
            gid: s.stx_gid,
            mode: s.stx_mode & 0o7777,
        },
        s,
    ))
}

fn current_root() -> Result<OwnedFd, RootScopeError> {
    Ok(open(
        "/",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

/// Trusted short-lived outer-root observation. Mount IDs are deliberately
/// not serialized or compared across namespaces. This record is not a
/// signature or authorization; its provenance must be guaranteed by host.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OuterRoot(ObjectIdentity);
impl OuterRoot {
    pub fn capture_current() -> Result<Self, RootScopeError> {
        Ok(Self(observe(current_root()?)?.0.object))
    }
    pub fn to_handoff_record(self) -> String {
        format!(
            "{RECORD_PREFIX} {}:{}:{}",
            self.0.device.0, self.0.device.1, self.0.inode
        )
    }
    pub fn from_trusted_handoff(record: &str) -> Result<Self, RootScopeError> {
        if record.len() > MAX_RECORD {
            return Err(RootScopeError::InvalidRecord);
        }
        let raw = record
            .strip_prefix("pap-root-v1 ")
            .ok_or(RootScopeError::InvalidRecord)?;
        let mut parts = raw.split(':');
        fn number(part: Option<&str>) -> Result<u64, RootScopeError> {
            let value = part.ok_or(RootScopeError::InvalidRecord)?;
            if value.is_empty()
                || !value.bytes().all(|b| b.is_ascii_digit())
                || (value.len() > 1 && value.starts_with('0'))
            {
                return Err(RootScopeError::InvalidRecord);
            }
            value.parse().map_err(|_| RootScopeError::InvalidRecord)
        }
        let major =
            u32::try_from(number(parts.next())?).map_err(|_| RootScopeError::InvalidRecord)?;
        let minor =
            u32::try_from(number(parts.next())?).map_err(|_| RootScopeError::InvalidRecord)?;
        let inode = number(parts.next())?;
        if inode == 0 || parts.next().is_some() {
            return Err(RootScopeError::InvalidRecord);
        }
        Ok(Self(ObjectIdentity {
            device: (major, minor),
            inode,
        }))
    }
}

fn work_directory(root: &OwnedFd) -> Result<OwnedFd, RootScopeError> {
    Ok(openat2(
        root,
        "work",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?)
}

fn root_identity(root: &OwnedFd, outer: OuterRoot) -> Result<DirectoryIdentity, RootScopeError> {
    let (id, s) = observe(root)?;
    // Compare backing inode/device, not just a different mount ID.
    if id.object == outer.0 {
        return Err(RootScopeError::SharedOuterRoot);
    }
    if !s.stx_attributes_mask.contains(StatxAttributes::MOUNT_ROOT)
        || !s.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        || fstatfs(root)?.f_type as i64 != TMPFS_MAGIC
        || !fstatvfs(root)?
            .f_flag
            .contains(StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
        || id.uid != 0
        || id.gid != 0
        || id.mode != 0o755
    {
        return Err(RootScopeError::InvalidRootMount);
    }
    Ok(id)
}

fn work_identity(
    root: DirectoryIdentity,
    work: &OwnedFd,
) -> Result<DirectoryIdentity, RootScopeError> {
    let (id, _) = observe(work)?;
    if id.object == root.object
        || id.object.device != root.object.device
        || id.mount != root.mount
        || id.uid != super::child_profile::FIXED_UID
        || id.gid != super::child_profile::FIXED_GID
        || id.mode != 0o700
    {
        return Err(RootScopeError::InvalidWorkingDirectory);
    }
    Ok(id)
}

fn process_directory_identity(
    process: &OwnedFd,
    name: &'static str,
) -> Result<DirectoryIdentity, RootScopeError> {
    // Fixed kernel proc magic links: observe with O_PATH only. Never read
    // contents or resolve an arbitrary caller-controlled link.
    let fd = openat(
        process,
        name,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    Ok(observe(&fd)?.0)
}

fn verify_process(
    pid: u32,
    root: DirectoryIdentity,
    work: DirectoryIdentity,
) -> Result<(), RootScopeError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    for _ in 0..2 {
        if process_directory_identity(&process, "root")? != root {
            return Err(RootScopeError::ChildRootMismatch);
        }
        if process_directory_identity(&process, "cwd")? != work {
            return Err(RootScopeError::ChildWorkingDirectoryMismatch);
        }
    }
    Ok(())
}

/// Current private tmpfs root and exact /work identity. Retain both
/// descriptors to prevent object identity reuse. No FD or path is exposed.
/// This is only one component of a future trusted launcher.
pub struct RootScope {
    outer: OuterRoot,
    root: OwnedFd,
    work: OwnedFd,
    root_id: DirectoryIdentity,
    work_id: DirectoryIdentity,
}
impl RootScope {
    pub fn verify_current(
        scope: &SupervisorScope,
        outer: OuterRoot,
    ) -> Result<Self, RootScopeError> {
        scope.recheck()?;
        let root = current_root()?;
        let root_id = root_identity(&root, outer)?;
        let work = work_directory(&root)?;
        let work_id = work_identity(root_id, &work)?;
        let result = Self {
            outer,
            root,
            work,
            root_id,
            work_id,
        };
        result.recheck(scope)?;
        Ok(result)
    }
    pub fn recheck(&self, scope: &SupervisorScope) -> Result<(), RootScopeError> {
        scope.recheck()?;
        if root_identity(&self.root, self.outer)? != self.root_id
            || root_identity(&current_root()?, self.outer)? != self.root_id
            || work_identity(self.root_id, &self.work)? != self.work_id
            || work_identity(self.root_id, &work_directory(&self.root)?)? != self.work_id
        {
            return Err(RootScopeError::ScopeChanged);
        }
        // Require the supervisor itself to be in the same root and /work.
        verify_process(std::process::id(), self.root_id, self.work_id)?;
        scope.recheck()?;
        Ok(())
    }
    pub(super) fn observe_owned_pid(
        &self,
        scope: &SupervisorScope,
        pid: u32,
    ) -> Result<(), RootScopeError> {
        self.recheck(scope)?;
        verify_process(pid, self.root_id, self.work_id)?;
        self.recheck(scope)
    }
}

// Synthetic child only: the parent has already validated the full mount
// allowlist. Check the same private readonly root and cwd before mutation.
pub(super) fn verify_synthetic_child_root(outer: OuterRoot) -> Result<(), RootScopeError> {
    verify_synthetic_child_root_mode(outer, true)
}

// The App Server smoke probe uses the same bounded private tmpfs root but
// keeps /work writable for its empty, no-account CODEX_HOME directory.
#[cfg(feature = "trusted-app-server-probe")]
pub(super) fn verify_app_server_probe_child_root(
    outer: OuterRoot,
) -> Result<(), RootScopeError> {
    verify_synthetic_child_root_mode(outer, false)
}

fn verify_synthetic_child_root_mode(
    outer: OuterRoot,
    readonly: bool,
) -> Result<(), RootScopeError> {
    let root = current_root()?;
    let root_id = root_identity(&root, outer)?;
    if fstatvfs(&root)?.f_flag.contains(StatVfsMountFlags::RDONLY) != readonly {
        return Err(RootScopeError::InvalidRootMount);
    }
    let work = work_directory(&root)?;
    let work_id = work_identity(root_id, &work)?;
    verify_process(1, root_id, work_id)?;
    verify_process(std::process::id(), root_id, work_id)
}

mod mount_allowlist;
pub use mount_allowlist::{
    FrozenEntrypointBinding, FrozenExecutableView, FrozenPackageMount, MountAllowlistError,
    SyntheticMountAllowlist,
};

#[cfg(test)]
mod tests;

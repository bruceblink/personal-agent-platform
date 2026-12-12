//! Exact mount topology observation for the fixed SYNTHETIC root probe.
//!
//! This is deliberately not the future production package mount policy.
//! A readonly /usr bind view may have writable backing aliases outside this
//! namespace. The trusted host must control the root, mount operations and
//! interpreter. No mount syscall, execution authority or arbitrary policy
//! input is exposed here.
use super::{current_root, observe, DirectoryIdentity, RootScope, RootScopeError, TMPFS_MAGIC};
use crate::harness::namespace::{current_procfs, proc_directory, NamespaceError, SupervisorScope};
use rustix::fs::{
    fstatfs, fstatvfs, openat2, FileType, Mode, OFlags, ResolveFlags, StatVfsMountFlags,
    StatxAttributes, PROC_SUPER_MAGIC,
};
use rustix::io::Errno;
use std::{
    fs::File,
    io::{self, Read},
    os::fd::OwnedFd,
};

const MAX_MOUNTINFO_BYTES: u64 = 64 * 1024;
const PATHS: [&str; 3] = ["/", "/usr", "/proc"];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MountAllowlistError {
    Root(RootScopeError),
    Namespace(NamespaceError),
    InvalidRecord,
    RecordTooLarge,
    UnexpectedMount,
    DuplicateMount,
    MissingMount,
    IdentityMismatch,
    TopologyMismatch,
    PropagationNotPrivate,
    MountFlagsMismatch,
    FilesystemMismatch,
    ScopeChanged,
    InvalidInstallParent,
    UnexpectedRootEntry,
    MissingRootEntry,
    RootBudgetMismatch,
    Package(crate::harness::package::StageError),
    Io(io::ErrorKind),
}
impl From<RootScopeError> for MountAllowlistError {
    fn from(e: RootScopeError) -> Self {
        Self::Root(e)
    }
}
impl From<NamespaceError> for MountAllowlistError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}
impl From<Errno> for MountAllowlistError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}
impl From<io::Error> for MountAllowlistError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MountRecord<'a> {
    id: u64,
    parent: u64,
    device: (u32, u32),
    root: &'a str,
    path: &'a str,
    options: &'a str,
    filesystem: &'a str,
    super_options: &'a str,
}

fn decimal(value: &str) -> Result<u64, MountAllowlistError> {
    if value.is_empty()
        || !value.bytes().all(|b| b.is_ascii_digit())
        || (value.len() > 1 && value.starts_with('0'))
    {
        return Err(MountAllowlistError::InvalidRecord);
    }
    value
        .parse()
        .map_err(|_| MountAllowlistError::InvalidRecord)
}
fn device(value: &str) -> Result<(u32, u32), MountAllowlistError> {
    let (major, minor) = value
        .split_once(':')
        .ok_or(MountAllowlistError::InvalidRecord)?;
    Ok((
        u32::try_from(decimal(major)?).map_err(|_| MountAllowlistError::InvalidRecord)?,
        u32::try_from(decimal(minor)?).map_err(|_| MountAllowlistError::InvalidRecord)?,
    ))
}
fn parse_line(line: &str) -> Result<MountRecord<'_>, MountAllowlistError> {
    let (left, right) = line
        .split_once(" - ")
        .ok_or(MountAllowlistError::InvalidRecord)?;
    let mut fields = left.split_ascii_whitespace();
    let mut next = || fields.next().ok_or(MountAllowlistError::InvalidRecord);
    let id = decimal(next()?)?;
    let parent = decimal(next()?)?;
    let dev = device(next()?)?;
    let root = next()?;
    let path = next()?;
    let options = next()?;
    // This fixed test topology has no optional shared/master/propagation
    // records. Reject unknown optional fields instead of ignoring them.
    if fields.next().is_some() {
        return Err(MountAllowlistError::PropagationNotPrivate);
    }
    let mut fs = right.split_ascii_whitespace();
    let filesystem = fs.next().ok_or(MountAllowlistError::InvalidRecord)?;
    let _source = fs.next().ok_or(MountAllowlistError::InvalidRecord)?;
    let super_options = fs.next().ok_or(MountAllowlistError::InvalidRecord)?;
    if fs.next().is_some() || id == 0 || parent == 0 {
        return Err(MountAllowlistError::InvalidRecord);
    }
    Ok(MountRecord {
        id,
        parent,
        device: dev,
        root,
        path,
        options,
        filesystem,
        super_options,
    })
}
fn parse_table(info: &str) -> Result<[MountRecord<'_>; 3], MountAllowlistError> {
    parse_table_for(info, &PATHS)
}

fn parse_table_for<'a>(
    info: &'a str,
    paths: &[&str; 3],
) -> Result<[MountRecord<'a>; 3], MountAllowlistError> {
    let mut records = [None; 3];
    for line in info.lines() {
        let record = parse_line(line)?;
        let index = paths
            .iter()
            .position(|path| *path == record.path)
            .ok_or(MountAllowlistError::UnexpectedMount)?;
        if records[index].replace(record).is_some() {
            return Err(MountAllowlistError::DuplicateMount);
        }
    }
    let [Some(root), Some(usr), Some(proc)] = records else {
        return Err(MountAllowlistError::MissingMount);
    };
    if root.id == usr.id
        || root.id == proc.id
        || usr.id == proc.id
        || root.device == usr.device
        || root.device == proc.device
        || usr.device == proc.device
    {
        return Err(MountAllowlistError::DuplicateMount);
    }
    if usr.parent != root.id
        || proc.parent != root.id
        || root.parent == usr.id
        || root.parent == proc.id
    {
        return Err(MountAllowlistError::TopologyMismatch);
    }
    Ok([root, usr, proc])
}
fn has_option(value: &str, option: &str) -> bool {
    value.split(',').any(|v| v == option)
}
fn read_state(value: &str, readonly: bool) -> bool {
    let expected = if readonly { "ro" } else { "rw" };
    let opposite = if readonly { "rw" } else { "ro" };
    has_option(value, expected) && !has_option(value, opposite)
}
fn verify_record_policy(
    records: &[MountRecord<'_>; 3],
    frozen_root: bool,
) -> Result<(), MountAllowlistError> {
    for (index, record) in records.iter().enumerate() {
        if !read_state(record.options, index == 1 || (index == 0 && frozen_root))
            || !has_option(record.options, "nosuid")
            || !has_option(record.options, "nodev")
            || has_option(record.options, "noexec") != (index == 2)
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
        // The synthetic /usr bind is readonly at the mount, not necessarily
        // at the superblock. Do not assert global backing immutability.
        if index != 1 && !read_state(record.super_options, index == 0 && frozen_root) {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
        if index == 1
            && !(read_state(record.super_options, false) || read_state(record.super_options, true))
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
    }
    if records[0].filesystem != "tmpfs"
        || records[0].root != "/"
        || records[2].filesystem != "proc"
        || records[2].root != "/"
        || !matches!(records[1].root, "/" | "/usr")
        || matches!(
            records[1].filesystem,
            "proc" | "sysfs" | "devtmpfs" | "devpts" | "cgroup" | "cgroup2"
        )
    {
        return Err(MountAllowlistError::FilesystemMismatch);
    }
    Ok(())
}
fn open_fixed(root: &OwnedFd, name: &'static str) -> Result<OwnedFd, MountAllowlistError> {
    // Deliberately cross exactly one expected mount point. No arbitrary
    // paths or symlink traversal, and statx must prove MOUNT_ROOT.
    Ok(openat2(
        root,
        name,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )?)
}
fn read_mountinfo(pid: u32) -> Result<String, MountAllowlistError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    let fd = openat2(
        &process,
        "mountinfo",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    if fstatfs(&fd)?.f_type != PROC_SUPER_MAGIC
        || FileType::from_raw_mode(rustix::fs::fstat(&fd)?.st_mode) != FileType::RegularFile
    {
        return Err(MountAllowlistError::InvalidRecord);
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_MOUNTINFO_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MOUNTINFO_BYTES {
        return Err(MountAllowlistError::RecordTooLarge);
    }
    String::from_utf8(bytes).map_err(|_| MountAllowlistError::InvalidRecord)
}
fn observe_mounts(frozen_root: bool) -> Result<[DirectoryIdentity; 3], MountAllowlistError> {
    let root = current_root()?;
    let usr = open_fixed(&root, "usr")?;
    let proc = open_fixed(&root, "proc")?;
    let mut ids = Vec::with_capacity(3);
    for (index, fd) in [&root, &usr, &proc].into_iter().enumerate() {
        let (id, stat) = observe(fd)?;
        if !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
            || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        {
            return Err(MountAllowlistError::IdentityMismatch);
        }
        let flags = fstatvfs(fd)?.f_flag;
        if !flags.contains(StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
            || flags.contains(StatVfsMountFlags::RDONLY)
                != (index == 1 || (index == 0 && frozen_root))
            || flags.contains(StatVfsMountFlags::NOEXEC) != (index == 2)
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
        let magic = fstatfs(fd)?.f_type as i64;
        if (index == 0 && magic != TMPFS_MAGIC) || (index == 2 && magic != PROC_SUPER_MAGIC) {
            return Err(MountAllowlistError::FilesystemMismatch);
        }
        ids.push(id);
    }
    ids.try_into()
        .map_err(|_| MountAllowlistError::IdentityMismatch)
}
fn verify_table(
    info: &str,
    ids: &[DirectoryIdentity; 3],
    frozen_root: bool,
) -> Result<(), MountAllowlistError> {
    let records = parse_table(info)?;
    verify_record_policy(&records, frozen_root)?;
    for (record, identity) in records.iter().zip(ids) {
        if record.id != identity.mount || record.device != identity.object.device {
            return Err(MountAllowlistError::IdentityMismatch);
        }
    }
    Ok(())
}

/// Fixed synthetic root mount observation; not a production launch token.
/// Requires an already verified RootScope and live PID1 supervisor.
pub struct SyntheticMountAllowlist {
    ids: [DirectoryIdentity; 3],
    frozen_root: bool,
}
impl SyntheticMountAllowlist {
    pub fn verify_current(
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<Self, MountAllowlistError> {
        Self::verify_mode(scope, root, false)
    }

    /// The fixed synthetic executable probe freezes the entire tmpfs root
    /// (including /work). The older writable-root profile remains separate.
    /// Both the mount and its superblock must be readonly.
    pub fn verify_frozen_current(
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<Self, MountAllowlistError> {
        Self::verify_mode(scope, root, true)
    }

    pub(in crate::harness) fn is_frozen_root(&self) -> bool {
        self.frozen_root
    }

    fn verify_mode(
        scope: &SupervisorScope,
        root: &RootScope,
        frozen_root: bool,
    ) -> Result<Self, MountAllowlistError> {
        root.recheck(scope)?;
        let result = Self {
            ids: observe_mounts(frozen_root)?,
            frozen_root,
        };
        result.recheck(scope, root)?;
        Ok(result)
    }
    pub fn recheck(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        root.recheck(scope)?;
        if observe_mounts(self.frozen_root)? != self.ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        verify_table(
            &read_mountinfo(std::process::id())?,
            &self.ids,
            self.frozen_root,
        )?;
        if observe_mounts(self.frozen_root)? != self.ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        root.recheck(scope)?;
        Ok(())
    }
    pub(in crate::harness) fn observe_owned_pid(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
        pid: u32,
    ) -> Result<(), MountAllowlistError> {
        self.recheck(scope, root)?;
        verify_table(&read_mountinfo(pid)?, &self.ids, self.frozen_root)?;
        self.recheck(scope, root)
    }
}

mod frozen;
pub use frozen::{FrozenEntrypointBinding, FrozenExecutableView, FrozenPackageMount};

#[cfg(test)]
mod tests;

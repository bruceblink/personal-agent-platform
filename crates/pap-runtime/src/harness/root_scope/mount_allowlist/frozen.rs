//! Fixed frozen package and its three-file execution view.
//!
//! The original package mount and the second package-tree view stay
//! read-only and noexec. Only the three fixed, digest-bound file mounts are
//! read-only exec. This module observes the topology; the trusted host creates
//! the mounts. It does not spawn a process or grant launch authority.
use super::{
    current_root, has_option, observe, open_fixed, parse_line, read_mountinfo, read_state,
    DirectoryIdentity, MountAllowlistError, MountRecord, RootScope, SupervisorScope,
    PROC_SUPER_MAGIC, TMPFS_MAGIC,
};
use crate::harness::namespace::{current_procfs, proc_directory};
use crate::harness::package::{BoundEntrypoints, ReadOnlyPreparedLayout};
use rustix::fs::{
    fstatfs, fstatvfs, openat, openat2, statx, AtFlags, FileType, Mode, OFlags, ResolveFlags,
    StatVfsMountFlags, StatxAttributes, StatxFlags,
};
use std::os::fd::OwnedFd;

const FIXED_PATHS: [&str; 7] = [
    "/",
    "/opt/codex-package",
    "/proc",
    "/opt/pap-exec",
    "/opt/pap-exec/bin/codex",
    "/opt/pap-exec/bin/codex-exec-server",
    "/opt/pap-exec/codex-resources/bwrap",
];
const FILE_PATHS: [&str; 3] = [
    "bin/codex",
    "bin/codex-exec-server",
    "codex-resources/bwrap",
];
const ROOT_BYTES: u64 = 128 * 1024 * 1024;
const ROOT_INODES: u64 = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ExecutableFileIdentity {
    device: (u32, u32),
    inode: u64,
    mount: u64,
    uid: u32,
    gid: u32,
    mode: u16,
    links: u32,
    size: u64,
}

struct InstalledMounts {
    directories: [DirectoryIdentity; 4], // root, package, proc, package alias
    files: [ExecutableFileIdentity; 3],
    package: OwnedFd,
    alias: OwnedFd,
    executable_files: [OwnedFd; 3],
}

fn require_names<const N: usize>(
    directory: &OwnedFd,
    expected: [&str; N],
) -> Result<(), MountAllowlistError> {
    // O_PATH descriptors identify objects but cannot perform getdents.
    // Obtain a readable FD relative to that object, never via a new path.
    let readable = openat2(
        directory,
        ".",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    if observe(&readable)?.0 != observe(directory)?.0 {
        return Err(MountAllowlistError::IdentityMismatch);
    }
    let mut seen = [false; N];
    for entry in rustix::fs::Dir::read_from(&readable)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        let i = expected
            .iter()
            .position(|item| item.as_bytes() == name)
            .ok_or(MountAllowlistError::UnexpectedRootEntry)?;
        if seen[i] {
            return Err(MountAllowlistError::UnexpectedRootEntry);
        }
        seen[i] = true;
    }
    if !seen.into_iter().all(|present| present) {
        return Err(MountAllowlistError::MissingRootEntry);
    }
    Ok(())
}

fn verify_root_budget(
    blocks: u64,
    block_bytes: u64,
    inodes: u64,
) -> Result<(), MountAllowlistError> {
    if blocks.checked_mul(block_bytes) != Some(ROOT_BYTES) || inodes != ROOT_INODES {
        return Err(MountAllowlistError::RootBudgetMismatch);
    }
    Ok(())
}

fn directory_flags(
    fd: &OwnedFd,
    readonly: bool,
    noexec: bool,
    filesystem: i64,
) -> Result<(), MountAllowlistError> {
    let (_, stat) = observe(fd)?;
    if !stat
        .stx_attributes_mask
        .contains(StatxAttributes::MOUNT_ROOT)
        || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
    {
        return Err(MountAllowlistError::IdentityMismatch);
    }
    let flags = fstatvfs(fd)?.f_flag;
    if !flags.contains(StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
        || flags.contains(StatVfsMountFlags::RDONLY) != readonly
        || flags.contains(StatVfsMountFlags::NOEXEC) != noexec
    {
        return Err(MountAllowlistError::MountFlagsMismatch);
    }
    if fstatfs(fd)?.f_type as i64 != filesystem {
        return Err(MountAllowlistError::FilesystemMismatch);
    }
    Ok(())
}

fn open_exec_file(alias: &OwnedFd, path: &str) -> Result<OwnedFd, MountAllowlistError> {
    // Intentionally permit crossing only the fixed file-level mount. The
    // exact mount ID and root are checked below against mountinfo.
    Ok(openat2(
        alias,
        path,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )?)
}

fn observe_exec_file(fd: &OwnedFd) -> Result<ExecutableFileIdentity, MountAllowlistError> {
    let required = StatxFlags::TYPE
        | StatxFlags::MODE
        | StatxFlags::INO
        | StatxFlags::MNT_ID
        | StatxFlags::UID
        | StatxFlags::GID
        | StatxFlags::NLINK
        | StatxFlags::SIZE;
    let stat = statx(
        fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        required,
    )?;
    if !StatxFlags::from_bits_retain(stat.stx_mask).contains(required)
        || !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
        || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        || FileType::from_raw_mode(u32::from(stat.stx_mode)) != FileType::RegularFile
        || stat.stx_mode & 0o7777 != 0o555
        || stat.stx_uid != 0
        || stat.stx_gid != 0
        || stat.stx_nlink != 1
        || stat.stx_ino == 0
        || stat.stx_mnt_id == 0
        || stat.stx_size == 0
        || stat.stx_size > 512 * 1024 * 1024
    {
        return Err(MountAllowlistError::IdentityMismatch);
    }
    let flags = fstatvfs(fd)?.f_flag;
    if !flags
        .contains(StatVfsMountFlags::RDONLY | StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
        || flags.contains(StatVfsMountFlags::NOEXEC)
    {
        return Err(MountAllowlistError::MountFlagsMismatch);
    }
    if fstatfs(fd)?.f_type as i64 != TMPFS_MAGIC {
        return Err(MountAllowlistError::FilesystemMismatch);
    }
    Ok(ExecutableFileIdentity {
        device: (stat.stx_dev_major, stat.stx_dev_minor),
        inode: stat.stx_ino,
        mount: stat.stx_mnt_id,
        uid: stat.stx_uid,
        gid: stat.stx_gid,
        mode: stat.stx_mode & 0o7777,
        links: stat.stx_nlink,
        size: stat.stx_size,
    })
}

fn observe_installed() -> Result<InstalledMounts, MountAllowlistError> {
    let root = current_root()?;
    let root_id = observe(&root)?.0;
    require_names(&root, ["work", "opt", "proc"])?;
    let budget = fstatvfs(&root)?;
    verify_root_budget(budget.f_blocks, budget.f_frsize, budget.f_files)?;
    directory_flags(&root, false, true, TMPFS_MAGIC)?;

    let opt = openat2(
        &root,
        "opt",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    let opt_id = observe(&opt)?.0;
    if opt_id.mount != root_id.mount
        || opt_id.object.device != root_id.object.device
        || opt_id.uid != 0
        || opt_id.gid != 0
        || opt_id.mode != 0o755
    {
        return Err(MountAllowlistError::InvalidInstallParent);
    }
    require_names(&opt, ["codex-package", "pap-exec"])?;

    let package = open_fixed(&opt, "codex-package")?;
    let alias = open_fixed(&opt, "pap-exec")?;
    let proc = open_fixed(&root, "proc")?;
    directory_flags(&package, true, true, TMPFS_MAGIC)?;
    directory_flags(&alias, true, true, TMPFS_MAGIC)?;
    directory_flags(&proc, false, true, PROC_SUPER_MAGIC)?;

    let package_id = observe(&package)?.0;
    let alias_id = observe(&alias)?.0;
    if package_id.object != alias_id.object
        || package_id.uid != alias_id.uid
        || package_id.gid != alias_id.gid
        || package_id.mode != alias_id.mode
        || package_id.mount == alias_id.mount
    {
        return Err(MountAllowlistError::IdentityMismatch);
    }

    let mut executable_files = Vec::with_capacity(FILE_PATHS.len());
    let mut file_ids = Vec::with_capacity(FILE_PATHS.len());
    for path in FILE_PATHS {
        let fd = open_exec_file(&alias, path)?;
        let identity = observe_exec_file(&fd)?;
        if identity.device != package_id.object.device
            || identity.mount == alias_id.mount
            || identity.mount == package_id.mount
            || file_ids
                .iter()
                .any(|old: &ExecutableFileIdentity| old.mount == identity.mount)
        {
            return Err(MountAllowlistError::IdentityMismatch);
        }
        file_ids.push(identity);
        executable_files.push(fd);
    }
    let directories = [root_id, package_id, observe(&proc)?.0, alias_id];
    let files: [ExecutableFileIdentity; 3] = file_ids
        .try_into()
        .map_err(|_| MountAllowlistError::IdentityMismatch)?;
    let executable_files: [OwnedFd; 3] = executable_files
        .try_into()
        .map_err(|_| MountAllowlistError::IdentityMismatch)?;
    Ok(InstalledMounts {
        directories,
        files,
        package,
        alias,
        executable_files,
    })
}

fn verify_policy(records: &[MountRecord<'_>; 7]) -> Result<(), MountAllowlistError> {
    let roots = [
        ("/", "tmpfs", false, true),
        ("/opt/codex-package", "tmpfs", true, true),
        ("/proc", "proc", false, true),
        ("/opt/pap-exec", "tmpfs", true, true),
        ("/opt/pap-exec/bin/codex", "tmpfs", true, false),
        ("/opt/pap-exec/bin/codex-exec-server", "tmpfs", true, false),
        ("/opt/pap-exec/codex-resources/bwrap", "tmpfs", true, false),
    ];
    let mount_roots = [
        "/",
        "/",
        "/",
        "/",
        "/bin/codex",
        "/bin/codex-exec-server",
        "/codex-resources/bwrap",
    ];
    for (index, record) in records.iter().enumerate() {
        let (path, filesystem, readonly, noexec) = roots[index];
        if record.path != path
            || record.root != mount_roots[index]
            || record.filesystem != filesystem
            || !read_state(record.options, readonly)
            || !read_state(record.super_options, readonly)
            || !["nosuid", "nodev"]
                .iter()
                .all(|flag| has_option(record.options, flag))
            || has_option(record.options, "noexec") != noexec
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
    }
    Ok(())
}

fn verify_table(info: &str, observed: &InstalledMounts) -> Result<(), MountAllowlistError> {
    let mut slots: [Option<MountRecord<'_>>; 7] = [None; 7];
    for line in info.lines() {
        let record = parse_line(line)?;
        let index = FIXED_PATHS
            .iter()
            .position(|path| *path == record.path)
            .ok_or(MountAllowlistError::UnexpectedMount)?;
        if slots[index].replace(record).is_some() {
            return Err(MountAllowlistError::DuplicateMount);
        }
    }
    let records: [MountRecord<'_>; 7] = slots
        .map(|record| record.ok_or(MountAllowlistError::MissingMount))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| MountAllowlistError::MissingMount)?;
    verify_policy(&records)?;

    for (record, identity) in records[..4].iter().zip(&observed.directories) {
        if record.id != identity.mount || record.device != identity.object.device {
            return Err(MountAllowlistError::IdentityMismatch);
        }
    }
    for (record, identity) in records[4..].iter().zip(&observed.files) {
        if record.id != identity.mount || record.device != identity.device {
            return Err(MountAllowlistError::IdentityMismatch);
        }
    }
    verify_topology(&records)
}

fn verify_topology(records: &[MountRecord<'_>; 7]) -> Result<(), MountAllowlistError> {
    let root_id = records[0].id;
    let alias_id = records[3].id;
    if records[1].parent != root_id
        || records[2].parent != root_id
        || records[3].parent != root_id
        || records[4..].iter().any(|record| record.parent != alias_id)
    {
        return Err(MountAllowlistError::TopologyMismatch);
    }
    if records
        .iter()
        .map(|record| record.id)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != 7
        || records[1].device != records[3].device
        || records[4..]
            .iter()
            .any(|record| record.device != records[1].device)
    {
        return Err(MountAllowlistError::IdentityMismatch);
    }
    Ok(())
}

/// The original fixed package remains readonly/noexec. The trusted host also
/// creates a readonly/noexec tree alias and exactly three readonly/exec file
/// mounts. All seven mount records are checked as one fixed topology.
pub struct FrozenPackageMount<'a> {
    layout: &'a ReadOnlyPreparedLayout,
    directories: [DirectoryIdentity; 4],
    files: [ExecutableFileIdentity; 3],
}

impl<'a> FrozenPackageMount<'a> {
    pub fn verify_current(
        scope: &SupervisorScope,
        root: &RootScope,
        layout: &'a ReadOnlyPreparedLayout,
    ) -> Result<Self, MountAllowlistError> {
        root.recheck(scope)?;
        let observed = observe_installed()?;
        verify_table(&read_mountinfo(std::process::id())?, &observed)?;
        let result = Self {
            layout,
            directories: observed.directories,
            files: observed.files,
        };
        result.recheck(scope, root)?;
        Ok(result)
    }

    fn require_same_observation(
        &self,
        observed: &InstalledMounts,
    ) -> Result<(), MountAllowlistError> {
        if observed.directories != self.directories || observed.files != self.files {
            return Err(MountAllowlistError::ScopeChanged);
        }
        Ok(())
    }

    /// Verify the fixed three ELF profiles on the original readonly/noexec
    /// package mount. The execution aliases are checked separately.
    pub fn verify_executable_profiles(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        self.recheck(scope, root)?;
        self.layout
            .verify_executable_profiles_with_exec_aliases()
            .map_err(MountAllowlistError::Package)?;
        self.recheck(scope, root)
    }

    /// Bind the three fixed digest/ELF-verified source descriptors. The
    /// returned evidence is not a launch permit or an executable FD.
    pub fn bind_entrypoints(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<FrozenEntrypointBinding<'_, 'a>, MountAllowlistError> {
        self.recheck(scope, root)?;
        let binding = FrozenEntrypointBinding {
            mount: self,
            images: self
                .layout
                .bind_entrypoints_with_exec_aliases()
                .map_err(MountAllowlistError::Package)?,
        };
        binding.recheck(scope, root)?;
        Ok(binding)
    }

    pub fn recheck(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        root.recheck(scope)?;
        let observed = observe_installed()?;
        self.require_same_observation(&observed)?;
        verify_table(&read_mountinfo(std::process::id())?, &observed)?;
        self.layout
            .verify_bound_root_with_exec_aliases(&observed.package)
            .map_err(MountAllowlistError::Package)?;
        self.layout
            .verify_alias_root_with_exec_aliases(&observed.alias)
            .map_err(MountAllowlistError::Package)?;
        let after = observe_installed()?;
        self.require_same_observation(&after)?;
        verify_table(&read_mountinfo(std::process::id())?, &after)?;
        root.recheck(scope)?;
        Ok(())
    }
}

/// Retained source descriptors plus a verified view of the three exact
/// readonly/exec aliases. This is evidence only; it does not spawn a process.
pub struct FrozenEntrypointBinding<'mount, 'layout> {
    mount: &'mount FrozenPackageMount<'layout>,
    images: BoundEntrypoints,
}

impl<'mount, 'layout> FrozenEntrypointBinding<'mount, 'layout> {
    pub fn count(&self) -> usize {
        self.images.count()
    }

    pub fn recheck(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        self.mount.recheck(scope, root)?;
        let observed = observe_installed()?;
        self.mount.require_same_observation(&observed)?;
        self.mount
            .layout
            .recheck_entrypoints_with_exec_aliases(&observed.package, &self.images)
            .map_err(MountAllowlistError::Package)?;
        for (index, fd) in observed.executable_files.iter().enumerate() {
            self.images
                .verify_exec_alias(index, fd)
                .map_err(MountAllowlistError::Package)?;
            if observe_exec_file(fd)? != observed.files[index] {
                return Err(MountAllowlistError::ScopeChanged);
            }
        }
        let after = observe_installed()?;
        self.mount.require_same_observation(&after)?;
        verify_table(&read_mountinfo(std::process::id())?, &after)?;
        root.recheck(scope).map_err(MountAllowlistError::Root)
    }

    pub fn verify_exec_view<'binding>(
        &'binding self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<FrozenExecutableView<'binding, 'mount, 'layout>, MountAllowlistError> {
        self.recheck(scope, root)?;
        let observed = observe_installed()?;
        self.mount.require_same_observation(&observed)?;
        for (index, fd) in observed.executable_files.iter().enumerate() {
            self.images
                .verify_exec_alias(index, fd)
                .map_err(MountAllowlistError::Package)?;
        }
        let view = FrozenExecutableView {
            binding: self,
            alias: observed.alias,
            files: observed.executable_files,
            identities: observed.files,
        };
        view.recheck(scope, root)?;
        Ok(view)
    }
}

pub struct FrozenExecutableView<'binding, 'mount, 'layout> {
    binding: &'binding FrozenEntrypointBinding<'mount, 'layout>,
    alias: OwnedFd,
    files: [OwnedFd; 3],
    identities: [ExecutableFileIdentity; 3],
}

fn match_app_server_identity(
    expected: ExecutableFileIdentity,
    running: ExecutableFileIdentity,
) -> Result<(), MountAllowlistError> {
    if expected != running {
        return Err(MountAllowlistError::IdentityMismatch);
    }
    Ok(())
}

impl FrozenExecutableView<'_, '_, '_> {
    /// The retained first alias is the fixed Codex executable, not the
    /// exec-server or bwrap helper. Observe the kernel executable object
    /// of a live child owned by the trusted supervisor. No bare PID or FD
    /// is available to public callers; this is not atomic exec evidence.
    pub(in crate::harness) fn observe_owned_app_server(
        &self,
        pid: u32,
    ) -> Result<(), MountAllowlistError> {
        let expected = self.identities[0];
        let proc = current_procfs()?;
        let process = proc_directory(&proc, &pid.to_string())?;
        for _ in 0..2 {
            match_app_server_identity(expected, observe_exec_file(&self.files[0])?)?;
            // Follow only the fixed, kernel-provided exe magic link.
            let running = openat(
                &process,
                "exe",
                OFlags::PATH | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            match_app_server_identity(expected, observe_exec_file(&running)?)?;
        }
        match_app_server_identity(expected, observe_exec_file(&self.files[0])?)
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }

    pub fn recheck(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        self.binding.recheck(scope, root)?;
        let alias_id = observe(&self.alias)?.0;
        if alias_id != self.binding.mount.directories[3]
            || self.identities != self.binding.mount.files
        {
            return Err(MountAllowlistError::ScopeChanged);
        }
        for (index, fd) in self.files.iter().enumerate() {
            self.binding
                .images
                .verify_exec_alias(index, fd)
                .map_err(MountAllowlistError::Package)?;
            if observe_exec_file(fd)? != self.identities[index] {
                return Err(MountAllowlistError::ScopeChanged);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

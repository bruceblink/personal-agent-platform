//! Fixed pre-execution installation mount contract. No host /usr bind,
//! executable mount, process spawn, or production authorization.
//! The trusted host creates and freezes the pinned package and establishes
//! the private root before invoking this observer. The retained typed
//! ReadOnlyPreparedLayout binds the mounted path to the checked bytes.
use super::{
    current_root, has_option, observe, open_fixed, parse_table_for, read_mountinfo, read_state,
    DirectoryIdentity, MountAllowlistError, MountRecord, RootScope, SupervisorScope,
    PROC_SUPER_MAGIC, TMPFS_MAGIC,
};
use crate::harness::package::{BoundEntrypoints, ReadOnlyPreparedLayout};
use rustix::fs::{
    fstatfs, fstatvfs, openat2, Dir, Mode, OFlags, ResolveFlags, StatVfsMountFlags, StatxAttributes,
};
use std::os::fd::OwnedFd;

const FIXED_PATHS: [&str; 3] = ["/", "/opt/codex-package", "/proc"];
const ROOT_BYTES: u64 = 128 * 1024 * 1024;
const ROOT_INODES: u64 = 256;

// This pre-execution profile intentionally has an empty fixed root layout
// apart from /work, /opt, and /proc. /work contents are not enumerated here:
// they may belong to the trusted task fixture. The package tree is checked
// independently through the typed frozen-layout handle.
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
    for entry in Dir::read_from(&readable)? {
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

fn verify_policy(records: &[MountRecord<'_>; 3]) -> Result<(), MountAllowlistError> {
    for (i, record) in records.iter().enumerate() {
        // All three mounts remain non-executable. Both mount and entire
        // package filesystem must be read-only; a ro bind on rw backing
        // is not accepted.
        if !read_state(record.options, i == 1)
            || !read_state(record.super_options, i == 1)
            || !["nosuid", "nodev", "noexec"]
                .iter()
                .all(|flag| has_option(record.options, flag))
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
        let expected = if i == 2 { "proc" } else { "tmpfs" };
        if record.filesystem != expected || record.root != "/" {
            return Err(MountAllowlistError::FilesystemMismatch);
        }
    }
    Ok(())
}

fn observe_installed() -> Result<([DirectoryIdentity; 3], OwnedFd), MountAllowlistError> {
    let root = current_root()?;
    let root_id = observe(&root)?.0;
    require_names(&root, ["work", "opt", "proc"])?;
    let budget = fstatvfs(&root)?;
    verify_root_budget(budget.f_blocks, budget.f_frsize, budget.f_files)?;
    // /opt is an ordinary root-owned directory of the private root, not
    // a separate mount or alias. Cross the mount boundary only for the
    // exact child name, then require its actual mount-root identity.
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
    require_names(&opt, ["codex-package"])?;
    let package = open_fixed(&opt, "codex-package")?;
    let proc = open_fixed(&root, "proc")?;
    let mut ids = [root_id; 3];
    for (i, fd) in [&root, &package, &proc].into_iter().enumerate() {
        let (identity, stat) = observe(fd)?;
        if !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
            || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        {
            return Err(MountAllowlistError::IdentityMismatch);
        }
        let flags = fstatvfs(fd)?.f_flag;
        if !flags.contains(
            StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV | StatVfsMountFlags::NOEXEC,
        ) || flags.contains(StatVfsMountFlags::RDONLY) != (i == 1)
        {
            return Err(MountAllowlistError::MountFlagsMismatch);
        }
        let expected = if i == 2 {
            PROC_SUPER_MAGIC
        } else {
            TMPFS_MAGIC
        };
        if fstatfs(fd)?.f_type as i64 != expected {
            return Err(MountAllowlistError::FilesystemMismatch);
        }
        ids[i] = identity;
    }
    Ok((ids, package))
}

fn verify_table(info: &str, ids: &[DirectoryIdentity; 3]) -> Result<(), MountAllowlistError> {
    let records = parse_table_for(info, &FIXED_PATHS)?;
    verify_policy(&records)?;
    for (record, identity) in records.iter().zip(ids) {
        if record.id != identity.mount || record.device != identity.object.device {
            return Err(MountAllowlistError::IdentityMismatch);
        }
    }
    Ok(())
}

/// A checked, frozen installation at the fixed path in a private root.
/// Holds a borrow of the typed verified package evidence, not an arbitrary
/// path, executable fd, or launch token. No host interpreter mount allowed.
pub struct FrozenPackageMount<'a> {
    layout: &'a ReadOnlyPreparedLayout,
    ids: [DirectoryIdentity; 3],
}

impl<'a> FrozenPackageMount<'a> {
    pub fn verify_current(
        scope: &SupervisorScope,
        root: &RootScope,
        layout: &'a ReadOnlyPreparedLayout,
    ) -> Result<Self, MountAllowlistError> {
        root.recheck(scope)?;
        let (ids, _) = observe_installed()?;
        let result = Self { layout, ids };
        result.recheck(scope, root)?;
        Ok(result)
    }

    /// Verify the fixed three ELF profiles while the installation remains
    /// frozen and noexec. No executable descriptor or launch token escapes.
    pub fn verify_executable_profiles(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        self.recheck(scope, root)?;
        self.layout
            .verify_executable_profiles()
            .map_err(MountAllowlistError::Package)?;
        self.recheck(scope, root)
    }

    /// Bind the three fixed digest/ELF-verified entrypoints to this exact
    /// frozen installation. This cannot launch, remount or export FDs.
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
                .bind_entrypoints()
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
        let (ids, opened) = observe_installed()?;
        if ids != self.ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        verify_table(&read_mountinfo(std::process::id())?, &ids)?;
        self.layout
            .verify_bound_root(&opened)
            .map_err(MountAllowlistError::Package)?;
        // Full package content verification is potentially long; re-open
        // the actual fixed location afterwards instead of relying only on
        // the originally held directory descriptor.
        if observe_installed()?.0 != ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        verify_table(&read_mountinfo(std::process::id())?, &ids)?;
        root.recheck(scope)?;
        Ok(())
    }
}

/// Point-in-time pre-execution identity evidence, tied to the retained
/// frozen layout and verified mount. Not a launch permit or executable FD.
pub struct FrozenEntrypointBinding<'mount, 'layout> {
    mount: &'mount FrozenPackageMount<'layout>,
    images: BoundEntrypoints,
}

impl FrozenEntrypointBinding<'_, '_> {
    pub fn count(&self) -> usize {
        self.images.count()
    }

    pub fn recheck(
        &self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), MountAllowlistError> {
        self.mount.recheck(scope, root)?;
        let (ids, opened) = observe_installed()?;
        if ids != self.mount.ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        self.mount
            .layout
            .recheck_entrypoints(&opened, &self.images)
            .map_err(MountAllowlistError::Package)?;
        if observe_installed()?.0 != ids {
            return Err(MountAllowlistError::ScopeChanged);
        }
        verify_table(&read_mountinfo(std::process::id())?, &ids)?;
        root.recheck(scope).map_err(MountAllowlistError::Root)
    }
}

#[cfg(test)]
mod tests;

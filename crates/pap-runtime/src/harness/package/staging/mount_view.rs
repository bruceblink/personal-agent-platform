//! Observe the actual kernel mount backing a fixed staged package.
//!
//! The host creates the isolated read-only view; this module never mounts,
//! remounts, changes namespace, relaxes permissions, or starts a program.
//! It does not certify that writable aliases are absent. Only a trusted
//! installer that owns the backing filesystem and the mount namespace may
//! provide a view; the eventual launcher must prove those extra conditions.
use super::{manifest, verify_tree, StageError};
use rustix::fs::{fstatvfs, statx, AtFlags, StatVfsMountFlags, Statx, StatxAttributes, StatxFlags};
use std::os::fd::{AsFd, OwnedFd};

pub(super) fn observation(fd: impl AsFd) -> Result<Statx, StageError> {
    let required =
        StatxFlags::TYPE | StatxFlags::INO | StatxFlags::UID | StatxFlags::GID | StatxFlags::MNT_ID;
    let stat = statx(
        fd,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        required,
    )
    .map_err(|_| StageError::MountIdentityUnavailable)?;
    if !StatxFlags::from_bits_retain(stat.stx_mask).contains(required) || stat.stx_mnt_id == 0 {
        return Err(StageError::MountIdentityUnavailable);
    }
    Ok(stat)
}

/// Mount IDs are scoped to the trusted namespace and retained root descriptor.
/// They are not durable global identifiers, nor authorization evidence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct TreeIdentity {
    mount_id: u64,
    device: (u32, u32),
    inode: u64,
    uid: u32,
    gid: u32,
}

impl TreeIdentity {
    fn from_stat(stat: Statx) -> Self {
        Self {
            mount_id: stat.stx_mnt_id,
            device: (stat.stx_dev_major, stat.stx_dev_minor),
            inode: stat.stx_ino,
            uid: stat.stx_uid,
            gid: stat.stx_gid,
        }
    }

    pub(super) fn capture(fd: impl AsFd) -> Result<Self, StageError> {
        Ok(Self::from_stat(observation(fd)?))
    }

    fn same_owner_mount(self, other: Self) -> bool {
        self.mount_id == other.mount_id
            && self.device == other.device
            && self.uid == other.uid
            && self.gid == other.gid
    }

    pub(super) fn same_backing_inode(self, other: Self) -> bool {
        self.device == other.device
            && self.inode == other.inode
            && self.uid == other.uid
            && self.gid == other.gid
    }

    pub(super) fn check_member(self, fd: impl AsFd) -> Result<(), StageError> {
        if !self.same_owner_mount(Self::capture(fd)?) {
            return Err(StageError::InvalidTree);
        }
        Ok(())
    }

    pub(super) fn check_root(self, fd: impl AsFd) -> Result<(), StageError> {
        if self != Self::capture(fd)? {
            return Err(StageError::InvalidTree);
        }
        Ok(())
    }
}

fn required_flags() -> StatVfsMountFlags {
    StatVfsMountFlags::RDONLY
        | StatVfsMountFlags::NOSUID
        | StatVfsMountFlags::NODEV
        | StatVfsMountFlags::NOEXEC
}

fn check_flags(
    flags: StatVfsMountFlags,
    supported: StatxAttributes,
    attributes: StatxAttributes,
) -> Result<(), StageError> {
    if !supported.contains(StatxAttributes::MOUNT_ROOT) {
        return Err(StageError::MountIdentityUnavailable);
    }
    if !attributes.contains(StatxAttributes::MOUNT_ROOT) || !flags.contains(required_flags()) {
        return Err(StageError::ReadOnlyMountRequired);
    }
    Ok(())
}

fn require_readonly_mount(root: &OwnedFd) -> Result<TreeIdentity, StageError> {
    let stat = observation(root)?;
    let flags = fstatvfs(root)?.f_flag;
    check_flags(flags, stat.stx_attributes_mask, stat.stx_attributes)?;
    Ok(TreeIdentity::from_stat(stat))
}

/// A completely rechecked, non-executable read-only mounted *view* of the
/// staged release. Private FD; not a launch token, not a proof of backing
/// filesystem immutability. Revalidation is mandatory before further use.
pub struct ReadOnlyPackageView {
    root: OwnedFd,
    identity: TreeIdentity,
}

impl ReadOnlyPackageView {
    pub fn verify_integrity(&self) -> Result<(), StageError> {
        self.identity.check_root(&self.root)?;
        if require_readonly_mount(&self.root)? != self.identity {
            return Err(StageError::InvalidTree);
        }
        verify_tree(&self.root, manifest::ENTRIES)?;
        // Recheck after the potentially long content reads.
        if require_readonly_mount(&self.root)? != self.identity {
            return Err(StageError::InvalidTree);
        }
        Ok(())
    }
}

pub(super) fn verify_mounted_view(
    original: TreeIdentity,
    root: OwnedFd,
) -> Result<ReadOnlyPackageView, StageError> {
    let identity = require_readonly_mount(&root)?;
    if !original.same_backing_inode(identity) {
        return Err(StageError::InvalidTree);
    }
    let view = ReadOnlyPackageView { root, identity };
    view.verify_integrity()?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::package::staging::open_directory;
    use std::fs::File;

    #[test]
    fn every_mount_flag_and_explicit_mount_root_are_required() {
        let root = StatxAttributes::MOUNT_ROOT;
        assert_eq!(check_flags(required_flags(), root, root), Ok(()));
        for flag in [
            StatVfsMountFlags::RDONLY,
            StatVfsMountFlags::NOSUID,
            StatVfsMountFlags::NODEV,
            StatVfsMountFlags::NOEXEC,
        ] {
            assert_eq!(
                check_flags(required_flags() - flag, root, root),
                Err(StageError::ReadOnlyMountRequired)
            );
        }
        assert_eq!(
            check_flags(required_flags(), root, StatxAttributes::empty()),
            Err(StageError::ReadOnlyMountRequired)
        );
        assert_eq!(
            check_flags(required_flags(), StatxAttributes::empty(), root),
            Err(StageError::MountIdentityUnavailable)
        );
    }

    #[test]
    fn real_mount_id_and_inode_are_observed_without_path_reopen() {
        let root: OwnedFd = File::open("/").unwrap().into();
        let proc_root: OwnedFd = File::open("/proc").unwrap().into();
        let host = TreeIdentity::capture(&root).unwrap();
        let other = TreeIdentity::capture(&proc_root).unwrap();
        assert_ne!(host.mount_id, other.mount_id);
        assert_eq!(host.check_member(&proc_root), Err(StageError::InvalidTree));
        // NO_XDEV rejects a real mount boundary before opening a descendant.
        assert!(open_directory(&root, "proc").is_err());
        assert_eq!(host.check_root(&root), Ok(()));
    }

    #[test]
    fn inode_owner_and_device_are_bound_independently_of_mount_id() {
        let root: OwnedFd = File::open("/").unwrap().into();
        let observed = TreeIdentity::capture(&root).unwrap();
        let mut different = observed;
        different.mount_id ^= 1;
        assert!(observed.same_backing_inode(different));
        assert!(!observed.same_owner_mount(different));
        different = observed;
        different.inode ^= 1;
        assert!(!observed.same_backing_inode(different));
        assert!(observed.same_owner_mount(different));
        different = observed;
        different.uid ^= 1;
        assert!(!observed.same_backing_inode(different));
        assert!(!observed.same_owner_mount(different));
        different = observed;
        different.gid ^= 1;
        assert!(!observed.same_backing_inode(different));
        assert!(!observed.same_owner_mount(different));
        different = observed;
        different.device.1 ^= 1;
        assert!(!observed.same_backing_inode(different));
        assert!(!observed.same_owner_mount(different));
    }
}

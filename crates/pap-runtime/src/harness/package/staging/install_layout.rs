//! Minimal permission projection for the fixed synthetic App Server profile.
//!
//! The tree must remain on a dedicated root-owned noexec/nosuid/nodev tmpfs
//! during preparation and subsequent read-only recheck. These handles are
//! not launch authorization. The trusted host owns the namespace and backing
//! filesystem; a later isolated launcher must separately verify execution,
//! credentials, feature availability, budgets and process reclamation.
use super::mount_view::observation;
use super::{
    manifest, mode_matches, open_directory, open_file, parent_dir, verify_tree_modes, Entry,
    StageError, StagedPackage, TreeIdentity, FINAL_DIR, FINAL_FILE,
};
use rustix::fs::{fchmod, fstatfs, fstatvfs, Mode, StatVfsMountFlags, StatxAttributes};
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

const EXECUTABLES: [&str; 3] = [
    "bin/codex",
    "bin/codex-exec-server",
    "codex-resources/bwrap",
];
const READABLE_METADATA: &str = "codex-package.json";
const PUBLIC_DIRS: [&str; 4] = ["", "bin", "codex-path", "codex-resources"];
const MAX_TMPFS_BYTES: u64 = 768 * 1024 * 1024;
const MIN_TMPFS_BYTES: u64 = 540_530_246;
const MAX_INODES: u64 = 128;
const MAX_MOUNTINFO: u64 = 1024 * 1024;
// Linux filesystem magic for procfs, not an arbitrary caller-provided text file.
const PROC_SUPER_MAGIC: i64 = 0x9fa0;

fn directory_mode(path: &str) -> u32 {
    if PUBLIC_DIRS.contains(&path) {
        0o555
    } else {
        FINAL_DIR
    }
}

fn file_mode(entry: &Entry) -> u32 {
    if EXECUTABLES.contains(&entry.path) {
        0o555
    } else if entry.path == READABLE_METADATA {
        0o444
    } else {
        FINAL_FILE
    }
}

fn validate_profile(entries: &[Entry]) -> Result<(), StageError> {
    for path in EXECUTABLES {
        if entries
            .iter()
            .filter(|e| e.path == path && !e.directory && e.archive_mode & 0o111 != 0)
            .count()
            != 1
        {
            return Err(StageError::InvalidInstallLayout);
        }
    }
    if entries
        .iter()
        .filter(|e| e.path == READABLE_METADATA && !e.directory)
        .count()
        != 1
    {
        return Err(StageError::InvalidInstallLayout);
    }
    for path in PUBLIC_DIRS.into_iter().filter(|path| !path.is_empty()) {
        if entries
            .iter()
            .filter(|e| e.path == path && e.directory)
            .count()
            != 1
        {
            return Err(StageError::InvalidInstallLayout);
        }
    }
    Ok(())
}

fn mount_flags_ok(flags: StatVfsMountFlags, readonly: bool) -> bool {
    flags.contains(StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV | StatVfsMountFlags::NOEXEC)
        && flags.contains(StatVfsMountFlags::RDONLY) == readonly
}

fn option_present(options: &str, needle: &str) -> bool {
    options.split(',').any(|item| item == needle)
}

// Require both per-mount and backing superblock state. Inspect the trusted
// current namespace, not an assertion from the host or a user-supplied path.
// Other namespaces and a malicious privileged host remain outside the proof.
fn dedicated_mount(info: &str, device: &str, id: u64, readonly: bool) -> bool {
    let mut count = 0;
    let state = if readonly { "ro" } else { "rw" };
    let opposite = if readonly { "rw" } else { "ro" };
    for line in info.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            return false;
        };
        let fields: Vec<_> = left.split_ascii_whitespace().collect();
        let fs: Vec<_> = right.split_ascii_whitespace().collect();
        if fields.len() < 6 || fs.len() != 3 {
            return false;
        }
        if fields[2] != device {
            continue;
        }
        count += 1;
        if fields[0].parse::<u64>().ok() != Some(id)
            || fields[3] != "/"
            || fields.len() != 6
            || fs[0] != "tmpfs"
            || ![state, "nosuid", "nodev", "noexec"]
                .iter()
                .all(|x| option_present(fields[5], x))
            || option_present(fields[5], opposite)
            || !option_present(fs[2], state)
            || option_present(fs[2], opposite)
        {
            return false;
        }
    }
    count == 1
}

const EXEC_VIEW_MOUNTS: [(&str, &str, bool); 5] = [
    ("/opt/codex-package", "/", true),
    ("/opt/pap-exec", "/", true),
    ("/opt/pap-exec/bin/codex", "/bin/codex", false),
    (
        "/opt/pap-exec/bin/codex-exec-server",
        "/bin/codex-exec-server",
        false,
    ),
    (
        "/opt/pap-exec/codex-resources/bwrap",
        "/codex-resources/bwrap",
        false,
    ),
];

// The original package mount stays noexec. Only the three exact file-level
// bind mounts may clear noexec. The higher-level FrozenPackageMount parser
// independently verifies the full seven-mount topology and parent IDs.
fn dedicated_mount_with_exec_aliases(info: &str, device: &str, id: u64) -> bool {
    let mut seen = [false; EXEC_VIEW_MOUNTS.len()];
    let mut count = 0;
    for line in info.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            return false;
        };
        let fields: Vec<_> = left.split_ascii_whitespace().collect();
        let fs: Vec<_> = right.split_ascii_whitespace().collect();
        if fields.len() < 6 || fs.len() != 3 {
            return false;
        }
        if fields[2] != device {
            continue;
        }
        let Some(index) = EXEC_VIEW_MOUNTS
            .iter()
            .position(|(path, _, _)| *path == fields[4])
        else {
            return false;
        };
        let (path, root, noexec) = EXEC_VIEW_MOUNTS[index];
        let opposite = "rw";
        if seen[index]
            || fields.len() != 6
            || fields[3] != root
            || fs[0] != "tmpfs"
            || !matches!(fields[0].parse::<u64>(), Ok(id) if id != 0)
            || !matches!(fields[1].parse::<u64>(), Ok(id) if id != 0)
            || !["ro", "nosuid", "nodev"]
                .iter()
                .all(|flag| option_present(fields[5], flag))
            || option_present(fields[5], opposite)
            || option_present(fields[5], "noexec") != noexec
            || !option_present(fs[2], "ro")
            || option_present(fs[2], "rw")
            || (index == 0 && fields[0].parse::<u64>().ok() != Some(id))
            || path != fields[4]
        {
            return false;
        }
        seen[index] = true;
        count += 1;
    }
    count == EXEC_VIEW_MOUNTS.len() && seen.into_iter().all(|v| v)
}

fn require_dedicated_mount_with_exec_aliases(
    root: &OwnedFd,
    identity: TreeIdentity,
) -> Result<(), StageError> {
    identity.check_root(root)?;
    let stat = observation(root)?;
    let vfs = fstatvfs(root)?;
    let size = vfs
        .f_blocks
        .checked_mul(vfs.f_frsize)
        .ok_or(StageError::DedicatedInstallMountRequired)?;
    if stat.stx_uid != 0
        || stat.stx_gid != 0
        || !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
        || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        || !mount_flags_ok(vfs.f_flag, true)
        || !(MIN_TMPFS_BYTES..=MAX_TMPFS_BYTES).contains(&size)
        || vfs.f_files == 0
        || vfs.f_files > MAX_INODES
    {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let mountinfo = File::open("/proc/self/mountinfo")?;
    if fstatfs(&mountinfo)?.f_type as i64 != PROC_SUPER_MAGIC {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let mut bytes = Vec::new();
    mountinfo.take(MAX_MOUNTINFO + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MOUNTINFO {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let info =
        std::str::from_utf8(&bytes).map_err(|_| StageError::DedicatedInstallMountRequired)?;
    let device = format!("{}:{}", stat.stx_dev_major, stat.stx_dev_minor);
    if !dedicated_mount_with_exec_aliases(info, &device, stat.stx_mnt_id) {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    identity.check_root(root)
}

fn require_dedicated_mount(
    root: &OwnedFd,
    identity: TreeIdentity,
    readonly: bool,
) -> Result<(), StageError> {
    identity.check_root(root)?;
    let stat = observation(root)?;
    let vfs = fstatvfs(root)?;
    let size = vfs
        .f_blocks
        .checked_mul(vfs.f_frsize)
        .ok_or(StageError::DedicatedInstallMountRequired)?;
    if stat.stx_uid != 0
        || stat.stx_gid != 0
        || !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
        || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
        || !mount_flags_ok(vfs.f_flag, readonly)
        || !(MIN_TMPFS_BYTES..=MAX_TMPFS_BYTES).contains(&size)
        || vfs.f_files == 0
        || vfs.f_files > MAX_INODES
    {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let mountinfo = File::open("/proc/self/mountinfo")?;
    if fstatfs(&mountinfo)?.f_type as i64 != PROC_SUPER_MAGIC {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let mut bytes = Vec::new();
    mountinfo.take(MAX_MOUNTINFO + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MOUNTINFO {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    let info =
        std::str::from_utf8(&bytes).map_err(|_| StageError::DedicatedInstallMountRequired)?;
    let device = format!("{}:{}", stat.stx_dev_major, stat.stx_dev_minor);
    if !dedicated_mount(info, &device, stat.stx_mnt_id, readonly) {
        return Err(StageError::DedicatedInstallMountRequired);
    }
    identity.check_root(root)
}

// Only called after the actual root-owned noexec mount gate. Never take
// paths or modes from caller/archive fields; apply the fixed profile via FDs.
fn project_modes(
    root: &OwnedFd,
    identity: TreeIdentity,
    entries: &[Entry],
) -> Result<(), StageError> {
    for entry in entries.iter().filter(|e| !e.directory) {
        let desired = file_mode(entry);
        if desired == FINAL_FILE {
            continue;
        }
        let (parent, name) = parent_dir(root, entry.path)?;
        let file = open_file(&parent, name)?;
        identity.check_member(&file)?;
        mode_matches(&file, false, FINAL_FILE, Some(entry.size))?;
        fchmod(&file, Mode::from_bits_retain(desired))?;
    }
    for entry in entries.iter().rev().filter(|e| e.directory) {
        let desired = directory_mode(entry.path);
        if desired == FINAL_DIR {
            continue;
        }
        let (parent, name) = parent_dir(root, entry.path)?;
        let dir = open_directory(&parent, name)?;
        identity.check_member(&dir)?;
        mode_matches(&dir, true, FINAL_DIR, None)?;
        fchmod(&dir, Mode::from_bits_retain(desired))?;
    }
    identity.check_root(root)?;
    mode_matches(root, true, FINAL_DIR, None)?;
    fchmod(root, Mode::from_bits_retain(directory_mode("")))?;
    Ok(())
}

// Retain the actual verified descriptor instead of returning only a digest
// assertion. All callers still operate within the existing noexec contract.
fn open_verified_executable(
    root: &OwnedFd,
    identity: TreeIdentity,
    path: &'static str,
    prepared: bool,
) -> Result<(File, TreeIdentity, u64), StageError> {
    let entry = manifest::ENTRIES
        .iter()
        .find(|e| e.path == path && !e.directory)
        .ok_or(StageError::InvalidInstallLayout)?;
    let (parent, name) = parent_dir(root, path)?;
    let mut file = open_file(&parent, name)?;
    identity.check_member(&file)?;
    let exact = TreeIdentity::capture(&file)?;
    let mode = if prepared { 0o555 } else { FINAL_FILE };
    mode_matches(&file, false, mode, Some(entry.size))?;
    if super::verify_file(file.try_clone()?, entry.size, false, entry.content_sha256)
        .map_err(|_| StageError::InvalidTree)?
        != entry.size
    {
        return Err(StageError::InvalidTree);
    }
    super::elf_profile::verify(&mut file, entry.size)?;
    exact.check_root(&file)?;
    identity.check_member(&file)?;
    mode_matches(&file, false, mode, Some(entry.size))?;
    Ok((file, exact, entry.size))
}

pub(super) fn verify_executable_profiles(
    root: &OwnedFd,
    identity: TreeIdentity,
    prepared: bool,
) -> Result<(), StageError> {
    identity.check_root(root)?;
    for path in EXECUTABLES {
        open_verified_executable(root, identity, path, prepared)?;
    }
    identity.check_root(root)
}

struct BoundImage {
    file: File,
    identity: TreeIdentity,
    bytes: u64,
}

// Identity comparison is independent of content equality. Keep the original
// read-only descriptor alive and compare the reopened fixed path to it.
fn check_same_image(image: &BoundImage, observed: &File) -> Result<(), StageError> {
    image.identity.check_root(&image.file)?;
    image.identity.check_root(observed)?;
    mode_matches(&image.file, false, 0o555, Some(image.bytes))?;
    mode_matches(observed, false, 0o555, Some(image.bytes))
}

/// Internal retained evidence for exactly the three fixed pinned images.
/// No descriptor, caller path, launch command or authorization is exposed.
pub(in crate::harness) struct BoundEntrypoints {
    images: [BoundImage; 3],
}

impl BoundEntrypoints {
    pub(in crate::harness) fn count(&self) -> usize {
        self.images.len()
    }

    pub(in crate::harness) fn verify_exec_alias(
        &self,
        index: usize,
        alias: impl std::os::fd::AsFd,
    ) -> Result<(), StageError> {
        let image = self
            .images
            .get(index)
            .ok_or(StageError::InvalidInstallLayout)?;
        image.identity.check_root(&image.file)?;
        let observed = TreeIdentity::capture(&alias)?;
        if !image.identity.same_backing_inode(observed) {
            return Err(StageError::InvalidTree);
        }
        mode_matches(&alias, false, 0o555, Some(image.bytes))?;
        Ok(())
    }
}

fn verify_layout(root: &OwnedFd, entries: &[Entry]) -> Result<(), StageError> {
    verify_tree_modes(root, entries, directory_mode, file_mode)
}

pub(super) fn prepare(staged: StagedPackage) -> Result<PreparedPackageLayout, StageError> {
    validate_profile(manifest::ENTRIES)?;
    require_dedicated_mount(&staged.root, staged.identity, false)?;
    staged.verify_integrity()?;
    require_dedicated_mount(&staged.root, staged.identity, false)?;
    project_modes(&staged.root, staged.identity, manifest::ENTRIES)?;
    let prepared = PreparedPackageLayout {
        root: staged.root,
        identity: staged.identity,
    };
    prepared.verify_integrity()?;
    Ok(prepared)
}

/// Consuming staging transition. The underlying mount is still writable
/// by the trusted host and non-executable. Only the three fixed entry
/// files have execute mode bits for the later synthetic protocol profile.
/// No FD, launch path, process operation or execution token is exposed.
pub struct PreparedPackageLayout {
    root: OwnedFd,
    identity: TreeIdentity,
}

impl PreparedPackageLayout {
    pub fn executable_count(&self) -> usize {
        EXECUTABLES.len()
    }

    pub fn verify_integrity(&self) -> Result<(), StageError> {
        require_dedicated_mount(&self.root, self.identity, false)?;
        verify_layout(&self.root, manifest::ENTRIES)?;
        require_dedicated_mount(&self.root, self.identity, false)
    }

    /// The trusted host remounts the entire dedicated tmpfs read-only while
    /// retaining noexec. A bind-only read-only view or replaced mount fails.
    /// This function does not mount/remount or grant authority to execute.
    pub fn into_readonly_layout(
        self,
        mounted_root: OwnedFd,
    ) -> Result<ReadOnlyPreparedLayout, StageError> {
        require_dedicated_mount(&self.root, self.identity, true)?;
        require_dedicated_mount(&mounted_root, self.identity, true)?;
        let view = ReadOnlyPreparedLayout {
            root: mounted_root,
            identity: self.identity,
        };
        view.verify_integrity()?;
        Ok(view)
    }
}

/// Actual prepared modes verified on a fully read-only, still noexec tmpfs.
/// It is not an executable installation or a substitute for process isolation.
pub struct ReadOnlyPreparedLayout {
    root: OwnedFd,
    identity: TreeIdentity,
}

impl ReadOnlyPreparedLayout {
    pub(in crate::harness) fn verify_executable_profiles_with_exec_aliases(
        &self,
    ) -> Result<(), StageError> {
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        verify_executable_profiles(&self.root, self.identity, true)?;
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)
    }

    /// Check the directory alias against the same immutable backing inode.
    /// The caller must separately verify the original tree's full digest and
    /// the seven-mount topology, before and after this identity check.
    pub(in crate::harness) fn verify_alias_root_with_exec_aliases(
        &self,
        observed: &OwnedFd,
    ) -> Result<(), StageError> {
        let identity = TreeIdentity::capture(observed)?;
        if !self.identity.same_backing_inode(identity) {
            return Err(StageError::InvalidTree);
        }
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        let stat = observation(observed)?;
        let flags = fstatvfs(observed)?.f_flag;
        if !stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
            || !stat.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
            || !mount_flags_ok(flags, true)
        {
            return Err(StageError::DedicatedInstallMountRequired);
        }
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        if !self
            .identity
            .same_backing_inode(TreeIdentity::capture(observed)?)
        {
            return Err(StageError::InvalidTree);
        }
        Ok(())
    }

    /// Bind the fixed original root to the retained mount and inode and
    /// rehash the full package. The alias must never substitute for this root.
    pub(in crate::harness) fn verify_bound_root_with_exec_aliases(
        &self,
        observed: &OwnedFd,
    ) -> Result<(), StageError> {
        self.identity.check_root(observed)?;
        self.verify_integrity_with_exec_aliases()?;
        self.identity.check_root(observed)
    }

    /// Capture each digest/ELF-checked image on the same frozen noexec
    /// mount. The returned evidence is internal to the fixed-root verifier.
    pub(in crate::harness) fn bind_entrypoints_with_exec_aliases(
        &self,
    ) -> Result<BoundEntrypoints, StageError> {
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        let mut images = Vec::with_capacity(EXECUTABLES.len());
        for path in EXECUTABLES {
            let (file, identity, bytes) =
                open_verified_executable(&self.root, self.identity, path, true)?;
            if !mount_flags_ok(fstatvfs(&file)?.f_flag, true) {
                return Err(StageError::ReadOnlyMountRequired);
            }
            images.push(BoundImage {
                file,
                identity,
                bytes,
            });
        }
        let binding = BoundEntrypoints {
            images: images
                .try_into()
                .map_err(|_| StageError::InvalidInstallLayout)?,
        };
        self.recheck_entrypoints_with_exec_aliases(&self.root, &binding)?;
        Ok(binding)
    }

    /// Match retained descriptors to the three fixed names opened from a
    /// separately verified installed root. Never return a descriptor.
    pub(in crate::harness) fn recheck_entrypoints_with_exec_aliases(
        &self,
        observed_root: &OwnedFd,
        binding: &BoundEntrypoints,
    ) -> Result<(), StageError> {
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        require_dedicated_mount_with_exec_aliases(observed_root, self.identity)?;
        for (path, image) in EXECUTABLES.into_iter().zip(&binding.images) {
            let (parent, name) = parent_dir(observed_root, path)?;
            let current = open_file(&parent, name)?;
            self.identity.check_member(&image.file)?;
            self.identity.check_member(&current)?;
            if !mount_flags_ok(fstatvfs(&image.file)?.f_flag, true)
                || !mount_flags_ok(fstatvfs(&current)?.f_flag, true)
            {
                return Err(StageError::ReadOnlyMountRequired);
            }
            check_same_image(image, &current)?;
        }
        require_dedicated_mount_with_exec_aliases(observed_root, self.identity)?;
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)
    }

    pub fn executable_count(&self) -> usize {
        EXECUTABLES.len()
    }
    pub fn verify_integrity(&self) -> Result<(), StageError> {
        require_dedicated_mount(&self.root, self.identity, true)?;
        verify_layout(&self.root, manifest::ENTRIES)?;
        require_dedicated_mount(&self.root, self.identity, true)
    }

    pub(in crate::harness) fn verify_integrity_with_exec_aliases(&self) -> Result<(), StageError> {
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)?;
        verify_layout(&self.root, manifest::ENTRIES)?;
        require_dedicated_mount_with_exec_aliases(&self.root, self.identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RO: &str =
        "42 1 0:123 / /private ro,nosuid,nodev,noexec - tmpfs tmpfs ro,size=786432k,nr_inodes=128";
    const RW: &str =
        "42 1 0:123 / /private rw,nosuid,nodev,noexec - tmpfs tmpfs rw,size=786432k,nr_inodes=128";

    #[test]
    fn retained_entrypoint_rejects_same_bytes_different_inode_and_mode_change() {
        use std::fs::{self, File, Permissions};
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("pap-bound-image-{}-{now}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let fixture = Cleanup(path);
        let original = fixture.0.join("entry");
        let copy = fixture.0.join("copy");
        for name in [&original, &copy] {
            fs::write(name, b"abc").unwrap();
            fs::set_permissions(name, Permissions::from_mode(0o555)).unwrap();
        }
        let file = File::open(&original).unwrap();
        let image = BoundImage {
            identity: TreeIdentity::capture(&file).unwrap(),
            file,
            bytes: 3,
        };
        assert_eq!(
            check_same_image(&image, &File::open(&original).unwrap()),
            Ok(())
        );
        assert_eq!(
            check_same_image(&image, &File::open(&copy).unwrap()),
            Err(StageError::InvalidTree)
        );
        fs::rename(&original, fixture.0.join("old")).unwrap();
        fs::rename(&copy, &original).unwrap();
        assert_eq!(
            check_same_image(&image, &File::open(&original).unwrap()),
            Err(StageError::InvalidTree)
        );
        let old = fixture.0.join("old");
        fs::set_permissions(&old, Permissions::from_mode(0o444)).unwrap();
        assert_eq!(
            check_same_image(&image, &File::open(&old).unwrap()),
            Err(StageError::InvalidTree)
        );
    }

    #[test]
    fn binding_rejects_another_backing_inode_before_content_recheck() {
        // Synthetic evidence construction is confined to this unit test.
        // No real frozen layout is manufactured or accepted by production.
        use std::fs::{self, File};
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("pap-frozen-binding-{}-{now}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                for name in ["a", "b"] {
                    fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o700))
                        .unwrap();
                }
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path.join("a"))
            .unwrap();
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path.join("b"))
            .unwrap();
        let fixture = Cleanup(path);
        for name in ["a", "b"] {
            fs::set_permissions(fixture.0.join(name), fs::Permissions::from_mode(0o555)).unwrap();
        }
        let first: OwnedFd = File::open(fixture.0.join("a")).unwrap().into();
        let other: OwnedFd = File::open(fixture.0.join("b")).unwrap().into();
        let identity = TreeIdentity::capture(&first).unwrap();
        let layout = ReadOnlyPreparedLayout {
            root: first,
            identity,
        };
        assert_eq!(
            layout.verify_bound_root_with_exec_aliases(&other),
            Err(StageError::InvalidTree)
        );
        assert_eq!(
            layout.verify_alias_root_with_exec_aliases(&other),
            Err(StageError::InvalidTree)
        );
    }

    #[test]
    fn exec_alias_mount_parser_rejects_malformed_ids_and_extra_views() {
        let mut lines = String::new();
        for (i, (path, root, noexec)) in EXEC_VIEW_MOUNTS.iter().enumerate() {
            let flag = if *noexec { ",noexec" } else { "" };
            use std::fmt::Write;
            writeln!(
                lines,
                "{} 40 0:13 {root} {path} ro,nosuid,nodev{flag} - tmpfs tmpfs ro",
                41 + i
            )
            .unwrap();
        }
        assert!(dedicated_mount_with_exec_aliases(&lines, "0:13", 41));
        for bad in ["invalid", "0", "18446744073709551616"] {
            assert!(!dedicated_mount_with_exec_aliases(
                &lines.replace("42 40", &format!("{bad} 40")),
                "0:13",
                41
            ));
        }
        assert!(!dedicated_mount_with_exec_aliases(
            &lines.replace("42 40", "42 invalid"),
            "0:13",
            41
        ));
        assert!(!dedicated_mount_with_exec_aliases(
            &format!("{lines}99 40 0:13 / /unexpected ro,nosuid,nodev,noexec - tmpfs tmpfs ro\n"),
            "0:13",
            41
        ));
    }

    #[test]
    fn fixed_profile_grants_only_three_required_entry_modes() {
        assert_eq!(validate_profile(manifest::ENTRIES), Ok(()));
        let paths: Vec<_> = manifest::ENTRIES
            .iter()
            .filter(|e| !e.directory && file_mode(e) & 0o111 != 0)
            .map(|e| e.path)
            .collect();
        assert_eq!(paths, EXECUTABLES);
        for entry in manifest::ENTRIES {
            let mode = if entry.directory {
                directory_mode(entry.path)
            } else {
                file_mode(entry)
            };
            assert_eq!(mode & 0o7222, 0);
            if entry.path.starts_with("codex-resources/voice")
                || entry.path == "bin/codex-code-mode-host"
                || entry.path == "codex-path/rg"
            {
                assert_eq!(mode, if entry.directory { 0o500 } else { 0o400 });
            }
        }
        assert_eq!(directory_mode(""), 0o555);
        assert_eq!(
            file_mode(
                manifest::ENTRIES
                    .iter()
                    .find(|e| e.path == READABLE_METADATA)
                    .unwrap()
            ),
            0o444
        );
    }

    #[test]
    fn fixed_mode_projection_and_verification_on_synthetic_files() {
        // Exercise the FD chmod/recheck implementation with data-only synthetic
        // bytes. Production still requires the dedicated noexec tmpfs gate.
        use std::fs::{self, DirBuilder, Permissions};
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "pap-layout-test-{}-{now}-{unique}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                fn unlock(path: &std::path::Path) {
                    let stat = fs::symlink_metadata(path).unwrap();
                    if stat.is_dir() {
                        fs::set_permissions(path, Permissions::from_mode(0o700)).unwrap();
                        for child in fs::read_dir(path).unwrap() {
                            unlock(&child.unwrap().path());
                        }
                    }
                }
                unlock(&self.0);
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let fixture = Cleanup(path);
        const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let paths = [
            ("bin", true),
            ("bin/codex", false),
            ("bin/codex-exec-server", false),
            ("bin/codex-code-mode-host", false),
            ("codex-package.json", false),
            ("codex-path", true),
            ("codex-path/rg", false),
            ("codex-resources", true),
            ("codex-resources/bwrap", false),
            ("codex-resources/voice", true),
            ("codex-resources/voice/runtime.json", false),
        ];
        let entries: Vec<_> = paths
            .into_iter()
            .map(|(path, directory)| {
                let dest = fixture.0.join(path);
                if directory {
                    DirBuilder::new().mode(0o700).create(&dest).unwrap();
                } else {
                    fs::write(&dest, b"abc").unwrap();
                }
                Entry {
                    path,
                    directory,
                    size: if directory { 0 } else { 3 },
                    archive_mode: 0o755,
                    prefix_sha256: ABC,
                    content_sha256: ABC,
                }
            })
            .collect();
        for entry in entries.iter().rev() {
            fs::set_permissions(
                fixture.0.join(entry.path),
                Permissions::from_mode(if entry.directory {
                    FINAL_DIR
                } else {
                    FINAL_FILE
                }),
            )
            .unwrap();
        }
        fs::set_permissions(&fixture.0, Permissions::from_mode(FINAL_DIR)).unwrap();
        let root: OwnedFd = File::open(&fixture.0).unwrap().into();
        let identity = TreeIdentity::capture(&root).unwrap();
        assert_eq!(validate_profile(&entries), Ok(()));
        assert_eq!(super::super::verify_tree(&root, &entries), Ok(()));
        project_modes(&root, identity, &entries).unwrap();
        assert_eq!(verify_layout(&root, &entries), Ok(()));
        // Extra execute or readable mode bits must not pass even when all
        // bytes and manifest names are unchanged.
        let hidden = fixture.0.join("bin/codex-code-mode-host");
        fs::set_permissions(&hidden, Permissions::from_mode(0o555)).unwrap();
        assert_eq!(verify_layout(&root, &entries), Err(StageError::InvalidTree));
        fs::set_permissions(hidden, Permissions::from_mode(FINAL_FILE)).unwrap();
        let metadata = fixture.0.join(READABLE_METADATA);
        fs::set_permissions(&metadata, Permissions::from_mode(0o600)).unwrap();
        fs::write(&metadata, b"abd").unwrap();
        fs::set_permissions(metadata, Permissions::from_mode(0o444)).unwrap();
        assert_eq!(verify_layout(&root, &entries), Err(StageError::InvalidTree));
    }

    #[test]
    fn incomplete_or_non_executable_pinned_manifest_is_refused() {
        let mut entries = manifest::ENTRIES.to_vec();
        entries.retain(|e| e.path != "bin/codex-exec-server");
        assert_eq!(
            validate_profile(&entries),
            Err(StageError::InvalidInstallLayout)
        );
        let mut entries = manifest::ENTRIES.to_vec();
        entries
            .iter_mut()
            .find(|e| e.path == "bin/codex")
            .unwrap()
            .archive_mode = 0o644;
        assert_eq!(
            validate_profile(&entries),
            Err(StageError::InvalidInstallLayout)
        );
    }

    #[test]
    fn noexec_and_readonly_flags_are_mandatory_in_correct_phase() {
        let flags =
            StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV | StatVfsMountFlags::NOEXEC;
        assert!(mount_flags_ok(flags, false));
        assert!(mount_flags_ok(flags | StatVfsMountFlags::RDONLY, true));
        for f in [
            StatVfsMountFlags::NOSUID,
            StatVfsMountFlags::NODEV,
            StatVfsMountFlags::NOEXEC,
        ] {
            assert!(!mount_flags_ok(flags - f, false));
        }
        assert!(!mount_flags_ok(flags, true));
        assert!(!mount_flags_ok(flags | StatVfsMountFlags::RDONLY, false));
    }

    #[test]
    fn mount_and_superblock_identity_flags_and_aliases_are_required() {
        assert!(dedicated_mount(RO, "0:123", 42, true));
        assert!(dedicated_mount(RW, "0:123", 42, false));
        assert!(!dedicated_mount(RO, "0:123", 42, false));
        assert!(!dedicated_mount(
            &RO.replace("tmpfs tmpfs ro,", "tmpfs tmpfs rw,"),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount(
            &RO.replace(",noexec", ""),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount(
            &format!("{RO}\n{}", RO.replace("42 1", "43 1")),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount(
            &RO.replace(" - ", " shared:2 - "),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount(
            &RO.replace(" / /private", " /sub /private"),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount(RO, "0:123", 43, true));
        assert!(!dedicated_mount(
            &RO.replace(" - tmpfs", " - ext4"),
            "0:123",
            42,
            true
        ));
        assert!(!dedicated_mount("garbage", "0:123", 42, true));
    }
}

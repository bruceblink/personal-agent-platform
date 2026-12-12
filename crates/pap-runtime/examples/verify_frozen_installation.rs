//! Main-only acceptance of a fixed frozen package mounted inside a private
//! root. No executable from the package is run; all mounts remain noexec.
//! The trusted disposable CI script alone constructs the bounded tmpfs tree.
#[cfg(target_os = "linux")]
mod linux {
    use pap_runtime::harness::namespace::{NamespaceSnapshot, SupervisorScope};
    use pap_runtime::harness::package::{seal_pinned_archive, stage_pinned_package, StageError};
    use pap_runtime::harness::root_scope::{
        FrozenPackageMount, MountAllowlistError, OuterRoot, RootScope,
    };
    use rustix::fs::{
        fstatfs, fstatvfs, open, openat, statx, AtFlags, Mode, OFlags, StatVfsMountFlags,
        StatxAttributes, StatxFlags,
    };
    use rustix::io::Errno;
    use rustix::mount::{mount, mount_remount, unmount, MountFlags, UnmountFlags};
    use rustix::process::{chdir, pivot_root};
    use std::{
        fs::{self, File},
        os::fd::OwnedFd,
        path::Path,
        process::ExitCode,
    };

    fn directory(path: &Path) -> Result<OwnedFd, Errno> {
        open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
    }

    fn probe(
        archive: &Path,
        target: &Path,
        ns: &str,
        outer: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let baseline = NamespaceSnapshot::from_trusted_handoff(ns)
            .map_err(|e| format!("namespace baseline: {e:?}"))?;
        let outer =
            OuterRoot::from_trusted_handoff(outer).map_err(|e| format!("root baseline: {e:?}"))?;
        // This works BEFORE pivot because the outer CI script mounted the
        // actual private PID namespace's procfs before starting this binary.
        let scope = SupervisorScope::verify_current(baseline)
            .map_err(|e| format!("scope rejected: {e:?}"))?;
        if OuterRoot::capture_current().map_err(|e| format!("outer root: {e:?}"))? != outer {
            return Err("pre-pivot root differs from trusted outer baseline".into());
        }

        let root_fd = directory(target)?;
        let root_stat = statx(
            &root_fd,
            "",
            AtFlags::EMPTY_PATH,
            StatxFlags::MNT_ID
                | StatxFlags::INO
                | StatxFlags::MODE
                | StatxFlags::UID
                | StatxFlags::GID,
        )?;
        if !StatxFlags::from_bits_retain(root_stat.stx_mask).contains(
            StatxFlags::MNT_ID
                | StatxFlags::INO
                | StatxFlags::MODE
                | StatxFlags::UID
                | StatxFlags::GID,
        ) || !root_stat
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
            || !root_stat
                .stx_attributes
                .contains(StatxAttributes::MOUNT_ROOT)
            || root_stat.stx_uid != 0
            || root_stat.stx_gid != 0
            || root_stat.stx_mode & 0o7777 != 0o755
            || fstatfs(&root_fd)?.f_type as i64 != 0x0102_1994
            || !fstatvfs(&root_fd)?.f_flag.contains(
                StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV | StatVfsMountFlags::NOEXEC,
            )
        {
            return Err("expected dedicated private tmpfs root".into());
        }
        // All filesystem creation was done in the private namespace by the
        // fixed script; this example does not accept arbitrary mount policy.
        let package_path = target.join("opt/codex-package");
        let archive_fd = open(
            archive,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let sealed =
            seal_pinned_archive(File::from(archive_fd)).map_err(|e| format!("archive: {e:?}"))?;
        let staged = stage_pinned_package(sealed, directory(&package_path)?)
            .map_err(|e| format!("stage: {e:?}"))?;
        let prepared = staged
            .prepare_minimal_layout()
            .map_err(|e| format!("prepare: {e:?}"))?;
        mount_remount(
            &package_path,
            MountFlags::RDONLY | MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC,
            "",
        )?;
        let frozen = prepared
            .into_readonly_layout(directory(&package_path)?)
            .map_err(|e| format!("freeze: {e:?}"))?;
        if frozen.executable_count() != 3 {
            return Err("unexpected prepared modes".into());
        }

        // No path to the old root is needed after this transition. The
        // package's typed retained fd remains attached to the same mount.
        drop(root_fd);
        chdir(target)?;
        pivot_root(".", "old-root")?;
        chdir("/")?;
        unmount("/old-root", UnmountFlags::DETACH)?;
        fs::remove_dir("/old-root")?;
        chdir("/work")?;
        let root =
            RootScope::verify_current(&scope, outer).map_err(|e| format!("private root: {e:?}"))?;
        let installed = FrozenPackageMount::verify_current(&scope, &root, &frozen)
            .map_err(|e| format!("fixed installation: {e:?}"))?;
        let binding = installed
            .bind_entrypoints(&scope, &root)
            .map_err(|e| format!("frozen entrypoint binding: {e:?}"))?;
        if binding.count() != 3 {
            return Err("unexpected fixed entrypoint binding count".into());
        }
        println!("PAP_FROZEN_EXECUTABLE_PROFILE=PASS entries=3 noexec=true");
        let package = directory(Path::new("/opt/codex-package"))?;
        // Actual write denial, even for the trusted root supervisor.
        if !matches!(
            openat(
                &package,
                "pap-must-not-exist",
                OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR
            ),
            Err(Errno::ROFS)
        ) {
            return Err("frozen package did not reject creation with EROFS".into());
        }
        drop(package);

        fs::create_dir("/unexpected-entry")?;
        let extra_entry_rejected = matches!(
            binding.recheck(&scope, &root),
            Err(MountAllowlistError::UnexpectedRootEntry)
        );
        fs::remove_dir("/unexpected-entry")?;
        if !extra_entry_rejected {
            return Err("unexpected ordinary root entry was not explicitly rejected".into());
        }
        binding
            .recheck(&scope, &root)
            .map_err(|e| format!("root shape recovery: {e:?}"))?;

        // A fake stack on the fixed path is never accepted, even with the
        // same read-only flags. The original package is untouched.
        mount(
            "tmpfs",
            "/opt/codex-package",
            "tmpfs",
            MountFlags::RDONLY | MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC,
            Some(c"size=1m,nr_inodes=8,mode=0555"),
        )?;
        let replaced = matches!(
            FrozenPackageMount::verify_current(&scope, &root, &frozen),
            Err(MountAllowlistError::DuplicateMount
                | MountAllowlistError::Package(StageError::InvalidTree))
        );
        let bound_replacement_rejected = matches!(
            binding.recheck(&scope, &root),
            Err(MountAllowlistError::ScopeChanged
                | MountAllowlistError::DuplicateMount
                | MountAllowlistError::Package(StageError::InvalidTree))
        );
        unmount("/opt/codex-package", UnmountFlags::empty())?;
        if !replaced || !bound_replacement_rejected {
            return Err("stacked replacement mount not explicitly rejected".into());
        }
        binding
            .recheck(&scope, &root)
            .map_err(|e| format!("frozen installation recovery: {e:?}"))?;
        println!("PAP_FROZEN_ENTRYPOINT_BINDING=PASS entries=3 digest_elf_checked=true retained_fd_identity_bound=true fixed_path_recheck=true replacement_rejected=true extra_root_entry_rejected=true recovery_verified=true noexec=true");
        if !matches!(fs::symlink_metadata("/usr"), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            return Err("unexpected host interpreter path".into());
        }
        println!("PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=3 package_identity_bound=true noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true");
        Ok(())
    }

    pub fn main() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if args.len() != 4 {
            eprintln!("usage: verify_frozen_installation <trusted-archive> <private-root> <namespace-record> <outer-root-record>");
            return ExitCode::from(2);
        }
        let (Some(ns), Some(outer)) = (args[2].to_str(), args[3].to_str()) else {
            return ExitCode::from(2);
        };
        match probe(Path::new(&args[0]), Path::new(&args[1]), ns, outer) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        }
    }
}
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}

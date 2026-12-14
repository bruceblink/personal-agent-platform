//! Main-only acceptance of a fixed frozen package mounted inside a private
//! root. No package executable is run; only three fixed file aliases are exec.
//! The trusted disposable CI script alone constructs the bounded tmpfs tree.
#[cfg(target_os = "linux")]
mod linux {
    use pap_runtime::harness::app_server_launch::{
        LaunchPreparationError, PreparedAppServerCommand,
    };
    use pap_runtime::harness::fd_boundary::{verify_supervisor_inheritance, PreparedStdio};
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

    fn run_mount(args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
        let output = std::process::Command::new("/usr/bin/mount")
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "trusted fixed mount operation failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(())
    }

    // This reviewed-main probe uses the trusted host mount utility before
    // pivot_root. The original package remains readonly/noexec. Only the
    // three fixed file-level aliases explicitly clear noexec.
    fn create_exec_view(package: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let parent = package.parent().ok_or("missing fixed package parent")?;
        let alias = parent.join("pap-exec");
        fs::create_dir(&alias)?;
        let package = package.to_str().ok_or("invalid package path")?;
        let alias = alias.to_str().ok_or("invalid execution alias path")?;
        run_mount(&["--bind", package, alias])?;
        run_mount(&["-o", "remount,bind,ro,nosuid,nodev,noexec", alias])?;
        for path in [
            "bin/codex",
            "bin/codex-exec-server",
            "codex-resources/bwrap",
        ] {
            let source = format!("{package}/{path}");
            let target = format!("{alias}/{path}");
            run_mount(&["--bind", &source, &target])?;
            run_mount(&["-o", "remount,bind,ro,nosuid,nodev,exec", &target])?;
        }
        Ok(())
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
        create_exec_view(&package_path)?;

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
        let exec_view = binding
            .verify_exec_view(&scope, &root)
            .map_err(|e| format!("fixed execution view: {e:?}"))?;
        if exec_view.count() != 3 {
            return Err("unexpected fixed execution view count".into());
        }
        exec_view
            .recheck(&scope, &root)
            .map_err(|e| format!("fixed execution view recheck: {e:?}"))?;
        println!("PAP_FROZEN_EXEC_VIEW=PASS original_package_noexec=true alias_root_noexec=true fixed_files_exec=3 all_files_readonly=true");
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
            exec_view.recheck(&scope, &root),
            Err(MountAllowlistError::UnexpectedRootEntry)
        );
        fs::remove_dir("/unexpected-entry")?;
        if !extra_entry_rejected {
            return Err("unexpected ordinary root entry was not explicitly rejected".into());
        }
        exec_view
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
                | MountAllowlistError::IdentityMismatch
                | MountAllowlistError::Package(StageError::InvalidTree))
        );
        let bound_replacement_rejected = matches!(
            exec_view.recheck(&scope, &root),
            Err(MountAllowlistError::ScopeChanged
                | MountAllowlistError::DuplicateMount
                | MountAllowlistError::IdentityMismatch
                | MountAllowlistError::Package(StageError::InvalidTree))
        );
        unmount("/opt/codex-package", UnmountFlags::empty())?;
        if !replaced || !bound_replacement_rejected {
            return Err("stacked replacement mount not explicitly rejected".into());
        }
        exec_view
            .recheck(&scope, &root)
            .map_err(|e| format!("frozen installation recovery: {e:?}"))?;

        fs::create_dir("/work/pap-unexpected-mount")?;
        mount(
            "tmpfs",
            "/work/pap-unexpected-mount",
            "tmpfs",
            MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC,
            Some(c"size=64k,nr_inodes=8,mode=0700"),
        )?;
        let unexpected_mount_rejected = matches!(
            exec_view.recheck(&scope, &root),
            Err(MountAllowlistError::UnexpectedMount)
        );
        unmount("/work/pap-unexpected-mount", UnmountFlags::empty())?;
        fs::remove_dir("/work/pap-unexpected-mount")?;
        if !unexpected_mount_rejected {
            return Err("unexpected execution-view mount was not rejected".into());
        }
        exec_view
            .recheck(&scope, &root)
            .map_err(|e| format!("execution-view mount recovery: {e:?}"))?;
        // Tighten exactly one fixed file alias to noexec, then prove the
        // saved executable-view evidence rejects it. Never execute it.
        let entry = "/opt/pap-exec/bin/codex";
        let alias_flags =
            MountFlags::BIND | MountFlags::RDONLY | MountFlags::NOSUID | MountFlags::NODEV;
        mount_remount(entry, alias_flags | MountFlags::NOEXEC, "")?;
        let noexec_rejected = matches!(
            exec_view.recheck(&scope, &root),
            Err(MountAllowlistError::MountFlagsMismatch)
        );
        mount_remount(entry, alias_flags, "")?;
        if !noexec_rejected {
            return Err("changed fixed file mount flags were not rejected".into());
        }
        exec_view
            .recheck(&scope, &root)
            .map_err(|e| format!("execution-view flag recovery: {e:?}"))?;
        println!("PAP_FROZEN_EXEC_VIEW_NEGATIVE=PASS unexpected_mount_rejected=true changed_file_flags_rejected=true recovery_verified=true");
        println!("PAP_FROZEN_ENTRYPOINT_BINDING=PASS entries=3 digest_elf_checked=true retained_fd_identity_bound=true fixed_path_recheck=true replacement_rejected=true extra_root_entry_rejected=true recovery_verified=true noexec=true");
        if !matches!(fs::symlink_metadata("/usr"), Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            return Err("unexpected host interpreter path".into());
        }
        verify_supervisor_inheritance(&scope)
            .map_err(|e| format!("supervisor descriptor inheritance: {e:?}"))?;
        println!("PAP_SUPERVISOR_FD_PREFLIGHT=PASS inheritable_non_stdio=0");
        let prepared =
            PreparedStdio::prepare(&scope).map_err(|e| format!("prepared stdio: {e:?}"))?;
        prepared
            .recheck(&scope)
            .map_err(|e| format!("prepared stdio recheck: {e:?}"))?;
        drop(prepared);
        verify_supervisor_inheritance(&scope)
            .map_err(|e| format!("supervisor inheritance after prepared stdio drop: {e:?}"))?;
        println!("PAP_PREPARED_STDIO=PASS pipes=3 endpoints=6 cloexec=true identities_bound=true dropped=true");
        let (parent, child_streams) = PreparedStdio::prepare(&scope)
            .and_then(|prepared| prepared.into_handoff(&scope))
            .map_err(|e| format!("prepared stdio handoff: {e:?}"))?;
        drop(child_streams);
        drop(parent);
        verify_supervisor_inheritance(&scope)
            .map_err(|e| format!("supervisor inheritance after handoff drop: {e:?}"))?;
        println!(
            "PAP_PREPARED_STDIO_HANDOFF=PASS parent_and_child_halves_consumed=true dropped=true"
        );
        let prepared = PreparedAppServerCommand::prepare(&scope, &root, &exec_view)
            .map_err(|e| format!("fixed App Server command preparation: {e:?}"))?;
        prepared
            .recheck()
            .map_err(|e| format!("fixed App Server command recheck: {e:?}"))?;
        // Change only the existing fixed alias while the prepared command
        // retains its original borrowed evidence. Restore before checking
        // the observed result. No package executable is ever launched.
        mount_remount(entry, alias_flags | MountFlags::NOEXEC, "")?;
        let rejected = matches!(
            prepared.recheck(),
            Err(LaunchPreparationError::FrozenView(
                MountAllowlistError::MountFlagsMismatch
            ))
        );
        mount_remount(entry, alias_flags, "")?;
        if !rejected {
            return Err("prepared command accepted changed execution view".into());
        }
        prepared
            .recheck()
            .map_err(|e| format!("prepared command scope recovery: {e:?}"))?;
        println!("PAP_PREPARED_COMMAND_SCOPE=PASS original_evidence_bound=true noexec_change_rejected=true recovery_verified=true no_spawn=true");
        drop(prepared);
        verify_supervisor_inheritance(&scope)
            .map_err(|e| format!("supervisor FD recheck after command drop: {e:?}"))?;
        println!("PAP_FIXED_APP_SERVER_COMMAND=PASS fixed_path=true exact_argv=true explicit_env=true fixed_cwd=true prepared_stdio=true no_spawn=true");
        println!("PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=7 package_identity_bound=true original_noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true");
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

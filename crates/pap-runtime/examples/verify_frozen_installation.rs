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
    #[cfg(feature = "trusted-app-server-probe")]
    use pap_runtime::harness::{
        app_server_launch::{
            APP_SERVER_ARGS, APP_SERVER_CODEX_HOME, APP_SERVER_CWD, APP_SERVER_ENV,
            APP_SERVER_GATE_REJECTED_MARKER, APP_SERVER_PATH, APP_SERVER_REJECTED_GATE_EXIT,
            APP_SERVER_START_GATE, FIXED_APP_SERVER_CHILD_ARGUMENT,
            GATE_REJECTION_PROBE_CHILD_ARGUMENT, MAX_TRUSTED_APP_SERVER_STARTUP_BUDGET,
        },
        child_profile::{apply_fixed_app_server_probe_child_profile, SyntheticProfileError},
        loopback::LoopbackScope,
        owned_child::{DirectChildExit, DirectChildState, OwnedDirectChild},
        transport::{StdioTransport, TransportLimits, MAX_STDERR_BYTES, MAX_STDOUT_BYTES},
        CodexHandshake, FrameKind, HandshakeStage, IncomingFrame,
    };
    #[cfg(all(test, feature = "trusted-app-server-probe"))]
    use pap_runtime::harness::{DecodeLimits, JsonlDecoder};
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
    #[cfg(feature = "trusted-app-server-probe")]
    use std::{
        io::Read,
        os::unix::process::CommandExt,
        process::Command,
        time::{Duration, Instant},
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

    #[cfg(feature = "trusted-app-server-probe")]
    fn fixed_app_server_child(args: &[std::ffi::OsString]) -> ExitCode {
        let reject_gate_probe = args
            .first()
            .is_some_and(|arg| arg == GATE_REJECTION_PROBE_CHILD_ARGUMENT);
        if args.len() != 3 || (args[0] != FIXED_APP_SERVER_CHILD_ARGUMENT && !reject_gate_probe) {
            eprintln!("fixed App Server helper rejected its fixed entry arguments");
            return ExitCode::from(2);
        }
        let (Some(namespace), Some(outer_root)) = (args[1].to_str(), args[2].to_str()) else {
            eprintln!("fixed App Server helper rejected its scope record");
            return ExitCode::from(2);
        };
        let baseline = match NamespaceSnapshot::from_trusted_handoff(namespace) {
            Ok(baseline) => baseline,
            Err(error) => {
                eprintln!("fixed App Server namespace: {error:?}");
                return ExitCode::from(3);
            }
        };
        let outer = match OuterRoot::from_trusted_handoff(outer_root) {
            Ok(outer) => outer,
            Err(error) => {
                eprintln!("fixed App Server root: {error:?}");
                return ExitCode::from(4);
            }
        };
        if let Err(error) = apply_fixed_app_server_probe_child_profile(baseline, outer) {
            eprintln!("fixed App Server child profile: {error:?}");
            let exit_code = match error {
                SyntheticProfileError::Root(_) => 20,
                SyntheticProfileError::Profile(_) => 30,
                SyntheticProfileError::Fd(_) => 40,
                SyntheticProfileError::NotSingleThreaded => 50,
                SyntheticProfileError::NotRoot => 51,
                SyntheticProfileError::LimitWouldIncrease => 52,
                SyntheticProfileError::Kernel(_) => 53,
            };
            return ExitCode::from(exit_code);
        }
        let mut gate = vec![0; APP_SERVER_START_GATE.len()];
        if let Err(error) = std::io::stdin().read_exact(&mut gate) {
            eprintln!("fixed App Server start gate read: {:?}", error.kind());
            return ExitCode::from(6);
        }
        if gate != APP_SERVER_START_GATE {
            eprintln!("fixed App Server start gate mismatch");
            if reject_gate_probe {
                eprintln!("{APP_SERVER_GATE_REJECTED_MARKER}");
            }
            return ExitCode::from(APP_SERVER_REJECTED_GATE_EXIT);
        }
        if reject_gate_probe {
            // The rejection-only mode never reaches CODEX_HOME creation or exec.
            eprintln!("fixed App Server gate rejection probe received the valid gate");
            return ExitCode::from(8);
        }
        if let Err(error) = std::fs::create_dir(APP_SERVER_CODEX_HOME) {
            eprintln!(
                "fixed App Server CODEX_HOME preparation: {:?}",
                error.kind()
            );
            return ExitCode::from(9);
        }
        let mut app_server = Command::new(APP_SERVER_PATH);
        app_server
            .args(APP_SERVER_ARGS)
            .env_clear()
            .envs(APP_SERVER_ENV)
            .current_dir(APP_SERVER_CWD);
        let error = app_server.exec();
        eprintln!("fixed App Server exec failed: {:?}", error.kind());
        ExitCode::from(8)
    }

    #[cfg(feature = "trusted-app-server-probe")]
    #[derive(Default)]
    struct StartupNoticeCounts {
        total: usize,
        config_warning: usize,
        remote_control_disabled: usize,
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn initialize_app_server(
        transport: &mut StdioTransport,
        startup_notice_counts: &mut StartupNoticeCounts,
        startup_deadline: Instant,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut handshake = CodexHandshake::new(1)
            .map_err(|error| format!("App Server handshake limits: {error:?}"))?;
        let initialize = handshake
            .initialize()
            .map_err(|error| format!("App Server initialize encode: {error:?}"))?;
        if Instant::now() >= startup_deadline {
            return Err("App Server initialize deadline exceeded".into());
        }
        transport
            .enqueue(initialize)
            .map_err(|error| format!("App Server initialize send: {error:?}"))?;
        loop {
            if Instant::now() >= startup_deadline {
                return Err("App Server initialize deadline exceeded".into());
            }
            let batch = match transport.pump() {
                Ok(batch) => batch,
                Err(error) => {
                    report_invalid_app_server_stdout(transport);
                    return Err(format!("App Server initialize receive: {error:?}").into());
                }
            };
            if Instant::now() >= startup_deadline {
                return Err("App Server initialize deadline exceeded".into());
            }
            if batch.stdout_eof || batch.stderr_eof {
                return Err("App Server closed a stream during initialize".into());
            }
            for frame in batch.frames {
                if accept_startup_notice(&frame, startup_notice_counts)? {
                    continue;
                }
                handshake
                    .accept_reply(&frame)
                    .map_err(|error| format!("App Server initialize reply: {error:?}"))?;
            }
            if Instant::now() >= startup_deadline {
                return Err("App Server initialize deadline exceeded".into());
            }
            if handshake.stage() == HandshakeStage::SendInitialized {
                let initialized = handshake
                    .initialized()
                    .map_err(|error| format!("App Server initialized encode: {error:?}"))?;
                transport
                    .enqueue(initialized)
                    .map_err(|error| format!("App Server initialized send: {error:?}"))?;
                break;
            }
        }
        while transport.pending_bytes() != 0 {
            if Instant::now() >= startup_deadline {
                return Err("App Server initialized write deadline exceeded".into());
            }
            let batch = match transport.pump() {
                Ok(batch) => batch,
                Err(error) => {
                    report_invalid_app_server_stdout(transport);
                    return Err(format!("App Server initialized write: {error:?}").into());
                }
            };
            if Instant::now() >= startup_deadline {
                return Err("App Server initialized write deadline exceeded".into());
            }
            if batch.stdout_eof || batch.stderr_eof {
                return Err("App Server closed a stream during initialized".into());
            }
            for frame in batch.frames {
                if !accept_startup_notice(&frame, startup_notice_counts)? {
                    return Err("unexpected App Server output during initialized".into());
                }
            }
        }
        if Instant::now() >= startup_deadline {
            return Err("App Server initialized write deadline exceeded".into());
        }
        Ok(())
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn accept_startup_notice(
        frame: &IncomingFrame,
        counts: &mut StartupNoticeCounts,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if frame.kind() != FrameKind::Notification {
            return Ok(false);
        }
        let config_warning = match frame.method() {
            Some("configWarning") => {
                if !valid_config_warning(frame) {
                    report_unexpected_app_server_startup_frame(frame, "schema");
                    return Err("unexpected or invalid App Server startup notification".into());
                }
                true
            }
            Some("remoteControl/status/changed") => {
                if !valid_disabled_remote_control_status(frame) {
                    report_unexpected_app_server_startup_frame(frame, "remote_control_state");
                    return Err("unexpected or invalid App Server startup notification".into());
                }
                false
            }
            _ => {
                report_unexpected_app_server_startup_frame(frame, "method");
                return Err("unexpected or invalid App Server startup notification".into());
            }
        };
        if counts.total >= 4 {
            return Err("App Server startup notification budget exceeded".into());
        }
        counts.total += 1;
        if config_warning {
            counts.config_warning += 1;
        } else {
            counts.remote_control_disabled += 1;
        }
        Ok(true)
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn report_unexpected_app_server_startup_frame(frame: &IncomingFrame, reason: &str) {
        let method = frame
            .method()
            .map(|method| method.chars().take(64).collect::<String>());
        let param_keys = frame
            .notification_params()
            .and_then(|value| value.as_object())
            .map(|params| {
                params
                    .keys()
                    .take(8)
                    .map(|key| key.chars().take(32).collect::<String>())
                    .collect::<Vec<_>>()
            });
        eprintln!(
            "PAP_TRUSTED_APP_SERVER_STARTUP_FRAME=REJECT kind={:?} method={method:?} reason={reason} param_keys={param_keys:?}",
            frame.kind()
        );
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn valid_config_warning(frame: &IncomingFrame) -> bool {
        let Some(params) = frame
            .notification_params()
            .and_then(|value| value.as_object())
        else {
            return false;
        };
        if !params
            .keys()
            .all(|key| matches!(key.as_str(), "summary" | "details" | "path" | "range"))
            || !params
                .get("summary")
                .and_then(|value| value.as_str())
                .is_some_and(|summary| summary.len() <= 4096)
        {
            return false;
        }
        for key in ["details", "path"] {
            if params.get(key).is_some_and(|value| {
                !value.is_null() && value.as_str().is_none_or(|text| text.len() > 4096)
            }) {
                return false;
            }
        }
        params.get("range").is_none_or(|range| {
            range.is_null()
                || range.as_object().is_some_and(|range| {
                    range.len() == 2
                        && valid_text_position(range.get("start"))
                        && valid_text_position(range.get("end"))
                })
        })
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn valid_disabled_remote_control_status(frame: &IncomingFrame) -> bool {
        let Some(params) = frame
            .notification_params()
            .and_then(|value| value.as_object())
        else {
            return false;
        };
        params.len() == 4
            && params.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "environmentId" | "installationId" | "serverName" | "status"
                )
            })
            && params
                .get("environmentId")
                .is_some_and(serde_json::Value::is_null)
            && params
                .get("installationId")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|value| value.len() <= 4096)
            && params
                .get("serverName")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|value| value.len() <= 4096)
            && params.get("status").and_then(serde_json::Value::as_str) == Some("disabled")
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn valid_text_position(value: Option<&serde_json::Value>) -> bool {
        value
            .and_then(serde_json::Value::as_object)
            .is_some_and(|position| {
                position.len() == 2
                    && position
                        .get("line")
                        .and_then(serde_json::Value::as_u64)
                        .is_some()
                    && position
                        .get("column")
                        .and_then(serde_json::Value::as_u64)
                        .is_some()
            })
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn report_invalid_app_server_stdout(transport: &StdioTransport) {
        if let Some(preview) = transport.trusted_probe_invalid_stdout_frame_preview() {
            let hex = preview
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join("");
            eprintln!("PAP_TRUSTED_APP_SERVER_INVALID_STDOUT_HEX={hex}");
        }
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn finish_app_server(
        owner: &mut OwnedDirectChild,
        transport: &mut StdioTransport,
        startup_notice_counts: &mut StartupNoticeCounts,
    ) -> Result<DirectChildExit, Box<dyn std::error::Error>> {
        transport
            .close_input()
            .map_err(|error| format!("App Server input EOF: {error:?}"))?;
        let drain_deadline = Instant::now() + Duration::from_secs(15);
        while !transport.is_drained() {
            if Instant::now() >= drain_deadline {
                return Err("App Server output drain deadline exceeded".into());
            }
            let batch = transport
                .pump()
                .map_err(|error| format!("App Server output drain: {error:?}"))?;
            for frame in batch.frames {
                match accept_startup_notice(&frame, startup_notice_counts) {
                    Ok(true) => {}
                    Ok(false) => {
                        report_unexpected_app_server_drain_frame(&frame);
                        return Err("unexpected App Server protocol output after EOF".into());
                    }
                    Err(error) => {
                        report_unexpected_app_server_drain_frame(&frame);
                        return Err(error);
                    }
                }
            }
        }
        let wait_deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match owner
                .poll_exit(Duration::from_millis(50))
                .map_err(|error| format!("App Server direct-child wait: {error:?}"))?
            {
                DirectChildState::Reaped(exit) => return Ok(exit),
                DirectChildState::Running | DirectChildState::StopRequested
                    if Instant::now() < wait_deadline => {}
                other => return Err(format!("App Server exit was not confirmed: {other:?}").into()),
            }
        }
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn report_unexpected_app_server_drain_frame(frame: &IncomingFrame) {
        let method = frame
            .method()
            .map(|method| method.chars().take(64).collect::<String>());
        eprintln!(
            "PAP_TRUSTED_APP_SERVER_DRAIN_FRAME=REJECT kind={:?} method={method:?}",
            frame.kind()
        );
    }

    #[cfg(all(test, feature = "trusted-app-server-probe"))]
    mod startup_notice_tests {
        use super::*;

        fn frame(line: &str) -> IncomingFrame {
            let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
            let frames = decoder.feed(format!("{line}\n").as_bytes()).unwrap();
            decoder.finish().unwrap();
            assert_eq!(frames.len(), 1);
            frames.into_iter().next().unwrap()
        }

        #[test]
        fn accepts_only_disabled_remote_control_without_environment() {
            let accepted = frame(
                r#"{"method":"remoteControl/status/changed","params":{"environmentId":null,"installationId":"private-id","serverName":"local","status":"disabled"}}"#,
            );
            let mut counts = StartupNoticeCounts::default();
            assert!(accept_startup_notice(&accepted, &mut counts).unwrap());
            assert_eq!(counts.total, 1);
            assert_eq!(counts.remote_control_disabled, 1);

            for params in [
                r#"{"environmentId":null,"installationId":"id","serverName":"local","status":"connecting"}"#,
                r#"{"environmentId":"environment","installationId":"id","serverName":"local","status":"disabled"}"#,
                r#"{"installationId":"id","serverName":"local","status":"disabled"}"#,
                r#"{"environmentId":null,"installationId":"id","serverName":"local","status":"disabled","extra":true}"#,
            ] {
                let rejected = frame(&format!(
                    r#"{{"method":"remoteControl/status/changed","params":{params}}}"#
                ));
                assert!(accept_startup_notice(&rejected, &mut counts).is_err());
            }
            assert_eq!(counts.total, 1);
        }

        #[test]
        fn keeps_one_shared_budget_for_startup_notices() {
            let warning = frame(r#"{"method":"configWarning","params":{"summary":"notice"}}"#);
            let mut counts = StartupNoticeCounts::default();
            for _ in 0..4 {
                assert!(accept_startup_notice(&warning, &mut counts).unwrap());
            }
            assert_eq!(counts.config_warning, 4);
            assert!(accept_startup_notice(&warning, &mut counts).is_err());
            assert_eq!(counts.total, 4);
        }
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
        #[cfg(feature = "trusted-app-server-probe")]
        let network = LoopbackScope::verify_current(&scope)
            .map_err(|error| format!("loopback scope: {error:?}"))?;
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

        #[cfg(feature = "trusted-app-server-probe")]
        {
            exec_view
                .recheck(&scope, &root)
                .map_err(|error| format!("App Server prelaunch view: {error:?}"))?;
            let prepared = PreparedAppServerCommand::prepare(&scope, &root, &exec_view)
                .map_err(|error| format!("App Server launch preparation: {error:?}"))?;
            let mut limits = TransportLimits {
                // This budget starts at stdio handoff and includes the trusted
                // helper gate plus post-exec identity checks before initialize.
                wall_time: Duration::from_secs(120),
                pending_frames: 8,
                stdout_bytes: MAX_STDOUT_BYTES,
                stderr_bytes: MAX_STDERR_BYTES,
                ..TransportLimits::default()
            };
            // Keep all other transports at their existing 4 MiB decoder
            // default. This fixed acceptance probe deliberately selects the
            // matching 8 MiB decoder budget so its explicit stdout cap is
            // reachable without relaxing the per-frame 1 MiB limit.
            limits.decode.stream_bytes = MAX_STDOUT_BYTES;
            let (mut owner, mut transport, startup_deadline) = prepared
                .launch_trusted_probe(
                    baseline,
                    outer,
                    &network,
                    limits,
                    MAX_TRUSTED_APP_SERVER_STARTUP_BUDGET,
                )
                .map_err(|error| format!("fixed App Server launch: {error:?}"))?;
            owner
                .verify_fixed_app_server_launch(&scope, &root, &network, &exec_view)
                .map_err(|error| format!("fixed App Server running image: {error:?}"))?;
            owner
                .verify_bound_stdio_pipes(&scope, &transport)
                .map_err(|error| format!("App Server startup stdio: {error:?}"))?;
            let mut startup_notice_counts = StartupNoticeCounts::default();
            initialize_app_server(&mut transport, &mut startup_notice_counts, startup_deadline)?;
            owner
                .verify_fixed_app_server_launch(&scope, &root, &network, &exec_view)
                .map_err(|error| format!("fixed App Server post-initialize image: {error:?}"))?;
            owner
                .verify_bound_stdio_pipes(&scope, &transport)
                .map_err(|error| format!("App Server post-initialize stdio: {error:?}"))?;
            // Both the helper's pre-exec profile and the live App Server
            // after initialize were observed with the same closed trial profile.
            println!("PAP_TRUSTED_APP_SERVER_TRIAL_NOFILE=PASS soft=128 hard=128 pre_exec_observed=true post_init_observed=true");
            let exit = finish_app_server(&mut owner, &mut transport, &mut startup_notice_counts)?;
            if exit != DirectChildExit::Exited(0) {
                return Err(format!("App Server did not exit successfully: {exit:?}").into());
            }
            // Verify that the private namespace still matches its original
            // loopback-only topology after the actual App Server has exited.
            // This is a point-in-time observation, not continuous enforcement.
            network
                .recheck(&scope)
                .map_err(|error| format!("App Server post-exit loopback topology: {error:?}"))?;
            scope
                .trusted_probe_census_only_pid1()
                .map_err(|error| format!("App Server post-exit PID census: {error:?}"))?;
            println!("PAP_TRUSTED_APP_SERVER_POST_EXIT_PID_CENSUS=PASS only_pid1=true census_at_exit=true");
            if startup_notice_counts.total > 0 {
                eprintln!(
                    "PAP_TRUSTED_APP_SERVER_STARTUP_NOTICE=PASS config_warning_count={} remote_control_disabled_count={} total={}",
                    startup_notice_counts.config_warning,
                    startup_notice_counts.remote_control_disabled,
                    startup_notice_counts.total
                );
            }
            exec_view
                .recheck(&scope, &root)
                .map_err(|error| format!("App Server final execution view: {error:?}"))?;
            verify_supervisor_inheritance(&scope)
                .map_err(|error| format!("App Server final supervisor FD boundary: {error:?}"))?;
            println!("PAP_TRUSTED_APP_SERVER_START=PASS fixed_image=true exact_argv=true explicit_env=true fixed_cwd=true profile_verified=true stdio_verified=true initialize_initialized=true account_free=true model_request=false tools=false eof=true streams_drained=true direct_child_reaped=true network_topology_after_exit=true exit=0");
        }
        println!("PAP_FROZEN_PACKAGE_MOUNT=PASS entries=52 mounts=7 package_identity_bound=true original_noexec=true superblock_ro=true kernel_create_denied=EROFS replacement_rejected=true extra_root_entry_rejected=true root_budget_verified=true recovery_verified=true host_usr_absent=true");
        Ok(())
    }

    pub fn main() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        #[cfg(feature = "trusted-app-server-probe")]
        if args.first().is_some_and(|arg| {
            arg == FIXED_APP_SERVER_CHILD_ARGUMENT || arg == GATE_REJECTION_PROBE_CHILD_ARGUMENT
        }) {
            return fixed_app_server_child(&args);
        }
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

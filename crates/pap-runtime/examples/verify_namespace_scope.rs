//! Trusted, main-only namespace identity acceptance. No real Harness,
//! credentials, external network, or arbitrary command input. This is an
//! observation probe, not a complete launcher or process-tree proof.
#[cfg(target_os = "linux")]
mod linux {
    use pap_runtime::harness::child_profile::ProfileError;
    use pap_runtime::harness::fd_boundary::FdBoundaryError;
    use pap_runtime::harness::loopback::LoopbackScope;
    use pap_runtime::harness::namespace::{NamespaceError, NamespaceSnapshot, SupervisorScope};
    use pap_runtime::harness::owned_child::{
        ChildError, DirectChildExit, DirectChildState, OwnedDirectChild,
    };
    use pap_runtime::harness::root_scope::{
        MountAllowlistError, OuterRoot, RootScope, RootScopeError, SyntheticMountAllowlist,
    };
    use pap_runtime::harness::transport::{StdioTransport, TransportLimits};
    use std::process::{Command, ExitCode, Stdio};
    use std::time::{Duration, Instant};

    fn fixture(foreign: bool) -> Result<OwnedDirectChild, Box<dyn std::error::Error>> {
        // Only fixed data-only fixtures in the disposable trusted CI
        // namespace. No caller-selected executable or argument.
        let mut command = if foreign {
            let mut command = Command::new("/usr/bin/unshare");
            command.args(["--mount", "--propagation", "private", "--", "/bin/cat"]);
            command
        } else {
            Command::new("/bin/cat")
        };
        let child = command
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        OwnedDirectChild::adopt(child).map_err(|failure| {
            // The surrounding PID namespace owns failure cleanup, even if
            // adoption fails. No new numeric-PID kill or host fallback.
            format!("fixture adoption failed: {:?}", failure.reason).into()
        })
    }

    // Only the reviewed acceptance binary invokes these fixed commands,
    // inside the actual private supervisor namespace. No arbitrary arguments.
    fn limited_fixture(
        drop_credentials: bool,
        wrong_limit: bool,
    ) -> Result<OwnedDirectChild, Box<dyn std::error::Error>> {
        let mut command = Command::new("/usr/bin/prlimit");
        command.args([
            "--cpu=120:120",
            "--fsize=67108864:67108864",
            "--core=0:0",
            if wrong_limit {
                "--nofile=257:257"
            } else {
                "--nofile=256:256"
            },
            "--as=2147483648:2147483648",
            "--",
        ]);
        if drop_credentials {
            command.args([
                "/usr/bin/setpriv",
                "--reuid=65534",
                "--regid=65534",
                "--clear-groups",
                "--bounding-set=-all",
                "--inh-caps=-all",
                "--ambient-caps=-all",
                "--no-new-privs",
                "/bin/cat",
            ]);
        } else {
            command.arg("/bin/cat");
        }
        let child = command
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        OwnedDirectChild::adopt(child).map_err(|failure| {
            format!("limited fixture adoption failed: {:?}", failure.reason).into()
        })
    }

    // Fixed trusted-main test fixture. All non-stdio inherited
    // descriptors are closed in the synthetic child only, before echo.
    // The negative case then opens exactly one extra read-only /dev/null.
    fn fd_fixture(
        extra: bool,
        wrong_cwd: bool,
    ) -> Result<OwnedDirectChild, Box<dyn std::error::Error>> {
        const CLEAN: &str = r#"
import os, errno
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
while True:
    data = os.read(0, 4096)
    if not data: break
    os.write(1, data)
"#;
        const EXTRA: &str = r#"
import os, errno
for name in os.listdir('/proc/self/fd'):
    fd = int(name)
    if fd > 2:
        try: os.close(fd)
        except OSError as e:
            if e.errno != errno.EBADF: raise
fd = os.open('/dev/null', os.O_RDONLY)
os.set_inheritable(fd, True)
while True:
    data = os.read(0, 4096)
    if not data: break
    os.write(1, data)
"#;
        let mut command = Command::new("/usr/bin/prlimit");
        command
            .args([
                "--cpu=120:120",
                "--fsize=67108864:67108864",
                "--core=0:0",
                "--nofile=256:256",
                "--as=2147483648:2147483648",
                "--",
                "/usr/bin/setpriv",
                "--reuid=65534",
                "--regid=65534",
                "--clear-groups",
                "--bounding-set=-all",
                "--inh-caps=-all",
                "--ambient-caps=-all",
                "--no-new-privs",
                "/usr/bin/python3",
                "-I",
                "-S",
                "-c",
                if extra { EXTRA } else { CLEAN },
            ])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if wrong_cwd {
            command.current_dir("/");
        }
        let child = command.spawn()?;
        OwnedDirectChild::adopt(child)
            .map_err(|e| format!("fd fixture adoption failed: {:?}", e.reason).into())
    }

    fn verify_fd_boundaries(scope: &SupervisorScope) -> Result<(), Box<dyn std::error::Error>> {
        let mut first = fd_fixture(false, false)?;
        let mut first_io = first
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("first fd transport: {e:?}"))?;
        echo(&mut first_io)?;
        first
            .verify_stdio_boundary(scope, &first_io)
            .map_err(|e| format!("clean stdio boundary rejected: {e:?}"))?;
        let mut second = fd_fixture(false, false)?;
        let mut second_io = second
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("second fd transport: {e:?}"))?;
        echo(&mut second_io)?;
        second
            .verify_stdio_boundary(scope, &second_io)
            .map_err(|e| format!("second stdio boundary rejected: {e:?}"))?;
        if !matches!(
            first.verify_stdio_boundary(scope, &second_io),
            Err(ChildError::FdBoundary(FdBoundaryError::WrongTransport))
        ) {
            return Err("unrelated transport was not explicitly rejected".into());
        }
        finish(&mut first, &mut first_io)?;
        finish(&mut second, &mut second_io)?;

        let mut extra = fd_fixture(true, false)?;
        let mut extra_io = extra
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("extra fd transport: {e:?}"))?;
        echo(&mut extra_io)?;
        if !matches!(
            extra.verify_stdio_boundary(scope, &extra_io),
            Err(ChildError::FdBoundary(
                FdBoundaryError::UnexpectedDescriptor
            ))
        ) {
            return Err("extra descriptor was not explicitly rejected".into());
        }
        finish(&mut extra, &mut extra_io)?;
        scope
            .recheck()
            .map_err(|e| format!("fd scope recheck: {e:?}"))?;
        println!("PAP_STDIO_BOUNDARY=PASS descriptors=3 pipe_identities_bound=true directions_verified=true wrong_transport_rejected=true extra_fd_rejected=true direct_children_reaped=true");
        Ok(())
    }

    fn verify_profiles(scope: &SupervisorScope) -> Result<(), Box<dyn std::error::Error>> {
        // The echo proves the fixed launcher has completed its transitions
        // and reached cat. Check actual kernel records, not fixture claims.
        let mut root = limited_fixture(false, false)?;
        let mut io = root
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("root fixture transport failed: {e:?}"))?;
        echo(&mut io)?;
        if !matches!(
            root.verify_fixed_profile(scope),
            Err(ChildError::Profile(ProfileError::CredentialMismatch))
        ) {
            return Err("root fixture did not fail credential verification".into());
        }
        finish(&mut root, &mut io)?;

        let mut dropped = limited_fixture(true, false)?;
        let mut io = dropped
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("dropped fixture transport failed: {e:?}"))?;
        echo(&mut io)?;
        dropped
            .verify_fixed_profile(scope)
            .map_err(|e| format!("dropped fixture profile rejected: {e:?}"))?;
        finish(&mut dropped, &mut io)?;

        let mut wrong = limited_fixture(true, true)?;
        let mut io = wrong
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("wrong limit fixture transport failed: {e:?}"))?;
        echo(&mut io)?;
        if !matches!(
            wrong.verify_fixed_profile(scope),
            Err(ChildError::Profile(ProfileError::ResourceLimitMismatch(
                "Max open files"
            )))
        ) {
            return Err("wrong descriptor limit was not explicitly rejected".into());
        }
        finish(&mut wrong, &mut io)?;
        scope
            .recheck()
            .map_err(|e| format!("profile scope recheck failed: {e:?}"))?;
        println!("PAP_CHILD_PROFILE=PASS uid=65534 gid=65534 capability_sets=0 no_new_privs=true limits=5 root_rejected=true wrong_nofile_rejected=true direct_children_reaped=true");
        Ok(())
    }

    fn echo(transport: &mut StdioTransport) -> Result<(), Box<dyn std::error::Error>> {
        let line = b"{\"id\":1,\"result\":{}}\n".to_vec();
        transport
            .enqueue(line)
            .map_err(|e| format!("enqueue failed: {e:?}"))?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut received = 0usize;
        while transport.pending_bytes() != 0 || received == 0 {
            if Instant::now() >= deadline {
                return Err("synthetic fixture echo timed out".into());
            }
            let batch = transport
                .pump()
                .map_err(|e| format!("echo failed: {e:?}"))?;
            if batch.stdout_eof {
                return Err("synthetic fixture exited before echo".into());
            }
            received += batch.frames.len();
        }
        if received != 1 {
            return Err("unexpected fixture frame count".into());
        }
        Ok(())
    }

    fn finish(
        owner: &mut OwnedDirectChild,
        transport: &mut StdioTransport,
    ) -> Result<(), Box<dyn std::error::Error>> {
        transport
            .close_input()
            .map_err(|e| format!("input close failed: {e:?}"))?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while !transport.is_drained() {
            if Instant::now() >= deadline {
                return Err("fixture drain timed out".into());
            }
            transport
                .pump()
                .map_err(|e| format!("drain failed: {e:?}"))?;
        }
        loop {
            match owner
                .poll_exit(Duration::from_millis(50))
                .map_err(|e| format!("wait failed: {e:?}"))?
            {
                DirectChildState::Reaped(DirectChildExit::Exited(0)) => return Ok(()),
                DirectChildState::Running if Instant::now() < deadline => {}
                state => return Err(format!("fixture not naturally reaped: {state:?}").into()),
            }
        }
    }

    fn verify_owned_network(scope: &SupervisorScope) -> Result<(), Box<dyn std::error::Error>> {
        // Reviewed-main synthetic test only. The verified private PID-1
        // scope is mandatory before the fixed loopback setup command.
        scope
            .recheck()
            .map_err(|e| format!("network scope: {e:?}"))?;
        let status = Command::new("/usr/sbin/ip")
            .args(["link", "set", "lo", "up"])
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            return Err("private loopback setup failed".into());
        }
        let network =
            LoopbackScope::verify_current(scope).map_err(|e| format!("network profile: {e:?}"))?;
        let mut child = fd_fixture(false, false)?;
        let mut io = child
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("network fixture transport: {e:?}"))?;
        echo(&mut io)?;
        child
            .verify_stdio_boundary(scope, &io)
            .map_err(|e| format!("network fixture stdio: {e:?}"))?;
        child
            .verify_loopback_scope(scope, &network)
            .map_err(|e| format!("owned child network: {e:?}"))?;
        finish(&mut child, &mut io)?;
        network
            .recheck(scope)
            .map_err(|e| format!("network final recheck: {e:?}"))?;
        println!("PAP_OWNED_LOOPBACK_SCOPE=PASS pid1=true private_namespace=true owned_child_profile=true stdio_verified=true direct_child_reaped=true");
        Ok(())
    }

    fn probe(record: &str) -> Result<(), Box<dyn std::error::Error>> {
        let baseline = NamespaceSnapshot::from_trusted_handoff(record)
            .map_err(|e| format!("baseline rejected: {e:?}"))?;
        let scope = SupervisorScope::verify_current(baseline)
            .map_err(|e| format!("supervisor rejected: {e:?}"))?;
        let current =
            NamespaceSnapshot::capture_current().map_err(|e| format!("capture failed: {e:?}"))?;
        // Negative test in actual PID 1: shared baseline cannot be accepted.
        if !matches!(
            SupervisorScope::verify_current(current),
            Err(NamespaceError::SharedNamespace("pid"))
        ) {
            return Err("shared namespace baseline accepted".into());
        }
        scope
            .recheck()
            .map_err(|e| format!("scope recheck failed: {e:?}"))?;

        let mut same = fixture(false)?;
        same.verify_namespace_membership(&scope)
            .map_err(|e| format!("same child rejected: {e:?}"))?;
        let mut io = same
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("transport failed: {e:?}"))?;
        echo(&mut io)?;
        same.verify_namespace_membership(&scope)
            .map_err(|e| format!("same child recheck failed: {e:?}"))?;
        finish(&mut same, &mut io)?;
        if !matches!(
            same.verify_namespace_membership(&scope),
            Err(ChildError::Namespace(NamespaceError::ChildNotRunning))
        ) {
            return Err("reaped child accepted as live member".into());
        }

        // Fixed test-only foreign fixture enters a new mount namespace and
        // execs cat (no fork). Its echo proves it reached cat after unshare.
        // This synthetic observation does not send real Harness requests.
        let mut foreign = fixture(true)?;
        let mut io = foreign
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("foreign fixture transport failed: {e:?}"))?;
        echo(&mut io)?;
        if !matches!(
            foreign.verify_namespace_membership(&scope),
            Err(ChildError::Namespace(NamespaceError::ChildScopeMismatch))
        ) {
            return Err("foreign mount namespace was not explicitly rejected".into());
        }
        finish(&mut foreign, &mut io)?;
        scope
            .recheck()
            .map_err(|e| format!("final scope recheck failed: {e:?}"))?;
        println!("PAP_NAMESPACE_SCOPE=PASS kinds=5 pid1=true shared_rejected=true same_child_verified=true foreign_mount_rejected=true reaped_child_rejected=true direct_children_reaped=true");
        verify_profiles(&scope)?;
        verify_fd_boundaries(&scope)?;
        verify_owned_network(&scope)
    }

    fn verify_root(
        namespace_record: &str,
        outer_record: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let baseline = NamespaceSnapshot::from_trusted_handoff(namespace_record)
            .map_err(|e| format!("namespace handoff: {e:?}"))?;
        let outer = OuterRoot::from_trusted_handoff(outer_record)
            .map_err(|e| format!("root handoff: {e:?}"))?;
        let scope = SupervisorScope::verify_current(baseline)
            .map_err(|e| format!("supervisor scope: {e:?}"))?;
        let root = RootScope::verify_current(&scope, outer)
            .map_err(|e| format!("private root scope: {e:?}"))?;
        let mounts = SyntheticMountAllowlist::verify_current(&scope, &root)
            .map_err(|e| format!("synthetic mount allowlist: {e:?}"))?;
        let current =
            OuterRoot::capture_current().map_err(|e| format!("current root capture: {e:?}"))?;
        if !matches!(
            RootScope::verify_current(&scope, current),
            Err(RootScopeError::SharedOuterRoot)
        ) {
            return Err("shared outer root accepted".into());
        }
        // The trusted setup has actually detached the previous root; a
        // synthetic probe does not imply all host objects are unreachable.
        if !matches!(std::fs::symlink_metadata("/old-root"),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            return Err("old-root mountpoint still present".into());
        }
        let mut child = fd_fixture(false, false)?;
        let mut io = child
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("root fixture transport: {e:?}"))?;
        echo(&mut io)?;
        child
            .verify_stdio_boundary(&scope, &io)
            .map_err(|e| format!("root fixture fd boundary: {e:?}"))?;
        child
            .verify_filesystem_scope(&scope, &root)
            .map_err(|e| format!("root fixture scope: {e:?}"))?;
        child
            .verify_synthetic_mount_allowlist(&scope, &root, &mounts)
            .map_err(|e| format!("root fixture mount topology: {e:?}"))?;
        finish(&mut child, &mut io)?;

        let mut wrong = fd_fixture(false, true)?;
        let mut io = wrong
            .take_transport(TransportLimits::default())
            .map_err(|e| format!("wrong cwd transport: {e:?}"))?;
        echo(&mut io)?;
        wrong
            .verify_stdio_boundary(&scope, &io)
            .map_err(|e| format!("wrong cwd fd boundary: {e:?}"))?;
        if !matches!(
            wrong.verify_filesystem_scope(&scope, &root),
            Err(ChildError::RootScope(
                RootScopeError::ChildWorkingDirectoryMismatch
            ))
        ) {
            return Err("wrong cwd not explicitly rejected".into());
        }
        finish(&mut wrong, &mut io)?;
        root.recheck(&scope)
            .map_err(|e| format!("root final recheck: {e:?}"))?;
        println!("PAP_ROOT_SCOPE=PASS tmpfs_root=true outer_root_distinct=true shared_root_rejected=true work_identity_bound=true stdio_verified=true wrong_cwd_rejected=true direct_children_reaped=true");

        // Actual main-only negative case: a new, unexpected mount, confined
        // to this disposable private root. No mount outside the namespace.
        std::fs::create_dir("/unexpected-mount")?;
        rustix::mount::mount(
            "tmpfs",
            "/unexpected-mount",
            "tmpfs",
            rustix::mount::MountFlags::NOSUID
                | rustix::mount::MountFlags::NODEV
                | rustix::mount::MountFlags::NOEXEC,
            Some(c"size=1m,nr_inodes=8,mode=0700"),
        )?;
        let rejected = matches!(
            mounts.recheck(&scope, &root),
            Err(MountAllowlistError::UnexpectedMount)
        );
        rustix::mount::unmount("/unexpected-mount", rustix::mount::UnmountFlags::empty())?;
        std::fs::remove_dir("/unexpected-mount")?;
        if !rejected {
            return Err("unexpected real mount not explicitly rejected".into());
        }
        mounts
            .recheck(&scope, &root)
            .map_err(|e| format!("mount allowlist recovery: {e:?}"))?;
        println!("PAP_SYNTHETIC_MOUNT_ALLOWLIST=PASS mounts=3 parent_identity_bound=true private_propagation=true usr_view_readonly=true unexpected_mount_rejected=true recovery_verified=true child_mounts_verified=true");
        Ok(())
    }

    pub fn main() -> ExitCode {
        let mut args = std::env::args().skip(1);
        let result = match (
            args.next().as_deref(),
            args.next(),
            args.next(),
            args.next(),
        ) {
            (Some("--capture"), None, None, None) => NamespaceSnapshot::capture_current()
                .map(|snapshot| println!("{}", snapshot.to_handoff_record()))
                .map_err(|e| format!("baseline capture failed: {e:?}").into()),
            (Some("--verify"), Some(record), None, None) => probe(&record),
            (Some("--capture-root"), None, None, None) => OuterRoot::capture_current()
                .map(|root| println!("{}", root.to_handoff_record()))
                .map_err(|e| format!("outer root capture failed: {e:?}").into()),
            (Some("--verify-root"), Some(ns), Some(root), None) => verify_root(&ns, &root),
            _ => {
                eprintln!(
                    "usage: verify_namespace_scope --capture | --verify <trusted-baseline-record> | --capture-root | --verify-root <namespace-record> <root-record>"
                );
                return ExitCode::from(2);
            }
        };
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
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
    eprintln!("Namespace acceptance requires Linux.");
    std::process::ExitCode::FAILURE
}

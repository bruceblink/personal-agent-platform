//! Trusted, main-only namespace identity acceptance. No real Harness,
//! credentials, external network, or arbitrary command input. This is an
//! observation probe, not a complete launcher or process-tree proof.
#[cfg(target_os = "linux")]
mod linux {
    use pap_runtime::harness::child_profile::ProfileError;
    use pap_runtime::harness::namespace::{NamespaceError, NamespaceSnapshot, SupervisorScope};
    use pap_runtime::harness::owned_child::{
        ChildError, DirectChildExit, DirectChildState, OwnedDirectChild,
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
        verify_profiles(&scope)
    }

    pub fn main() -> ExitCode {
        let mut args = std::env::args().skip(1);
        let result = match (args.next().as_deref(), args.next(), args.next()) {
            (Some("--capture"), None, None) => NamespaceSnapshot::capture_current()
                .map(|snapshot| println!("{}", snapshot.to_handoff_record()))
                .map_err(|e| format!("baseline capture failed: {e:?}").into()),
            (Some("--verify"), Some(record), None) => probe(&record),
            _ => {
                eprintln!(
                    "usage: verify_namespace_scope --capture | --verify <trusted-baseline-record>"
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

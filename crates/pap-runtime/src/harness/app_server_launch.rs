//! Fixed, synthetic-only App Server launch profile and procfs observation.
//!
//! This module does not spawn or authorize a process. The future trusted
//! launcher must enforce isolation and budgets and own the entire process
//! lifecycle. Command preparation is intentionally separate from execution.
use super::fd_boundary::{
    verify_supervisor_inheritance, FdBoundaryError, PreparedParentStdio, PreparedStdio,
};
use super::namespace::SupervisorScope;
use super::namespace::{current_procfs, proc_directory, NamespaceError};
use super::root_scope::{FrozenExecutableView, MountAllowlistError, RootScope};
#[cfg(feature = "trusted-app-server-probe")]
use super::{
    loopback::LoopbackScope,
    namespace::NamespaceSnapshot,
    owned_child::{ChildError, DirectChildExit, DirectChildState, OwnedDirectChild},
    root_scope::OuterRoot,
    transport::{StdioTransport, TransportError, TransportLimits, MAX_POLL_WAIT},
};
use rustix::fs::{fstat, fstatfs, openat2, FileType, Mode, OFlags, ResolveFlags, PROC_SUPER_MAGIC};
use rustix::io::Errno;
use std::{ffi::OsStr, path::Path, process::Command};
use std::{fs::File, io, io::Read, os::fd::OwnedFd};
#[cfg(feature = "trusted-app-server-probe")]
use std::{
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

pub const APP_SERVER_PATH: &str = "/opt/pap-exec/bin/codex";
pub const APP_SERVER_CWD: &str = "/work";
pub const APP_SERVER_CODEX_HOME: &str = "/work/.codex";
pub const APP_SERVER_ARGS: [&str; 3] = ["app-server", "--listen", "stdio://"];
#[cfg(feature = "trusted-app-server-probe")]
pub const MAX_TRUSTED_APP_SERVER_STARTUP_BUDGET: Duration = Duration::from_secs(30);
// A fresh disposable work directory only; never copy the host environment,
// home, credentials, proxy settings or model-provider configuration.
pub const APP_SERVER_ENV: [(&str, &str); 5] = [
    ("HOME", "/work"),
    ("CODEX_HOME", APP_SERVER_CODEX_HOME),
    ("PATH", "/opt/pap-exec/bin"),
    ("LANG", "C.UTF-8"),
    ("TMPDIR", "/work"),
];
const MAX_RECORD_BYTES: usize = 4096;
#[cfg(feature = "trusted-app-server-probe")]
const TRUSTED_HELPER_PATH: &str = "/proc/self/exe";
#[cfg(feature = "trusted-app-server-probe")]
pub const APP_SERVER_START_GATE: &[u8] = b"{\"pap/launcherStart\":true}\n";
#[cfg(feature = "trusted-app-server-probe")]
pub const APP_SERVER_WRONG_START_GATE: &[u8] = b"{\"pap/launcherStart\":null}\n";
#[cfg(feature = "trusted-app-server-probe")]
pub const APP_SERVER_REJECTED_GATE_EXIT: u8 = 7;
#[cfg(feature = "trusted-app-server-probe")]
pub const APP_SERVER_GATE_REJECTED_MARKER: &str =
    "PAP_FIXED_APP_SERVER_GATE_REJECTED codex_exec=false";
#[cfg(feature = "trusted-app-server-probe")]
pub const FIXED_APP_SERVER_CHILD_ARGUMENT: &str = "--fixed-app-server-child";
#[cfg(feature = "trusted-app-server-probe")]
pub const GATE_REJECTION_PROBE_CHILD_ARGUMENT: &str = "--fixed-app-server-gate-rejection-probe";

#[cfg(feature = "trusted-app-server-probe")]
#[derive(Clone, Copy)]
enum TrustedProbeHelperMode {
    AppServer,
    RejectGate,
}

#[cfg(feature = "trusted-app-server-probe")]
impl TrustedProbeHelperMode {
    fn argument(self) -> &'static str {
        match self {
            Self::AppServer => FIXED_APP_SERVER_CHILD_ARGUMENT,
            Self::RejectGate => GATE_REJECTION_PROBE_CHILD_ARGUMENT,
        }
    }
}

#[cfg(feature = "trusted-app-server-probe")]
#[derive(Clone, Copy)]
enum TrustedProbeGate {
    AppServerStart,
    RejectedStart,
}

#[cfg(feature = "trusted-app-server-probe")]
impl TrustedProbeGate {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::AppServerStart => APP_SERVER_START_GATE,
            Self::RejectedStart => APP_SERVER_WRONG_START_GATE,
        }
    }
}

#[cfg(feature = "trusted-app-server-probe")]
fn report_trusted_probe_child_exit(transport: &mut StdioTransport, stage: &str) {
    let pump = transport
        .pump()
        .map(|batch| (batch.stdout_eof, batch.stderr_eof, batch.frames.len()));
    let stderr = String::from_utf8_lossy(transport.trusted_probe_stderr());
    eprintln!(
        "PAP_TRUSTED_APP_SERVER_HELPER={stage} stderr_bytes={} stderr={stderr:?} pump={pump:?}",
        transport.stderr_bytes()
    );
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchProfileError {
    RecordTooLarge,
    InvalidRecord,
    ArgumentsMismatch,
    EnvironmentMismatch,
    Namespace(NamespaceError),
    Io(io::ErrorKind),
}
impl From<NamespaceError> for LaunchProfileError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}
impl From<Errno> for LaunchProfileError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}
impl From<io::Error> for LaunchProfileError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}

/// Configuration-only errors; no caller-selected command or raw launch token.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaunchPreparationError {
    FrozenView(MountAllowlistError),
    Stdio(FdBoundaryError),
    ProgramMismatch,
    ArgumentsMismatch,
    EnvironmentMismatch,
    WorkingDirectoryMismatch,
    #[cfg(feature = "trusted-app-server-probe")]
    Spawn(io::ErrorKind),
    #[cfg(feature = "trusted-app-server-probe")]
    Child(ChildError),
    #[cfg(feature = "trusted-app-server-probe")]
    ChildExited(DirectChildExit),
    #[cfg(feature = "trusted-app-server-probe")]
    Transport(TransportError),
    #[cfg(feature = "trusted-app-server-probe")]
    UnexpectedLauncherOutput,
}

/// Opaque fixed App Server command and its prepared parent stdio half.
/// Deliberately exposes no Command accessor, mutation or spawn API.
/// Preparation does not prove pre-exec privilege/resource enforcement,
/// atomic executable binding, readiness, or post-exec pipe identities.
#[must_use = "the prepared command owns all stdio endpoints until dropped"]
pub struct PreparedAppServerCommand<'scope, 'binding, 'mount, 'layout> {
    command: Command,
    parent: PreparedParentStdio,
    #[cfg(feature = "trusted-app-server-probe")]
    child_stdio: [Stdio; 3],
    scope: &'scope SupervisorScope,
    root: &'scope RootScope,
    view: &'scope FrozenExecutableView<'binding, 'mount, 'layout>,
}

fn fixed_command() -> Command {
    let mut command = Command::new(APP_SERVER_PATH);
    command
        .args(APP_SERVER_ARGS)
        .env_clear()
        .envs(APP_SERVER_ENV)
        .current_dir(APP_SERVER_CWD);
    command
}

fn verify_command_metadata(command: &Command) -> Result<(), LaunchPreparationError> {
    if command.get_program() != OsStr::new(APP_SERVER_PATH) {
        return Err(LaunchPreparationError::ProgramMismatch);
    }
    if !command.get_args().eq(APP_SERVER_ARGS.map(OsStr::new)) {
        return Err(LaunchPreparationError::ArgumentsMismatch);
    }
    if command.get_current_dir() != Some(Path::new(APP_SERVER_CWD)) {
        return Err(LaunchPreparationError::WorkingDirectoryMismatch);
    }
    let mut seen = [false; APP_SERVER_ENV.len()];
    for (key, value) in command.get_envs() {
        let index = APP_SERVER_ENV
            .iter()
            .position(|(name, expected)| {
                key == OsStr::new(name) && value == Some(OsStr::new(expected))
            })
            .ok_or(LaunchPreparationError::EnvironmentMismatch)?;
        if seen[index] {
            return Err(LaunchPreparationError::EnvironmentMismatch);
        }
        seen[index] = true;
    }
    if seen.into_iter().all(|present| present) {
        Ok(())
    } else {
        Err(LaunchPreparationError::EnvironmentMismatch)
    }
}

impl<'scope, 'binding, 'mount, 'layout>
    PreparedAppServerCommand<'scope, 'binding, 'mount, 'layout>
{
    /// Build only inside the already verified frozen execution view and
    /// quiescent supervisor. All arguments and explicit environment entries
    /// are constants. The private builder clears inherited environment;
    /// metadata recheck alone is not evidence of actual post-exec env.
    pub fn prepare(
        scope: &'scope SupervisorScope,
        root: &'scope RootScope,
        view: &'scope FrozenExecutableView<'binding, 'mount, 'layout>,
    ) -> Result<Self, LaunchPreparationError> {
        view.recheck(scope, root)
            .map_err(LaunchPreparationError::FrozenView)?;
        let (parent, child_stdio) = PreparedStdio::prepare(scope)
            .and_then(|prepared| prepared.into_handoff(scope))
            .map_err(LaunchPreparationError::Stdio)?;
        #[cfg(feature = "trusted-app-server-probe")]
        let (command, child_stdio) = (fixed_command(), child_stdio);
        #[cfg(not(feature = "trusted-app-server-probe"))]
        let command = {
            let [input, output, errors] = child_stdio;
            let mut command = fixed_command();
            command.stdin(input).stdout(output).stderr(errors);
            command
        };
        let prepared = Self {
            command,
            parent,
            #[cfg(feature = "trusted-app-server-probe")]
            child_stdio,
            scope,
            root,
            view,
        };
        prepared.recheck()?;
        Ok(prepared)
    }

    /// Recheck the exact borrowed evidence retained during preparation.
    /// Callers cannot substitute another scope, root or executable view.
    /// This is point-in-time only and grants no launch permission.
    pub fn recheck(&self) -> Result<(), LaunchPreparationError> {
        self.view
            .recheck(self.scope, self.root)
            .map_err(LaunchPreparationError::FrozenView)?;
        verify_supervisor_inheritance(self.scope).map_err(LaunchPreparationError::Stdio)?;
        self.parent
            .recheck_endpoints()
            .map_err(LaunchPreparationError::Stdio)?;
        verify_command_metadata(&self.command)?;
        verify_supervisor_inheritance(self.scope).map_err(LaunchPreparationError::Stdio)?;
        self.view
            .recheck(self.scope, self.root)
            .map_err(LaunchPreparationError::FrozenView)
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn spawn_trusted_helper(
        self,
        baseline: NamespaceSnapshot,
        outer: OuterRoot,
        limits: TransportLimits,
        mode: TrustedProbeHelperMode,
    ) -> Result<(OwnedDirectChild, StdioTransport), LaunchPreparationError> {
        self.recheck()?;
        let Self {
            command: _command,
            parent,
            child_stdio,
            scope,
            ..
        } = self;
        let namespace_record = baseline.to_handoff_record();
        let outer_root_record = outer.to_handoff_record();
        let [input, output, errors] = child_stdio;
        let mut launcher = Command::new(TRUSTED_HELPER_PATH);
        launcher
            .args([
                mode.argument(),
                namespace_record.as_str(),
                outer_root_record.as_str(),
            ])
            .env_clear()
            .current_dir(APP_SERVER_CWD)
            .stdin(input)
            .stdout(output)
            .stderr(errors);
        let child = launcher
            .spawn()
            .map_err(|error| LaunchPreparationError::Spawn(error.kind()))?;
        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=SPAWNED pid={}", child.id());
        let mut owner = match OwnedDirectChild::adopt_app_server_trial(child) {
            Ok(owner) => owner,
            Err(failure) => {
                let reason = failure.reason;
                let mut original_child = failure.child;
                let already_exited = match original_child.try_wait() {
                    Ok(Some(_)) => true,
                    Ok(None) => false,
                    Err(error) => {
                        let _ = original_child.kill();
                        let _ = original_child.wait();
                        return Err(LaunchPreparationError::Spawn(error.kind()));
                    }
                };
                if !already_exited {
                    let _ = original_child.kill();
                    if let Err(error) = original_child.wait() {
                        return Err(LaunchPreparationError::Spawn(error.kind()));
                    }
                }
                return Err(LaunchPreparationError::Child(reason));
            }
        };
        verify_supervisor_inheritance(scope).map_err(LaunchPreparationError::Stdio)?;

        let profile_deadline = Instant::now() + Duration::from_secs(5);
        let mut last_profile_error = ChildError::NotRunning;
        loop {
            let state = owner.state();
            if state != DirectChildState::Running {
                eprintln!(
                    "PAP_TRUSTED_APP_SERVER_HELPER=PROFILE_CHILD_STATE state={state:?} last={last_profile_error:?}"
                );
                return Err(match state {
                    DirectChildState::Reaped(exit) => LaunchPreparationError::ChildExited(exit),
                    _ => LaunchPreparationError::Child(last_profile_error),
                });
            }
            match owner.verify_fixed_profile(scope) {
                Ok(()) => break,
                Err(error) => {
                    last_profile_error = error;
                    if Instant::now() >= profile_deadline {
                        eprintln!(
                            "PAP_TRUSTED_APP_SERVER_HELPER=PROFILE_TIMEOUT state={:?} last={last_profile_error:?}",
                            owner.state()
                        );
                        return match owner
                            .poll_exit(Duration::ZERO)
                            .map_err(LaunchPreparationError::Child)?
                        {
                            DirectChildState::Reaped(exit) => {
                                Err(LaunchPreparationError::ChildExited(exit))
                            }
                            _ => Err(LaunchPreparationError::Child(last_profile_error)),
                        };
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=PROFILE_PASS");

        let transport = owner
            .take_prepared_transport(scope, parent, limits)
            .map_err(LaunchPreparationError::Child)?;
        owner
            .verify_stdio_boundary(scope, &transport)
            .map_err(LaunchPreparationError::Child)?;
        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=STDIO_PASS");
        Ok((owner, transport))
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn send_fixed_gate(
        transport: &mut StdioTransport,
        gate: TrustedProbeGate,
        deadline: Instant,
    ) -> Result<(), LaunchPreparationError> {
        transport
            .enqueue(gate.bytes().to_vec())
            .map_err(LaunchPreparationError::Transport)?;
        while transport.pending_bytes() != 0 {
            if Instant::now() >= deadline {
                return Err(LaunchPreparationError::Transport(
                    TransportError::DeadlineExceeded,
                ));
            }
            let batch = transport
                .pump()
                .map_err(LaunchPreparationError::Transport)?;
            if batch.stdout_eof || batch.stderr_eof || !batch.frames.is_empty() {
                return Err(LaunchPreparationError::UnexpectedLauncherOutput);
            }
        }
        Ok(())
    }

    #[cfg(feature = "trusted-app-server-probe")]
    fn verify_rejected_start_gate(
        self,
        baseline: NamespaceSnapshot,
        outer: OuterRoot,
        network: &LoopbackScope,
        limits: TransportLimits,
    ) -> Result<(), LaunchPreparationError> {
        let scope = self.scope;
        let root = self.root;
        let view = self.view;
        let (mut owner, mut transport) =
            self.spawn_trusted_helper(baseline, outer, limits, TrustedProbeHelperMode::RejectGate)?;
        owner
            .verify_filesystem_scope(scope, root)
            .map_err(LaunchPreparationError::Child)?;
        owner
            .verify_loopback_scope(scope, network)
            .map_err(LaunchPreparationError::Child)?;
        view.recheck(scope, root)
            .map_err(LaunchPreparationError::FrozenView)?;

        let gate_deadline = Instant::now() + Duration::from_secs(5);
        Self::send_fixed_gate(
            &mut transport,
            TrustedProbeGate::RejectedStart,
            gate_deadline,
        )?;
        transport
            .close_input()
            .map_err(LaunchPreparationError::Transport)?;
        let drain_deadline = Instant::now() + Duration::from_secs(5);
        let (mut stdout_eof, mut stderr_eof) = (false, false);
        while !stdout_eof || !stderr_eof {
            if Instant::now() >= drain_deadline {
                return Err(LaunchPreparationError::Transport(
                    TransportError::DeadlineExceeded,
                ));
            }
            let batch = transport
                .pump()
                .map_err(LaunchPreparationError::Transport)?;
            if !batch.frames.is_empty() {
                return Err(LaunchPreparationError::UnexpectedLauncherOutput);
            }
            stdout_eof |= batch.stdout_eof;
            stderr_eof |= batch.stderr_eof;
        }
        if !transport
            .trusted_probe_stderr()
            .windows(APP_SERVER_GATE_REJECTED_MARKER.len())
            .any(|window| window == APP_SERVER_GATE_REJECTED_MARKER.as_bytes())
        {
            return Err(LaunchPreparationError::UnexpectedLauncherOutput);
        }

        let reap_deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match owner
                .poll_exit(MAX_POLL_WAIT)
                .map_err(LaunchPreparationError::Child)?
            {
                DirectChildState::Reaped(DirectChildExit::Exited(code))
                    if code == i32::from(APP_SERVER_REJECTED_GATE_EXIT) =>
                {
                    break;
                }
                DirectChildState::Reaped(exit) => {
                    return Err(LaunchPreparationError::ChildExited(exit));
                }
                DirectChildState::OwnershipLost | DirectChildState::ReapDeadlineExceeded => {
                    return Err(LaunchPreparationError::Child(ChildError::OwnershipLost));
                }
                DirectChildState::Running | DirectChildState::StopRequested => {
                    if Instant::now() >= reap_deadline {
                        return Err(LaunchPreparationError::Child(ChildError::NotRunning));
                    }
                }
            }
        }

        view.recheck(scope, root)
            .map_err(LaunchPreparationError::FrozenView)?;
        network
            .recheck(scope)
            .map_err(|error| LaunchPreparationError::Child(ChildError::Loopback(error)))?;
        verify_supervisor_inheritance(scope).map_err(LaunchPreparationError::Stdio)?;
        eprintln!("PAP_TRUSTED_APP_SERVER_GATE_REJECT=PASS fixed_helper=true wrong_gate_rejected=true stdout_eof={stdout_eof} stderr_eof={stderr_eof} helper_wait_reaped=true codex_exec=false exit={}", APP_SERVER_REJECTED_GATE_EXIT);
        Ok(())
    }

    /// Launch only from the reviewed, main-only Linux acceptance probe. The
    /// feature-gated helper applies the existing synthetic child profile,
    /// waits for parent profile/stdio verification, then execs this fixed
    /// App Server. This is not a production spawn API or arbitrary command
    /// surface. After the independent gate-rejection probe, the bounded
    /// startup budget begins before spawning the fixed helper and its returned
    /// absolute deadline also covers the start gate and initialize/initialized.
    #[cfg(feature = "trusted-app-server-probe")]
    #[doc(hidden)]
    pub fn launch_trusted_probe(
        self,
        baseline: NamespaceSnapshot,
        outer: OuterRoot,
        network: &LoopbackScope,
        limits: TransportLimits,
        startup_budget: Duration,
    ) -> Result<(OwnedDirectChild, StdioTransport, Instant), LaunchPreparationError> {
        if startup_budget.is_zero() || startup_budget > MAX_TRUSTED_APP_SERVER_STARTUP_BUDGET {
            return Err(LaunchPreparationError::Transport(
                TransportError::InvalidLimits,
            ));
        }
        self.recheck()?;
        let (scope, root, view) = (self.scope, self.root, self.view);
        let rejection_probe = Self::prepare(scope, root, view)?;
        rejection_probe.verify_rejected_start_gate(baseline, outer, network, limits)?;

        let startup_started = Instant::now();
        let startup_deadline = startup_started.checked_add(startup_budget).ok_or(
            LaunchPreparationError::Transport(TransportError::InvalidLimits),
        )?;
        let (mut owner, mut transport) =
            self.spawn_trusted_helper(baseline, outer, limits, TrustedProbeHelperMode::AppServer)?;
        Self::send_fixed_gate(
            &mut transport,
            TrustedProbeGate::AppServerStart,
            startup_deadline,
        )?;
        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=GATE_PASS");
        let gate_passed = Instant::now();
        eprintln!(
            "PAP_TRUSTED_APP_SERVER_TIMING phase=gate elapsed_ms={}",
            startup_started.elapsed().as_millis()
        );

        let mut last_launch_error = ChildError::NotRunning;
        loop {
            if Instant::now() >= startup_deadline {
                return Err(LaunchPreparationError::Transport(
                    TransportError::DeadlineExceeded,
                ));
            }
            let state = owner.state();
            if state != DirectChildState::Running {
                report_trusted_probe_child_exit(&mut transport, "LAUNCH_CHILD_STATE");
                eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_STATE state={state:?} last={last_launch_error:?}");
                return Err(match state {
                    DirectChildState::Reaped(exit) => LaunchPreparationError::ChildExited(exit),
                    _ => LaunchPreparationError::Child(last_launch_error),
                });
            }
            match owner.verify_fixed_app_server_launch(scope, root, network, view) {
                Ok(()) if Instant::now() < startup_deadline => break,
                Ok(()) => {
                    eprintln!(
                        "PAP_TRUSTED_APP_SERVER_TIMING phase=identity_deadline elapsed_ms={} after_gate_ms={}",
                        startup_started.elapsed().as_millis(),
                        gate_passed.elapsed().as_millis()
                    );
                    return Err(LaunchPreparationError::Transport(
                        TransportError::DeadlineExceeded,
                    ));
                }
                Err(error) => {
                    last_launch_error = error;
                    let state = owner.state();
                    if state != DirectChildState::Running {
                        report_trusted_probe_child_exit(&mut transport, "LAUNCH_CHILD_EXIT");
                        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_STATE state={state:?} last={last_launch_error:?}");
                        return Err(match state {
                            DirectChildState::Reaped(exit) => {
                                LaunchPreparationError::ChildExited(exit)
                            }
                            _ => LaunchPreparationError::Child(last_launch_error),
                        });
                    }
                    if Instant::now() >= startup_deadline {
                        eprintln!(
                            "PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_TIMEOUT state={:?} last={last_launch_error:?}",
                            owner.state()
                        );
                        return Err(LaunchPreparationError::Child(last_launch_error));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
        eprintln!("PAP_TRUSTED_APP_SERVER_HELPER=LAUNCH_PASS");
        eprintln!(
            "PAP_TRUSTED_APP_SERVER_TIMING phase=identity elapsed_ms={} after_gate_ms={}",
            startup_started.elapsed().as_millis(),
            gate_passed.elapsed().as_millis()
        );
        owner
            .verify_bound_stdio_pipes(scope, &transport)
            .map_err(LaunchPreparationError::Child)?;
        Ok((owner, transport, startup_deadline))
    }
}

fn fields(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>, LaunchProfileError> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(LaunchProfileError::RecordTooLarge);
    }
    // Kernel records are NUL-delimited and must terminate with exactly one
    // NUL. Empty arguments/variables are not part of the fixed profile.
    let body = bytes
        .strip_suffix(&[0])
        .ok_or(LaunchProfileError::InvalidRecord)?;
    if body.is_empty() || body.split(|b| *b == 0).any(|s| s.is_empty()) {
        return Err(LaunchProfileError::InvalidRecord);
    }
    Ok(body.split(|b| *b == 0))
}

fn verify_arguments(bytes: &[u8]) -> Result<(), LaunchProfileError> {
    if fields(bytes)?.eq(std::iter::once(APP_SERVER_PATH)
        .chain(APP_SERVER_ARGS)
        .map(str::as_bytes))
    {
        Ok(())
    } else {
        Err(LaunchProfileError::ArgumentsMismatch)
    }
}

fn verify_environment(bytes: &[u8]) -> Result<(), LaunchProfileError> {
    let mut seen = [false; APP_SERVER_ENV.len()];
    for entry in fields(bytes)? {
        let index = APP_SERVER_ENV
            .iter()
            .position(|(key, value)| {
                entry
                    .strip_prefix(key.as_bytes())
                    .and_then(|rest| rest.strip_prefix(b"="))
                    == Some(value.as_bytes())
            })
            .ok_or(LaunchProfileError::EnvironmentMismatch)?;
        if seen[index] {
            return Err(LaunchProfileError::EnvironmentMismatch);
        }
        seen[index] = true;
    }
    if seen.into_iter().all(|v| v) {
        Ok(())
    } else {
        Err(LaunchProfileError::EnvironmentMismatch)
    }
}

#[derive(Clone, Copy)]
enum Record {
    CommandLine,
    Environment,
}
fn read_record(process: &OwnedFd, record: Record) -> Result<Vec<u8>, LaunchProfileError> {
    let name = match record {
        Record::CommandLine => "cmdline",
        Record::Environment => "environ",
    };
    let fd = openat2(
        process,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    if fstatfs(&fd)?.f_type != PROC_SUPER_MAGIC
        || FileType::from_raw_mode(fstat(&fd)?.st_mode) != FileType::RegularFile
    {
        return Err(LaunchProfileError::InvalidRecord);
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(LaunchProfileError::RecordTooLarge);
    }
    Ok(bytes)
}

/// Called only by the retained OwnedDirectChild. Never log or return the
/// actual environment; errors report only the category of the mismatch.
/// Linux cmdline/environ are observations, not immutable launch evidence.
pub(super) fn observe_owned_pid(pid: u32) -> Result<(), LaunchProfileError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    for _ in 0..2 {
        verify_arguments(&read_record(&process, Record::CommandLine)?)?;
        verify_environment(&read_record(&process, Record::Environment)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> Vec<u8> {
        std::iter::once(APP_SERVER_PATH)
            .chain(APP_SERVER_ARGS)
            .flat_map(|s| s.as_bytes().iter().copied().chain([0]))
            .collect()
    }
    fn env(reverse: bool) -> Vec<u8> {
        let mut vars = APP_SERVER_ENV;
        if reverse {
            vars.reverse();
        }
        vars.into_iter()
            .flat_map(|(k, v)| format!("{k}={v}\0").into_bytes())
            .collect()
    }

    #[cfg(feature = "trusted-app-server-probe")]
    #[test]
    fn rejected_start_gate_is_a_fixed_equal_length_line() {
        assert_ne!(APP_SERVER_WRONG_START_GATE, APP_SERVER_START_GATE);
        assert_eq!(
            APP_SERVER_WRONG_START_GATE.len(),
            APP_SERVER_START_GATE.len()
        );
        assert_eq!(APP_SERVER_WRONG_START_GATE.last(), Some(&b'\n'));
        assert!(
            !APP_SERVER_WRONG_START_GATE[..APP_SERVER_WRONG_START_GATE.len() - 1].contains(&b'\n')
        );
        assert_eq!(
            TrustedProbeHelperMode::RejectGate.argument(),
            GATE_REJECTION_PROBE_CHILD_ARGUMENT
        );
        assert_ne!(
            TrustedProbeHelperMode::RejectGate.argument(),
            TrustedProbeHelperMode::AppServer.argument()
        );
    }

    #[test]
    fn fixed_command_metadata_is_exact_and_rejects_mutation() {
        assert_eq!(verify_command_metadata(&fixed_command()), Ok(()));
        assert_eq!(
            verify_command_metadata(&Command::new("/bin/false")),
            Err(LaunchPreparationError::ProgramMismatch)
        );
        let mut extra_arg = fixed_command();
        extra_arg.arg("--help");
        assert_eq!(
            verify_command_metadata(&extra_arg),
            Err(LaunchPreparationError::ArgumentsMismatch)
        );
        let mut wrong_cwd = fixed_command();
        wrong_cwd.current_dir("/");
        assert_eq!(
            verify_command_metadata(&wrong_cwd),
            Err(LaunchPreparationError::WorkingDirectoryMismatch)
        );
        for (key, value) in [
            ("HOME", "/host"),
            ("LD_PRELOAD", "fixture"),
            ("OPENAI_API_KEY", "synthetic-do-not-inherit"),
        ] {
            let mut changed = fixed_command();
            changed.env(key, value);
            assert_eq!(
                verify_command_metadata(&changed),
                Err(LaunchPreparationError::EnvironmentMismatch)
            );
        }
        let mut missing = fixed_command();
        missing.env_remove("TMPDIR");
        assert_eq!(
            verify_command_metadata(&missing),
            Err(LaunchPreparationError::EnvironmentMismatch)
        );
    }

    #[test]
    fn fixed_arguments_require_exact_path_and_order() {
        assert_eq!(verify_arguments(&args()), Ok(()));
        let mut extra = args();
        extra.extend_from_slice(b"--help\0");
        assert_eq!(
            verify_arguments(&extra),
            Err(LaunchProfileError::ArgumentsMismatch)
        );
        assert_eq!(
            verify_arguments(b"/opt/codex-package/bin/codex\0app-server\0--listen\0stdio://\0"),
            Err(LaunchProfileError::ArgumentsMismatch)
        );
        assert_eq!(
            verify_arguments(b"/opt/pap-exec/bin/codex\0--listen\0stdio://\0app-server\0"),
            Err(LaunchProfileError::ArgumentsMismatch)
        );
    }

    #[test]
    fn environment_is_an_exact_order_independent_allowlist() {
        assert_eq!(verify_environment(&env(false)), Ok(()));
        assert_eq!(verify_environment(&env(true)), Ok(()));
        for extra in [
            b"HOME=/work\0".as_slice(),
            b"OPENAI_API_KEY=synthetic-do-not-inherit\0".as_slice(),
            b"HTTPS_PROXY=http://fixture.invalid\0".as_slice(),
            b"LD_PRELOAD=fixture\0".as_slice(),
        ] {
            let mut record = env(false);
            record.extend_from_slice(extra);
            assert_eq!(
                verify_environment(&record),
                Err(LaunchProfileError::EnvironmentMismatch)
            );
        }
        assert_eq!(
            verify_environment(b"HOME=/work\0"),
            Err(LaunchProfileError::EnvironmentMismatch)
        );
        let mut changed = env(false);
        changed.splice(..11, b"HOME=/host\0".iter().copied());
        assert!(verify_environment(&changed).is_err());
    }

    #[test]
    fn malformed_or_oversized_records_fail_closed() {
        for record in [b"".as_slice(), b"\0", b"abc", b"abc\0\0", b"a\0\0b\0"] {
            assert_eq!(
                verify_arguments(record),
                Err(LaunchProfileError::InvalidRecord)
            );
            assert_eq!(
                verify_environment(record),
                Err(LaunchProfileError::InvalidRecord)
            );
        }
        let oversized = vec![b'a'; MAX_RECORD_BYTES + 1];
        assert_eq!(
            verify_arguments(&oversized),
            Err(LaunchProfileError::RecordTooLarge)
        );
        assert_eq!(
            verify_environment(&oversized),
            Err(LaunchProfileError::RecordTooLarge)
        );
    }
}

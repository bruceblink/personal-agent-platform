//! Exclusive direct-child lifecycle for a future trusted isolated launcher.
//!
//! This module NEVER starts a process or accepts a bare numeric PID as a
//! public input. The trusted host must supply its own freshly spawned,
//! exclusive direct child; isolation, authorization, resource limits and
//! complete namespace/tree reclamation remain separate required proofs.
//! A direct-child exit is NOT a ResourcesReclaimed or task-result token.
use super::app_server_launch::{self, LaunchProfileError};
use super::child_profile::{self, FixedProfile, ProfileError};
use super::fd_boundary::{self, FdBoundaryError, PipeContract, PreparedParentStdio};
use super::loopback::{LoopbackError, LoopbackScope};
use super::namespace::{NamespaceError, SupervisorScope};
use super::root_scope::{
    FrozenExecutableView, MountAllowlistError, RootScope, RootScopeError, SyntheticMountAllowlist,
};
use super::transport::{StdioTransport, TransportError, TransportLimits, MAX_POLL_WAIT};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::io::{fcntl_getfd, Errno, FdFlags};
use rustix::process::{
    pidfd_open, pidfd_send_signal, waitid, Pid, PidfdFlags, Signal, WaitId, WaitIdOptions,
    WaitIdStatus,
};
use std::{fs::File, io};

mod executable;
pub use executable::ExecutableIdentityError;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::process::ExitStatusExt;
use std::process::Child;
use std::time::{Duration, Instant};

pub const REAP_BUDGET: Duration = Duration::from_secs(5);
const DROP_BUDGET: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChildError {
    InvalidPid,
    PidfdUnavailable,
    OwnershipLost,
    UnexpectedWaitStatus,
    MissingPipes,
    NotRunning,
    TransportAlreadyTaken,
    Transport(TransportError),
    Namespace(NamespaceError),
    Loopback(LoopbackError),
    Profile(ProfileError),
    FdBoundary(FdBoundaryError),
    RootScope(RootScopeError),
    MountAllowlist(MountAllowlistError),
    ExecutableIdentity(ExecutableIdentityError),
    LaunchProfile(LaunchProfileError),
    Io(io::ErrorKind),
}

impl From<io::Error> for ChildError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}
impl From<Errno> for ChildError {
    fn from(error: Errno) -> Self {
        io::Error::from_raw_os_error(error.raw_os_error()).into()
    }
}
impl From<TransportError> for ChildError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

/// Adoption failure returns the original Child to the trusted host. No
/// silently dropped live child and no numeric-PID signaling fallback.
#[derive(Debug)]
#[must_use = "the trusted host must dispose of the returned child"]
pub struct AdoptionFailure {
    pub reason: ChildError,
    pub child: Child,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectChildExit {
    Exited(i32),
    Signaled(i32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectChildState {
    Running,
    StopRequested,
    ReapDeadlineExceeded,
    Reaped(DirectChildExit),
    OwnershipLost,
}

fn wait_status(status: WaitIdStatus) -> Result<DirectChildExit, ChildError> {
    if let Some(code) = status.exit_status() {
        Ok(DirectChildExit::Exited(code))
    } else if let Some(signal) = status.terminating_signal() {
        Ok(DirectChildExit::Signaled(signal))
    } else {
        Err(ChildError::UnexpectedWaitStatus)
    }
}

fn pidfd_for(child: &Child) -> Result<OwnedFd, ChildError> {
    let pid = i32::try_from(child.id())
        .ok()
        .and_then(Pid::from_raw)
        .ok_or(ChildError::InvalidPid)?;
    let fd = pidfd_open(pid, PidfdFlags::empty()).map_err(|_| ChildError::PidfdUnavailable)?;
    if !fcntl_getfd(&fd)?.contains(FdFlags::CLOEXEC) {
        return Err(ChildError::PidfdUnavailable);
    }
    // Verify that this PIDFD is waitable as our DIRECT child before accepting
    // ownership. WNOWAIT does not consume an already available exit status.
    match waitid(
        WaitId::PidFd(fd.as_fd()),
        WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
    ) {
        Ok(_) => Ok(fd),
        Err(Errno::CHILD) => Err(ChildError::OwnershipLost),
        Err(e) => Err(e.into()),
    }
}

/// Trusted-host-only owner. It owns the Child and its original stdio until
/// take_transport consumes the pipes exactly once. The host must not install
/// competing waiters or SIGCHLD auto-reap behavior, and must independently
/// own/reclaim the outer PID namespace. Never use this as a sandbox proof.
///
/// Explicitly request_stop and poll_exit before dropping. Drop attempts a
/// bounded best-effort direct-child kill/reap, but cannot report a failure
/// and does not certify cleanup. The outer trusted supervisor must handle
/// all incomplete teardown (including panic, deadline and process-tree exit).
#[must_use = "explicitly stop/reap the direct child and separately reclaim the namespace"]
pub struct OwnedDirectChild {
    child: Child,
    profile: FixedProfile,
    pidfd: Option<OwnedFd>,
    state: DirectChildState,
    stop_deadline: Option<Instant>,
    signal_sent: bool,
    pipes_taken: bool,
    pipe_contract: Option<PipeContract>,
}

impl OwnedDirectChild {
    /// Consume only a freshly spawned Child from the trusted host. A cached
    /// or already observed exit is accepted as direct-child evidence without
    /// reopening a numeric PID. No spawn/command interface is supplied.
    pub fn adopt(child: Child) -> Result<Self, AdoptionFailure> {
        Self::adopt_with_profile(child, FixedProfile::Synthetic)
    }

    #[cfg(feature = "trusted-app-server-probe")]
    pub(super) fn adopt_app_server_trial(child: Child) -> Result<Self, AdoptionFailure> {
        Self::adopt_with_profile(child, FixedProfile::AppServerTrial)
    }

    fn adopt_with_profile(
        mut child: Child,
        profile: FixedProfile,
    ) -> Result<Self, AdoptionFailure> {
        let (pidfd, state) = match child.try_wait() {
            Ok(Some(status)) => {
                let exit = if let Some(code) = status.code() {
                    DirectChildExit::Exited(code)
                } else if let Some(signal) = status.signal() {
                    DirectChildExit::Signaled(signal)
                } else {
                    return Err(AdoptionFailure {
                        reason: ChildError::UnexpectedWaitStatus,
                        child,
                    });
                };
                (None, DirectChildState::Reaped(exit))
            }
            Ok(None) => match pidfd_for(&child) {
                Ok(fd) => (Some(fd), DirectChildState::Running),
                Err(reason) => return Err(AdoptionFailure { reason, child }),
            },
            Err(error) => {
                return Err(AdoptionFailure {
                    reason: error.into(),
                    child,
                })
            }
        };
        Ok(Self {
            child,
            profile,
            pidfd,
            state,
            stop_deadline: None,
            signal_sent: false,
            pipes_taken: false,
            pipe_contract: None,
        })
    }

    pub fn state(&self) -> DirectChildState {
        self.state
    }

    /// Verify the actual retained direct child's five namespace identities
    /// against the verified PID-1 supervisor. Exclusive parent/waiter
    /// ownership prevents numeric PID reuse until our own wait; recheck
    /// liveness after reading kernel procfs. This is point-in-time only.
    /// Failure retains ownership; the trusted supervisor must fail closed.
    pub fn verify_namespace_membership(
        &mut self,
        scope: &SupervisorScope,
    ) -> Result<(), ChildError> {
        if self.stop_deadline.is_some()
            || self.observe()? != DirectChildState::Running
            || self.pidfd.is_none()
        {
            return Err(ChildError::Namespace(NamespaceError::ChildNotRunning));
        }
        let observation = scope.observe_owned_pid(self.child.id());
        if self.observe()? != DirectChildState::Running {
            return Err(ChildError::Namespace(NamespaceError::ChildNotRunning));
        }
        observation.map_err(ChildError::Namespace)
    }

    /// Check the fixed credential/resource profile of the owned live child
    /// within a verified supervisor scope. Failure retains ownership.
    /// Does not authorize execution or certify later resource consumption.
    pub fn verify_fixed_profile(&mut self, scope: &SupervisorScope) -> Result<(), ChildError> {
        self.verify_namespace_membership(scope)?;
        let result = child_profile::observe_owned_pid(self.child.id(), self.profile);
        self.verify_namespace_membership(scope)?;
        result.map_err(ChildError::Profile)
    }

    /// Verify that the actual live owned child has exactly the three
    /// matching anonymous stdio pipes, bound to this owner's still-open
    /// transport. Require the fixed credential and namespace profile both
    /// before and after observation. Failure retains ownership. This is a
    /// preflight observation, not an enforcement mechanism or launch token.
    pub fn verify_stdio_boundary(
        &mut self,
        scope: &SupervisorScope,
        transport: &StdioTransport,
    ) -> Result<(), ChildError> {
        self.verify_fixed_profile(scope)?;
        let expected = self.pipe_contract.ok_or(ChildError::FdBoundary(
            FdBoundaryError::TransportUnavailable,
        ))?;
        let actual = transport.pipe_contract().map_err(ChildError::FdBoundary)?;
        if actual != expected {
            return Err(ChildError::FdBoundary(FdBoundaryError::WrongTransport));
        }
        let result = fd_boundary::observe_owned_pid(self.child.id(), expected);
        self.verify_fixed_profile(scope)?;
        result.map_err(ChildError::FdBoundary)
    }

    /// Verify the retained standard pipe identities after a fixed executable
    /// has started. The strict pre-exec boundary check has already rejected
    /// inherited extras; this accepts runtime descriptors opened by the
    /// App Server itself while retaining 0/1/2 pipe identity and direction.
    pub fn verify_bound_stdio_pipes(
        &mut self,
        scope: &SupervisorScope,
        transport: &StdioTransport,
    ) -> Result<(), ChildError> {
        self.verify_fixed_profile(scope)?;
        let expected = self.pipe_contract.ok_or(ChildError::FdBoundary(
            FdBoundaryError::TransportUnavailable,
        ))?;
        let actual = transport.pipe_contract().map_err(ChildError::FdBoundary)?;
        if actual != expected {
            return Err(ChildError::FdBoundary(FdBoundaryError::WrongTransport));
        }
        let result = fd_boundary::observe_owned_standard_pipes(self.child.id(), expected);
        self.verify_fixed_profile(scope)?;
        result.map_err(ChildError::FdBoundary)
    }

    /// Verify the live owned child's actual root and working directory.
    /// Fixed scope and credential profile are observed before and after;
    /// failure retains ownership. This is not a complete sandbox proof.
    pub fn verify_filesystem_scope(
        &mut self,
        scope: &SupervisorScope,
        root: &RootScope,
    ) -> Result<(), ChildError> {
        self.verify_fixed_profile(scope)?;
        let result = root.observe_owned_pid(scope, self.child.id());
        self.verify_fixed_profile(scope)?;
        result.map_err(ChildError::RootScope)
    }

    /// Check the fixed synthetic mount topology for the owned live child.
    /// Not a production mount policy or continuous isolation enforcement.
    pub fn verify_synthetic_mount_allowlist(
        &mut self,
        scope: &SupervisorScope,
        root: &RootScope,
        mounts: &SyntheticMountAllowlist,
    ) -> Result<(), ChildError> {
        self.verify_filesystem_scope(scope, root)?;
        let result = mounts.observe_owned_pid(scope, root, self.child.id());
        self.verify_filesystem_scope(scope, root)?;
        result.map_err(ChildError::MountAllowlist)
    }

    /// Observe the live child's kernel executable identity against the
    /// retained digest-verified file in the fixed frozen synthetic root.
    /// No arbitrary path, PID, spawn capability or authorization token is
    /// accepted. The trusted host must keep the fixture quiescent.
    pub fn verify_frozen_synthetic_executable(
        &mut self,
        scope: &SupervisorScope,
        root: &RootScope,
        mounts: &SyntheticMountAllowlist,
        verified_file: &File,
    ) -> Result<(), ChildError> {
        if !mounts.is_frozen_root() {
            return Err(ChildError::ExecutableIdentity(
                ExecutableIdentityError::NotFrozenRoot,
            ));
        }
        self.verify_synthetic_mount_allowlist(scope, root, mounts)?;
        let result = executable::observe_owned_pid(self.child.id(), verified_file);
        self.verify_synthetic_mount_allowlist(scope, root, mounts)?;
        result.map_err(ChildError::ExecutableIdentity)
    }

    /// Check the fixed executable alias and exact startup argv/environment
    /// of the retained live child. Verify the existing scope, credentials,
    /// root/cwd, loopback and frozen mount contracts before and after.
    /// Failure retains ownership. This point-in-time observation neither
    /// launches a child nor proves FD isolation or resource reclamation.
    pub fn verify_fixed_app_server_launch(
        &mut self,
        scope: &SupervisorScope,
        root: &RootScope,
        network: &LoopbackScope,
        view: &FrozenExecutableView<'_, '_, '_>,
    ) -> Result<(), ChildError> {
        #[cfg(feature = "trusted-app-server-probe")]
        if self.profile != FixedProfile::AppServerTrial {
            return Err(ChildError::Profile(ProfileError::FixedProfileMismatch));
        }
        self.verify_filesystem_scope(scope, root)?;
        self.verify_loopback_scope(scope, network)?;
        view.recheck(scope, root)
            .map_err(ChildError::MountAllowlist)?;
        let observed = (|| {
            view.observe_owned_app_server(self.child.id())
                .map_err(ChildError::MountAllowlist)?;
            app_server_launch::observe_owned_pid(self.child.id())
                .map_err(ChildError::LaunchProfile)?;
            view.observe_owned_app_server(self.child.id())
                .map_err(ChildError::MountAllowlist)
        })();
        view.recheck(scope, root)
            .map_err(ChildError::MountAllowlist)?;
        self.verify_loopback_scope(scope, network)?;
        self.verify_filesystem_scope(scope, root)?;
        observed
    }

    /// Observe loopback-only topology while this actual live child is in
    /// the fixed credential and supervisor namespace profile. The scope
    /// recheck reads all kernel link/address/route tables; it is not a
    /// socket authorization or continuous network enforcement.
    pub fn verify_loopback_scope(
        &mut self,
        scope: &SupervisorScope,
        network: &LoopbackScope,
    ) -> Result<(), ChildError> {
        self.verify_fixed_profile(scope)?;
        let result = network.recheck(scope);
        self.verify_fixed_profile(scope)?;
        result.map_err(ChildError::Loopback)
    }

    /// Consume the three piped endpoints once. Failure never releases child
    /// ownership. If transport construction fails, the caller must terminate
    /// and reap the child; the pipes cannot be reattached.
    pub fn take_transport(
        &mut self,
        limits: TransportLimits,
    ) -> Result<StdioTransport, ChildError> {
        if self.pipes_taken {
            return Err(ChildError::TransportAlreadyTaken);
        }
        if self.stop_deadline.is_some() || self.observe()? != DirectChildState::Running {
            return Err(ChildError::NotRunning);
        }
        if self.child.stdin.is_none() || self.child.stdout.is_none() || self.child.stderr.is_none()
        {
            return Err(ChildError::MissingPipes);
        }
        self.pipes_taken = true;
        let stdin: OwnedFd = self
            .child
            .stdin
            .take()
            .ok_or(ChildError::MissingPipes)?
            .into();
        let stdout: OwnedFd = self
            .child
            .stdout
            .take()
            .ok_or(ChildError::MissingPipes)?
            .into();
        let stderr: OwnedFd = self
            .child
            .stderr
            .take()
            .ok_or(ChildError::MissingPipes)?
            .into();
        let transport = StdioTransport::new(stdin, stdout, stderr, limits)?;
        self.pipe_contract = Some(transport.pipe_contract().map_err(ChildError::FdBoundary)?);
        Ok(transport)
    }

    /// Bind the prepared parent half to this retained direct child only
    /// at the trusted, quiescent preflight point. No transport is returned
    /// until the fixed profile and actual child pipe identities are verified.
    /// An attempted binding consumes the half and cannot be retried on this
    /// owner. Failure retains the child for explicit stop/reap.
    pub fn take_prepared_transport(
        &mut self,
        scope: &SupervisorScope,
        prepared: PreparedParentStdio,
        limits: TransportLimits,
    ) -> Result<StdioTransport, ChildError> {
        self.bind_prepared_transport(prepared, limits, |owner| owner.verify_fixed_profile(scope))
    }

    fn bind_prepared_transport(
        &mut self,
        prepared: PreparedParentStdio,
        limits: TransportLimits,
        mut verify: impl FnMut(&mut Self) -> Result<(), ChildError>,
    ) -> Result<StdioTransport, ChildError> {
        if self.pipes_taken {
            return Err(ChildError::TransportAlreadyTaken);
        }
        self.pipes_taken = true;
        if self.stop_deadline.is_some() || self.observe()? != DirectChildState::Running {
            return Err(ChildError::NotRunning);
        }
        // A launcher with supplied stdio has no piped endpoints in Child.
        // Reject attempts to mix prepared and ordinary Child pipe ownership.
        if self.child.stdin.is_some() || self.child.stdout.is_some() || self.child.stderr.is_some()
        {
            return Err(ChildError::FdBoundary(FdBoundaryError::WrongTransport));
        }
        verify(self)?;
        let ([stdin, stdout, stderr], expected) =
            prepared.into_endpoints().map_err(ChildError::FdBoundary)?;
        let transport = StdioTransport::new(stdin, stdout, stderr, limits)?;
        if transport.pipe_contract().map_err(ChildError::FdBoundary)? != expected {
            return Err(ChildError::FdBoundary(FdBoundaryError::WrongTransport));
        }
        let observed = fd_boundary::observe_owned_pid(self.child.id(), expected);
        if self.observe()? != DirectChildState::Running {
            return Err(ChildError::NotRunning);
        }
        verify(self)?;
        observed.map_err(ChildError::FdBoundary)?;
        self.pipe_contract = Some(expected);
        Ok(transport)
    }

    #[cfg(test)]
    pub(super) fn take_prepared_transport_for_fixture(
        &mut self,
        prepared: PreparedParentStdio,
        limits: TransportLimits,
    ) -> Result<StdioTransport, ChildError> {
        // Ordinary fixed test child, not an isolated production launcher.
        self.bind_prepared_transport(prepared, limits, |_| Ok(()))
    }

    fn observe(&mut self) -> Result<DirectChildState, ChildError> {
        if matches!(
            self.state,
            DirectChildState::Reaped(_) | DirectChildState::OwnershipLost
        ) {
            return Ok(self.state);
        }
        let fd = self.pidfd.as_ref().ok_or(ChildError::OwnershipLost)?;
        // Only wait on the retained pidfd, never on a newly looked-up PID or
        // all children. This actually consumes the direct child's exit status.
        match waitid(
            WaitId::PidFd(fd.as_fd()),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG,
        ) {
            Ok(Some(status)) => {
                self.pidfd = None;
                match wait_status(status) {
                    Ok(exit) => self.state = DirectChildState::Reaped(exit),
                    Err(error) => {
                        self.state = DirectChildState::OwnershipLost;
                        return Err(error);
                    }
                }
            }
            Err(Errno::CHILD) => {
                #[cfg(feature = "trusted-app-server-probe")]
                {
                    let mut pollfds = [PollFd::new(fd, PollFlags::IN)];
                    let readiness = poll(&mut pollfds, Some(&Timespec::default()))
                        .map(|_| pollfds[0].revents());
                    eprintln!(
                        "PAP_OWNED_CHILD_WAIT=LOST pid={} pidfd_revents={readiness:?}",
                        self.child.id()
                    );
                }
                self.state = DirectChildState::OwnershipLost;
                self.pidfd = None;
            }
            Ok(None) | Err(Errno::INTR) => {
                if let Some(deadline) = self.stop_deadline {
                    if Instant::now() >= deadline {
                        self.state = DirectChildState::ReapDeadlineExceeded;
                    } else if self.signal_sent {
                        self.state = DirectChildState::StopRequested;
                    }
                }
            }
            Err(e) => return Err(e.into()),
        }
        Ok(self.state)
    }

    /// Ask the actual owned direct child to terminate using only SIGKILL via
    /// the retained pidfd. No user-selected signal or group/global PID target.
    /// First observe a natural exit so a completed process isn't rewritten
    /// as a cancellation. The one absolute cleanup budget never renews.
    pub fn request_stop(&mut self) -> Result<DirectChildState, ChildError> {
        let state = self.observe()?;
        if matches!(
            state,
            DirectChildState::Reaped(_) | DirectChildState::OwnershipLost
        ) {
            return Ok(state);
        }
        if self.stop_deadline.is_none() {
            self.stop_deadline = Some(Instant::now() + REAP_BUDGET);
        }
        if !self.signal_sent {
            let fd = self.pidfd.as_ref().ok_or(ChildError::OwnershipLost)?;
            match pidfd_send_signal(fd, Signal::KILL) {
                Ok(()) => self.signal_sent = true,
                // Already dead isn't proof of a consumed exit status.
                Err(Errno::SRCH) => return self.observe(),
                Err(e) => return Err(e.into()),
            }
        }
        self.observe()
    }

    /// Bounded poll (at most 50ms, also capped by the original stop deadline)
    /// followed by nonblocking reaping. A timeout does not discard ownership:
    /// subsequent observations may still recover a late direct-child exit.
    pub fn poll_exit(&mut self, wait: Duration) -> Result<DirectChildState, ChildError> {
        let state = self.observe()?;
        if matches!(
            state,
            DirectChildState::Reaped(_)
                | DirectChildState::OwnershipLost
                | DirectChildState::ReapDeadlineExceeded
        ) || wait.is_zero()
        {
            return Ok(state);
        }
        let mut wait = wait.min(MAX_POLL_WAIT);
        if let Some(deadline) = self.stop_deadline {
            wait = wait.min(deadline.saturating_duration_since(Instant::now()));
        }
        if wait.is_zero() {
            return self.observe();
        }
        let fd = self.pidfd.as_ref().ok_or(ChildError::OwnershipLost)?;
        let mut pollfds = [PollFd::new(fd, PollFlags::IN)];
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: wait.subsec_nanos().into(),
        };
        match poll(&mut pollfds, Some(&timeout)) {
            Ok(_) => {
                if pollfds[0]
                    .revents()
                    .intersects(PollFlags::NVAL | PollFlags::ERR)
                {
                    return Err(ChildError::PidfdUnavailable);
                }
            }
            Err(Errno::INTR) => {}
            Err(e) => return Err(e.into()),
        }
        self.observe()
    }
}

impl Drop for OwnedDirectChild {
    fn drop(&mut self) {
        if matches!(
            self.state,
            DirectChildState::Reaped(_) | DirectChildState::OwnershipLost
        ) {
            return;
        }
        // Close any untransferred pipes. Transferred transport is the
        // driver's responsibility. Never wait indefinitely in Drop.
        self.child.stdin = None;
        self.child.stdout = None;
        self.child.stderr = None;
        let _ = self.request_stop();
        let end = Instant::now() + DROP_BUDGET;
        while !matches!(
            self.state,
            DirectChildState::Reaped(_) | DirectChildState::OwnershipLost
        ) {
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            if self.poll_exit(remaining).is_err() {
                break;
            }
            if self.state == DirectChildState::ReapDeadlineExceeded {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;

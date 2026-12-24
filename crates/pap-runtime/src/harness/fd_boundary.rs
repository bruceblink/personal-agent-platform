//! Prepare fresh stdio pipes and verify the fixed boundary of a trusted direct child.
//! Never opens a caller-selected path, reads pipe payload,
//! closes another process's descriptors, spawns, or grants execution authority.
//! The trusted supervisor must quiesce the child at a controlled preflight
//! point and independently prohibit later unauthorized FD creation/transfer.
use super::namespace::{current_procfs, proc_directory, NamespaceError, SupervisorScope};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{
    fcntl_getfl, fstat, fstatfs, openat, openat2, readlinkat_raw, Dir, FileType, Mode, OFlags,
    ResolveFlags, PROC_SUPER_MAGIC,
};
use rustix::io::{fcntl_getfd, Errno, FdFlags};
use std::{
    fs::File,
    io::{self, Read},
    os::fd::{AsFd, OwnedFd},
    time::Duration,
};

const PIPEFS_MAGIC: i64 = 0x5049_5045;
const MAX_FDINFO: u64 = 4096;
const NAMES: [&str; 3] = ["0", "1", "2"];
const PARENT_ACCESS: [OFlags; 3] = [OFlags::WRONLY, OFlags::RDONLY, OFlags::RDONLY];
const CHILD_ACCESS: [OFlags; 3] = [OFlags::RDONLY, OFlags::WRONLY, OFlags::WRONLY];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FdBoundaryError {
    Namespace(NamespaceError),
    ParentPipeMismatch,
    TransportUnavailable,
    WrongTransport,
    PreflightStreamUnexpected,
    UnexpectedDescriptor,
    MissingDescriptor,
    ChildPipeMismatch(u8),
    ChildAccessMismatch(u8),
    InvalidFdinfo,
    Io(io::ErrorKind),
}
impl From<Errno> for FdBoundaryError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}
impl From<io::Error> for FdBoundaryError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}
impl From<NamespaceError> for FdBoundaryError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PipeIdentity {
    device: u64,
    inode: u64,
}

fn pipe_identity(fd: impl AsFd) -> Result<PipeIdentity, FdBoundaryError> {
    let stat = fstat(&fd)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Fifo
        || fstatfs(&fd)?.f_type as i64 != PIPEFS_MAGIC
        || stat.st_ino == 0
    {
        return Err(FdBoundaryError::ParentPipeMismatch);
    }
    Ok(PipeIdentity {
        device: stat.st_dev as u64,
        inode: stat.st_ino as u64,
    })
}

// Internal copy of the actual parent's three endpoints. No raw FD, path,
// serialized token or caller-supplied expected pipe ID is exposed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct PipeContract([PipeIdentity; 3]);

impl PipeContract {
    pub(super) fn capture(
        stdin: impl AsFd,
        stdout: impl AsFd,
        stderr: impl AsFd,
    ) -> Result<Self, FdBoundaryError> {
        let fds = [stdin.as_fd(), stdout.as_fd(), stderr.as_fd()];
        let mut ids = [PipeIdentity {
            device: 0,
            inode: 0,
        }; 3];
        for (i, fd) in fds.into_iter().enumerate() {
            if fcntl_getfl(fd)? & OFlags::ACCMODE != PARENT_ACCESS[i]
                || !fcntl_getfd(fd)?.contains(FdFlags::CLOEXEC)
            {
                return Err(FdBoundaryError::ParentPipeMismatch);
            }
            ids[i] = pipe_identity(fd)?;
        }
        if ids[0] == ids[1] || ids[0] == ids[2] || ids[1] == ids[2] {
            return Err(FdBoundaryError::ParentPipeMismatch);
        }
        Ok(Self(ids))
    }
}

/// Three newly allocated anonymous pipes; all six endpoints remain owned
/// and close-on-exec until a future reviewed launcher consumes them.
/// This preparation does not spawn, authorize, or establish post-exec FDs.
#[must_use = "retain the prepared endpoints until the trusted launch or drop them"]
pub struct PreparedStdio {
    parent: [OwnedFd; 3],
    child: [OwnedFd; 3],
    contract: PipeContract,
}

impl PreparedStdio {
    /// Only a verified, quiescent PID-1 supervisor may prepare live endpoints.
    pub fn prepare(scope: &SupervisorScope) -> Result<Self, FdBoundaryError> {
        verify_supervisor_inheritance(scope)?;
        let prepared = Self::allocate()?;
        prepared.recheck(scope)?;
        Ok(prepared)
    }

    fn allocate() -> Result<Self, FdBoundaryError> {
        use rustix::pipe::{pipe_with, PipeFlags};
        let (child_in, parent_in) = pipe_with(PipeFlags::CLOEXEC)?;
        let (parent_out, child_out) = pipe_with(PipeFlags::CLOEXEC)?;
        let (parent_err, child_err) = pipe_with(PipeFlags::CLOEXEC)?;
        let parent = [parent_in, parent_out, parent_err];
        let child = [child_in, child_out, child_err];
        let contract = PipeContract::capture(&parent[0], &parent[1], &parent[2])?;
        let prepared = Self {
            parent,
            child,
            contract,
        };
        prepared.verify_endpoints()?;
        Ok(prepared)
    }

    fn verify_endpoints(&self) -> Result<(), FdBoundaryError> {
        use std::os::fd::AsRawFd;
        if self
            .parent
            .iter()
            .chain(&self.child)
            .any(|fd| fd.as_raw_fd() <= 2)
            || PipeContract::capture(&self.parent[0], &self.parent[1], &self.parent[2])?
                != self.contract
        {
            return Err(FdBoundaryError::ParentPipeMismatch);
        }
        for (index, fd) in self.child.iter().enumerate() {
            if fcntl_getfl(fd)? & OFlags::ACCMODE != CHILD_ACCESS[index]
                || !fcntl_getfd(fd)?.contains(FdFlags::CLOEXEC)
                || pipe_identity(fd)? != self.contract.0[index]
            {
                return Err(FdBoundaryError::ChildPipeMismatch(index as u8));
            }
        }
        Ok(())
    }

    /// Consume the six prepared endpoints exactly once. The trusted launcher
    /// must install the returned child streams in stdin/stdout/stderr order,
    /// retain the parent half, and independently establish a live child at a
    /// controlled preflight point. This supplies no command or spawn authority.
    pub fn into_handoff(
        self,
        scope: &SupervisorScope,
    ) -> Result<(PreparedParentStdio, [std::process::Stdio; 3]), FdBoundaryError> {
        self.recheck(scope)?;
        self.split()
    }

    fn split(self) -> Result<(PreparedParentStdio, [std::process::Stdio; 3]), FdBoundaryError> {
        self.verify_endpoints()?;
        let Self {
            parent,
            child,
            contract,
        } = self;
        Ok((
            PreparedParentStdio { parent, contract },
            child.map(std::process::Stdio::from),
        ))
    }

    /// Point-in-time verification. No caller-supplied path, PID or pipe ID.
    pub fn recheck(&self, scope: &SupervisorScope) -> Result<(), FdBoundaryError> {
        verify_supervisor_inheritance(scope)?;
        self.verify_endpoints()?;
        verify_supervisor_inheritance(scope)
    }
}

/// Opaque, single-use parent half of a verified prepared handoff. Callers
/// cannot substitute raw descriptors or manufacture expected pipe identities.
#[must_use = "bind to the verified direct child or drop the parent endpoints"]
pub struct PreparedParentStdio {
    parent: [OwnedFd; 3],
    contract: PipeContract,
}

impl PreparedParentStdio {
    /// Observe only stdout readability at the trusted preflight point.
    /// No bytes, raw descriptor or process authority are returned. Reject
    /// early stderr activity and closed/error streams before binding.
    /// Each kernel wait is capped at 50ms; callers own the overall deadline.
    pub fn poll_stdout_ready(
        &self,
        scope: &SupervisorScope,
        wait: Duration,
    ) -> Result<bool, FdBoundaryError> {
        verify_supervisor_inheritance(scope)?;
        let ready = self.poll_stdout_inner(wait)?;
        verify_supervisor_inheritance(scope)?;
        Ok(ready)
    }

    fn poll_stdout_inner(&self, wait: Duration) -> Result<bool, FdBoundaryError> {
        self.recheck_endpoints()?;
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: wait.min(Duration::from_millis(50)).subsec_nanos().into(),
        };
        let mut fds = [
            PollFd::new(&self.parent[1], PollFlags::IN),
            PollFd::new(&self.parent[2], PollFlags::IN),
        ];
        match poll(&mut fds, Some(&timeout)) {
            Ok(_) => {}
            Err(Errno::INTR) => return Ok(false),
            Err(error) => return Err(error.into()),
        }
        let stdout = fds[0].revents();
        let stderr = fds[1].revents();
        if !stderr.is_empty()
            || stdout.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)
        {
            return Err(FdBoundaryError::PreflightStreamUnexpected);
        }
        self.recheck_endpoints()?;
        Ok(stdout.contains(PollFlags::IN))
    }

    pub(super) fn recheck_endpoints(&self) -> Result<(), FdBoundaryError> {
        if PipeContract::capture(&self.parent[0], &self.parent[1], &self.parent[2])?
            != self.contract
        {
            return Err(FdBoundaryError::ParentPipeMismatch);
        }
        Ok(())
    }

    pub(super) fn into_endpoints(self) -> Result<([OwnedFd; 3], PipeContract), FdBoundaryError> {
        self.recheck_endpoints()?;
        let Self { parent, contract } = self;
        Ok((parent, contract))
    }
}

fn verify_names(directory: &OwnedFd) -> Result<(), FdBoundaryError> {
    let mut seen = [false; 3];
    // Fail at the first unexpected entry. No unbounded listing or allocation.
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let name = entry.file_name().to_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        let Some(i) = NAMES.iter().position(|x| x.as_bytes() == name) else {
            return Err(FdBoundaryError::UnexpectedDescriptor);
        };
        if seen[i] {
            return Err(FdBoundaryError::UnexpectedDescriptor);
        }
        seen[i] = true;
    }
    if !seen.into_iter().all(|x| x) {
        return Err(FdBoundaryError::MissingDescriptor);
    }
    Ok(())
}

fn flags_from_fdinfo(record: &str) -> Result<OFlags, FdBoundaryError> {
    let mut flags = None;
    for line in record.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key != "flags" {
            continue;
        }
        let value = value.trim();
        if value.is_empty() || value.len() > 16 || !value.bytes().all(|b| matches!(b, b'0'..=b'7'))
        {
            return Err(FdBoundaryError::InvalidFdinfo);
        }
        let raw = u32::from_str_radix(value, 8).map_err(|_| FdBoundaryError::InvalidFdinfo)?;
        if flags.replace(OFlags::from_bits_retain(raw)).is_some() {
            return Err(FdBoundaryError::InvalidFdinfo);
        }
    }
    flags.ok_or(FdBoundaryError::InvalidFdinfo)
}

fn read_flags(info: &OwnedFd, name: &str) -> Result<OFlags, FdBoundaryError> {
    let fd = openat2(
        info,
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
        return Err(FdBoundaryError::InvalidFdinfo);
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(MAX_FDINFO + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FDINFO {
        return Err(FdBoundaryError::InvalidFdinfo);
    }
    flags_from_fdinfo(std::str::from_utf8(&bytes).map_err(|_| FdBoundaryError::InvalidFdinfo)?)
}

/// The single-threaded supervisor must keep the FD table stable from this
/// check to spawn and replace all three standard streams with fresh pipes.
/// This does not establish the child's post-exec pipe identities.
pub fn verify_supervisor_inheritance(scope: &SupervisorScope) -> Result<(), FdBoundaryError> {
    scope.recheck()?;
    verify_current_inheritable_fds()?;
    scope.recheck()?;
    Ok(())
}

pub(super) fn verify_current_inheritable_fds() -> Result<(), FdBoundaryError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &std::process::id().to_string())?;
    reject_inheritable_fds(&process)
}

fn reject_inheritable_fds(process: &OwnedFd) -> Result<(), FdBoundaryError> {
    let directory = proc_directory(process, "fd")?;
    let info = proc_directory(process, "fdinfo")?;
    for entry in Dir::read_from(&directory)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .to_str()
            .map_err(|_| FdBoundaryError::InvalidFdinfo)?;
        if matches!(name, "." | "..") || NAMES.contains(&name) {
            continue;
        }
        // Read kernel flags only. Never follow a descriptor to its payload.
        if !read_flags(&info, name)?.contains(OFlags::CLOEXEC) {
            return Err(FdBoundaryError::UnexpectedDescriptor);
        }
    }
    Ok(())
}

fn verify_pipe(
    directory: &OwnedFd,
    info: &OwnedFd,
    index: usize,
    expected: PipeIdentity,
) -> Result<(), FdBoundaryError> {
    let name = NAMES[index];
    // Intentional fixed procfs magic-link follow using O_PATH only. Never
    // open a child's arbitrary descriptor for content I/O.
    let fd = openat(
        directory,
        name,
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let actual = pipe_identity(&fd).map_err(|_| FdBoundaryError::ChildPipeMismatch(index as u8))?;
    let mut buffer = [0u8; 80];
    let n = readlinkat_raw(directory, name, &mut buffer[..])?;
    if actual != expected || &buffer[..n] != format!("pipe:[{}]", expected.inode).as_bytes() {
        return Err(FdBoundaryError::ChildPipeMismatch(index as u8));
    }
    let flags = read_flags(info, name)?;
    if flags.contains(OFlags::PATH) || flags & OFlags::ACCMODE != CHILD_ACCESS[index] {
        return Err(FdBoundaryError::ChildAccessMismatch(index as u8));
    }
    Ok(())
}

pub(super) fn observe_owned_pid(pid: u32, contract: PipeContract) -> Result<(), FdBoundaryError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    let directory = proc_directory(&process, "fd")?;
    let info = proc_directory(&process, "fdinfo")?;
    // The trusted host guarantees an exclusive live child at a controlled
    // preflight point. Double observation detects changes but cannot make
    // procfs an atomic snapshot of a hostile, concurrently mutating child.
    for _ in 0..2 {
        verify_names(&directory)?;
        for (i, identity) in contract.0.into_iter().enumerate() {
            verify_pipe(&directory, &info, i, identity)?;
        }
    }
    verify_names(&directory)
}

/// Verify only the fixed 0/1/2 pipe identities after exec. The strict
/// pre-exec observation above rejects inherited extras; an App Server may
/// open its own runtime descriptors after it starts.
pub(super) fn observe_owned_standard_pipes(
    pid: u32,
    contract: PipeContract,
) -> Result<(), FdBoundaryError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    let directory = proc_directory(&process, "fd")?;
    let info = proc_directory(&process, "fdinfo")?;
    for _ in 0..2 {
        for (index, identity) in contract.0.into_iter().enumerate() {
            verify_pipe(&directory, &info, index, identity)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;

//! Linux-only nonblocking pipe transport for the fixed protocol driver.
//!
//! This accepts exclusively owned FIFO endpoints from a trusted host. It
//! neither spawns a child nor verifies isolation, identity, or reclamation.
//! There is deliberately no host-execution fallback or model-facing send API.
//! The caller must own the process and use only fixed codec-generated writes.
use super::fd_boundary::{FdBoundaryError, PipeContract};
use super::{DecodeLimits, IncomingFrame, JsonlDecoder, ProtocolError, MAX_FRAME_BYTES};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, fstat, FileType, OFlags};
use rustix::io::{fcntl_getfd, fcntl_setfd, Errno, FdFlags};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

pub const MAX_PENDING_INPUT_BYTES: usize = 256 * 1024;
pub const MAX_PENDING_INPUT_FRAMES: usize = 64;
pub const MAX_TOTAL_INPUT_BYTES: usize = 512 * 1024;
pub const MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_STDERR_BYTES: usize = 1024 * 1024;
pub const MAX_SESSION_WAIT: Duration = Duration::from_secs(120);
pub const MAX_POLL_WAIT: Duration = Duration::from_millis(50);
const DEFAULT_STDOUT_BYTES: usize = 4 * 1024 * 1024;
const CHUNK: usize = 16 * 1024;
#[cfg(feature = "trusted-app-server-probe")]
const TRUSTED_PROBE_STDERR_CAPTURE_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct TransportLimits {
    pub decode: DecodeLimits,
    pub pending_bytes: usize,
    pub pending_frames: usize,
    pub total_input_bytes: usize,
    pub stdout_bytes: usize,
    pub stderr_bytes: usize,
    pub wall_time: Duration,
}

impl Default for TransportLimits {
    fn default() -> Self {
        Self {
            decode: DecodeLimits::default(),
            pending_bytes: MAX_PENDING_INPUT_BYTES,
            pending_frames: MAX_PENDING_INPUT_FRAMES,
            total_input_bytes: MAX_TOTAL_INPUT_BYTES,
            stdout_bytes: DEFAULT_STDOUT_BYTES,
            stderr_bytes: MAX_STDERR_BYTES,
            wall_time: MAX_SESSION_WAIT,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportError {
    InvalidLimits,
    InvalidPipe,
    InvalidFrame,
    QueueFull,
    InputLimit,
    StdoutLimit,
    StderrLimit,
    PendingInput,
    InputClosed,
    UnexpectedOutputEof,
    Drained,
    DeadlineExceeded,
    Closed,
    Io(io::ErrorKind),
    Protocol(ProtocolError),
}

impl From<io::Error> for TransportError {
    fn from(value: io::Error) -> Self {
        Self::Io(value.kind())
    }
}

impl From<Errno> for TransportError {
    fn from(value: Errno) -> Self {
        Self::from(io::Error::from_raw_os_error(value.raw_os_error()))
    }
}

impl From<ProtocolError> for TransportError {
    fn from(value: ProtocolError) -> Self {
        Self::Protocol(value)
    }
}

fn owned_pipe(fd: OwnedFd, access: OFlags) -> Result<File, TransportError> {
    let flags = fcntl_getfl(&fd)?;
    if FileType::from_raw_mode(fstat(&fd)?.st_mode) != FileType::Fifo
        || flags & OFlags::ACCMODE != access
    {
        return Err(TransportError::InvalidPipe);
    }
    fcntl_setfl(&fd, flags | OFlags::NONBLOCK)?;
    fcntl_setfd(&fd, fcntl_getfd(&fd)? | FdFlags::CLOEXEC)?;
    Ok(File::from(fd))
}

struct Pending {
    data: Box<[u8]>,
    offset: usize,
}

#[derive(Default)]
pub struct PollBatch {
    pub frames: Vec<IncomingFrame>,
    /// EOF is only transport evidence, not child exit or resource reclamation.
    pub stdout_eof: bool,
    pub stderr_eof: bool,
    pub written: usize,
}

pub struct StdioTransport {
    stdin: Option<File>,
    stdout: Option<File>,
    stderr: Option<File>,
    decoder: JsonlDecoder,
    pending: VecDeque<Pending>,
    /// Counts entire retained allocations, even partially written frames.
    pending_bytes: usize,
    accepted_input: usize,
    stdout_bytes: usize,
    stderr_bytes: usize,
    #[cfg(feature = "trusted-app-server-probe")]
    trusted_probe_stderr: Vec<u8>,
    limits: TransportLimits,
    deadline: Instant,
    failed: bool,
}

impl StdioTransport {
    /// Ownership of all three endpoints transfers on entry, including failure.
    /// The caller must not retain aliases or change their file status flags.
    pub fn new(
        stdin: OwnedFd,
        stdout: OwnedFd,
        stderr: OwnedFd,
        limits: TransportLimits,
    ) -> Result<Self, TransportError> {
        if !(1..=MAX_PENDING_INPUT_BYTES).contains(&limits.pending_bytes)
            || !(1..=MAX_PENDING_INPUT_FRAMES).contains(&limits.pending_frames)
            || !(1..=MAX_TOTAL_INPUT_BYTES).contains(&limits.total_input_bytes)
            || limits.pending_bytes > limits.total_input_bytes
            || limits.stdout_bytes == 0
            || limits.stdout_bytes > MAX_STDOUT_BYTES
            || limits.stderr_bytes > MAX_STDERR_BYTES
            || limits.wall_time.is_zero()
            || limits.wall_time > MAX_SESSION_WAIT
        {
            return Err(TransportError::InvalidLimits);
        }
        // Reject accidental reuse of a pipe for two of the three streams.
        // This detects aliases of the same Linux FIFO, not all host aliases.
        let input_stat = fstat(&stdin)?;
        let output_stat = fstat(&stdout)?;
        let error_stat = fstat(&stderr)?;
        let identity = |stat: rustix::fs::Stat| (stat.st_dev, stat.st_ino);
        let ids = [
            identity(input_stat),
            identity(output_stat),
            identity(error_stat),
        ];
        if ids[0] == ids[1] || ids[0] == ids[2] || ids[1] == ids[2] {
            return Err(TransportError::InvalidPipe);
        }
        let deadline = Instant::now()
            .checked_add(limits.wall_time)
            .ok_or(TransportError::InvalidLimits)?;
        Ok(Self {
            decoder: JsonlDecoder::new(limits.decode)?,
            stdin: Some(owned_pipe(stdin, OFlags::WRONLY)?),
            stdout: Some(owned_pipe(stdout, OFlags::RDONLY)?),
            stderr: Some(owned_pipe(stderr, OFlags::RDONLY)?),
            pending: VecDeque::new(),
            pending_bytes: 0,
            accepted_input: 0,
            stdout_bytes: 0,
            stderr_bytes: 0,
            #[cfg(feature = "trusted-app-server-probe")]
            trusted_probe_stderr: Vec::new(),
            limits,
            deadline,
            failed: false,
        })
    }

    pub(super) fn pipe_contract(&self) -> Result<PipeContract, FdBoundaryError> {
        if self.failed {
            return Err(FdBoundaryError::TransportUnavailable);
        }
        PipeContract::capture(
            self.stdin
                .as_ref()
                .ok_or(FdBoundaryError::TransportUnavailable)?,
            self.stdout
                .as_ref()
                .ok_or(FdBoundaryError::TransportUnavailable)?,
            self.stderr
                .as_ref()
                .ok_or(FdBoundaryError::TransportUnavailable)?,
        )
    }

    fn abort(&mut self) {
        self.failed = true;
        self.stdin = None;
        self.stdout = None;
        self.stderr = None;
        self.pending.clear();
        self.pending_bytes = 0;
    }

    fn remaining(&mut self) -> Result<Duration, TransportError> {
        if self.failed {
            return Err(TransportError::Closed);
        }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.abort();
            return Err(TransportError::DeadlineExceeded);
        }
        Ok(remaining)
    }

    /// Bounded queue for one fixed codec-generated JSONL frame at a time.
    /// QueueFull is backpressure (no bytes accepted); a cumulative quota
    /// violation closes the transport and discards the queue.
    pub fn enqueue(&mut self, frame: Vec<u8>) -> Result<(), TransportError> {
        self.remaining()?;
        if self.stdin.is_none() {
            return Err(TransportError::InputClosed);
        }
        if frame.len() < 2
            || frame.len() > MAX_FRAME_BYTES + 1
            || frame.len() > self.limits.pending_bytes
            || frame.last() != Some(&b'\n')
            || frame[..frame.len() - 1].contains(&b'\n')
        {
            return Err(TransportError::InvalidFrame);
        }
        let Some(total) = self
            .accepted_input
            .checked_add(frame.len())
            .filter(|n| *n <= self.limits.total_input_bytes)
        else {
            self.abort();
            return Err(TransportError::InputLimit);
        };
        if self.pending.len() >= self.limits.pending_frames
            || self.pending_bytes + frame.len() > self.limits.pending_bytes
        {
            return Err(TransportError::QueueFull);
        }
        self.pending_bytes += frame.len();
        self.accepted_input = total;
        self.pending.push_back(Pending {
            data: frame.into_boxed_slice(),
            offset: 0,
        });
        Ok(())
    }

    pub fn pending_bytes(&self) -> usize {
        self.pending_bytes
    }

    pub fn accepted_input_bytes(&self) -> usize {
        self.accepted_input
    }

    /// Cumulative child stdout bytes accepted by this transport. A rejected
    /// over-budget read is not counted or passed to the protocol decoder.
    pub fn stdout_bytes(&self) -> usize {
        self.stdout_bytes
    }

    pub fn stderr_bytes(&self) -> usize {
        self.stderr_bytes
    }

    #[cfg(feature = "trusted-app-server-probe")]
    pub(crate) fn trusted_probe_stderr(&self) -> &[u8] {
        &self.trusted_probe_stderr
    }

    #[cfg(feature = "trusted-app-server-probe")]
    #[doc(hidden)]
    pub fn trusted_probe_invalid_stdout_frame_preview(&self) -> Option<&[u8]> {
        self.decoder.trusted_probe_invalid_frame_preview()
    }

    /// Both output endpoints are closed, and there are no pending writes.
    /// This is still not proof that the child process has exited.
    pub fn is_drained(&self) -> bool {
        !self.failed && self.stdout.is_none() && self.stderr.is_none() && self.pending.is_empty()
    }

    /// Deliver EOF only once all accepted input has been sent.
    pub fn close_input(&mut self) -> Result<(), TransportError> {
        self.remaining()?;
        if !self.pending.is_empty() {
            return Err(TransportError::PendingInput);
        }
        self.stdin = None;
        Ok(())
    }

    /// Poll and perform at most one bounded read per stream and one bounded
    /// write. Read stdout and stderr concurrently with pending stdin writes.
    /// A partial JSON line stays in the single session decoder. No raw stderr
    /// is retained or exposed. EINTR/WouldBlock yield to the caller.
    ///
    /// Deadline is an absolute monotonic session budget, never reset by
    /// traffic. Any failure drops the endpoints and no frames from that
    /// batch are returned. The caller still owns process cleanup.
    pub fn pump(&mut self) -> Result<PollBatch, TransportError> {
        if self.is_drained() {
            return Err(TransportError::Drained);
        }
        self.remaining()?;
        let result = self.pump_inner();
        match result {
            Ok(batch) => {
                self.remaining()?;
                Ok(batch)
            }
            Err(err) => {
                self.abort();
                Err(err)
            }
        }
    }

    fn pump_inner(&mut self) -> Result<PollBatch, TransportError> {
        let wait = self.remaining()?.min(MAX_POLL_WAIT);
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: wait.subsec_nanos().into(),
        };
        let ready = {
            let mut fds = Vec::with_capacity(3);
            let mut indices = [None; 3];
            for (i, (fd, interest)) in [
                (self.stdout.as_ref(), PollFlags::IN),
                (self.stderr.as_ref(), PollFlags::IN),
                (
                    self.stdin.as_ref().filter(|_| !self.pending.is_empty()),
                    PollFlags::OUT,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(fd) = fd {
                    indices[i] = Some(fds.len());
                    fds.push(PollFd::new(fd, interest));
                }
            }
            if fds.is_empty() {
                return Err(TransportError::Drained);
            }
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) => {}
                Err(Errno::INTR) => return Ok(PollBatch::default()),
                Err(err) => return Err(err.into()),
            }
            indices.map(|index| index.map_or(PollFlags::empty(), |i| fds[i].revents()))
        };
        self.remaining()?;
        if ready.iter().any(|flags| flags.contains(PollFlags::NVAL)) {
            return Err(TransportError::InvalidPipe);
        }

        let mut batch = PollBatch::default();
        let mut buffer = [0; CHUNK];
        if ready[0].intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            let fd = self.stdout.as_mut().ok_or(TransportError::Closed)?;
            match fd.read(&mut buffer) {
                Ok(0) => {
                    self.decoder.finish()?;
                    // Never send more requests after losing the reply channel.
                    if !self.pending.is_empty() {
                        return Err(TransportError::UnexpectedOutputEof);
                    }
                    self.stdin = None;
                    self.stdout = None;
                    batch.stdout_eof = true;
                }
                Ok(n) => {
                    self.stdout_bytes = self
                        .stdout_bytes
                        .checked_add(n)
                        .filter(|bytes| *bytes <= self.limits.stdout_bytes)
                        .ok_or(TransportError::StdoutLimit)?;
                    batch.frames = self.decoder.feed(&buffer[..n])?;
                }
                Err(err) if retryable(&err) => {}
                Err(err) => return Err(err.into()),
            }
        }
        if ready[1].intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            let fd = self.stderr.as_mut().ok_or(TransportError::Closed)?;
            match fd.read(&mut buffer) {
                Ok(0) => {
                    self.stderr = None;
                    batch.stderr_eof = true;
                }
                Ok(n) => {
                    self.stderr_bytes = self
                        .stderr_bytes
                        .checked_add(n)
                        .filter(|n| *n <= self.limits.stderr_bytes)
                        .ok_or(TransportError::StderrLimit)?;
                    #[cfg(feature = "trusted-app-server-probe")]
                    {
                        let remaining = TRUSTED_PROBE_STDERR_CAPTURE_BYTES
                            .saturating_sub(self.trusted_probe_stderr.len());
                        self.trusted_probe_stderr
                            .extend_from_slice(&buffer[..n.min(remaining)]);
                    }
                }
                Err(err) if retryable(&err) => {}
                Err(err) => return Err(err.into()),
            }
        }
        self.remaining()?;
        if self.stdin.is_some() && ready[2].intersects(PollFlags::ERR | PollFlags::HUP) {
            return Err(TransportError::InputClosed);
        }
        if self.stdin.is_some() && ready[2].contains(PollFlags::OUT) {
            let fd = self.stdin.as_mut().ok_or(TransportError::InputClosed)?;
            let p = self.pending.front_mut().ok_or(TransportError::Closed)?;
            let end = (p.offset + CHUNK).min(p.data.len());
            match fd.write(&p.data[p.offset..end]) {
                Ok(0) => return Err(TransportError::Io(io::ErrorKind::WriteZero)),
                Ok(n) => {
                    p.offset += n;
                    batch.written = n;
                    if p.offset == p.data.len() {
                        self.pending_bytes -= p.data.len();
                        self.pending.pop_front();
                    }
                }
                Err(err) if retryable(&err) => {}
                Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {
                    return Err(TransportError::InputClosed);
                }
                Err(err) => return Err(err.into()),
            }
        }
        Ok(batch)
    }
}

fn retryable(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

#[cfg(test)]
mod tests;

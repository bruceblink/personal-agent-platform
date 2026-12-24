//! Linux namespace identity observations for a trusted launcher.
//!
//! This module does not create namespaces, mount, spawn, change credentials,
//! grant execution authority, or prove complete sandbox/namespace reclamation.
//! A trusted host must supply its real pre-transition baseline, maintain
//! exclusive control of the filesystem and namespace and prevent the observed
//! child from changing its scope. Observations are point-in-time, not a
//! continuous isolation monitor. A baseline record from a model, arbitrary
//! caller, or untrusted file is not valid launch authority.
#[cfg(feature = "trusted-app-server-probe")]
use rustix::fs::Dir;
use rustix::fs::{
    fstat, fstatfs, open, openat, openat2, readlinkat_raw, FileType, Mode, OFlags, ResolveFlags,
    PROC_SUPER_MAGIC,
};
use rustix::io::Errno;
use rustix::process::{getpid, getppid};
use std::io;
use std::os::fd::{AsFd, OwnedFd};

const KINDS: [&str; 5] = ["pid", "mnt", "net", "ipc", "uts"];
const RECORD_PREFIX: &str = "pap-ns-v1";
const MAX_RECORD_BYTES: usize = 256;
const NSFS_MAGIC: i64 = 0x6e73_6673;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamespaceError {
    InvalidBaseline,
    InvalidProcfs,
    InvalidNamespace,
    ChildPidNamespaceMismatch,
    NotSupervisorPid1,
    NotDirectSupervisorChild,
    SharedNamespace(&'static str),
    ScopeChanged,
    ChildScopeMismatch,
    ChildNotRunning,
    #[cfg(feature = "trusted-app-server-probe")]
    OtherProcessPresent,
    #[cfg(feature = "trusted-app-server-probe")]
    SupervisorPid1Missing,
    Io(io::ErrorKind),
}

impl From<Errno> for NamespaceError {
    fn from(value: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(value.raw_os_error()).kind())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
}

/// Kernel device/inode observations of the five fixed namespace kinds.
/// Equality alone is not evidence of a private filesystem, network policy,
/// dropped privileges or execution authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NamespaceSnapshot([Identity; KINDS.len()]);

pub(super) fn proc_directory(parent: impl AsFd, name: &str) -> Result<OwnedFd, NamespaceError> {
    let fd = openat2(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS,
    )?;
    if fstatfs(&fd)?.f_type != PROC_SUPER_MAGIC {
        return Err(NamespaceError::InvalidProcfs);
    }
    Ok(fd)
}

/// Never accept a caller path or a procfs view rooted in a different PID
/// namespace. Check the kernel-generated self link against getpid.
pub(super) fn current_procfs() -> Result<OwnedFd, NamespaceError> {
    let fd = open(
        "/proc",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    if fstatfs(&fd)?.f_type != PROC_SUPER_MAGIC {
        return Err(NamespaceError::InvalidProcfs);
    }
    let mut buf = [0_u8; 32];
    let n = readlinkat_raw(&fd, "self", &mut buf[..])?;
    let name = &buf[..n];
    let expected = getpid().as_raw_pid().to_string();
    if name != expected.as_bytes() {
        return Err(NamespaceError::InvalidProcfs);
    }
    Ok(fd)
}

fn read_namespace(
    directory: &OwnedFd,
    name: &'static str,
    kind: &'static str,
) -> Result<Identity, NamespaceError> {
    // The one deliberate magic-link follow: these are fixed namespace
    // links from the kernel procfs namespace directory. Never follow a
    // caller-supplied name or arbitrary filesystem link.
    let fd = openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    if fstatfs(&fd)?.f_type as i64 != NSFS_MAGIC {
        return Err(NamespaceError::InvalidNamespace);
    }
    let s = fstat(&fd)?;
    if FileType::from_raw_mode(s.st_mode) != FileType::RegularFile || s.st_ino == 0 {
        return Err(NamespaceError::InvalidNamespace);
    }
    let identity = Identity {
        device: s.st_dev as u64,
        inode: s.st_ino as u64,
    };
    // Check kind + inode via the kernel link rather than accepting an
    // arbitrary nsfs object of a different kind.
    let mut buf = [0_u8; 80];
    let n = readlinkat_raw(directory, name, &mut buf[..])?;
    let link = &buf[..n];
    if link != format!("{kind}:[{}]", identity.inode).as_bytes() {
        return Err(NamespaceError::InvalidNamespace);
    }
    Ok(identity)
}

fn read_process(proc: &OwnedFd, pid: u32) -> Result<NamespaceSnapshot, NamespaceError> {
    let process = proc_directory(proc, &pid.to_string())?;
    let ns = proc_directory(&process, "ns")?;
    let mut values = [Identity {
        device: 0,
        inode: 0,
    }; KINDS.len()];
    for (index, kind) in KINDS.iter().enumerate() {
        values[index] = read_namespace(&ns, kind, kind)?;
    }
    // No pending different PID namespace for subsequently spawned children.
    if read_namespace(&ns, "pid_for_children", "pid")? != values[0] {
        return Err(NamespaceError::ChildPidNamespaceMismatch);
    }
    Ok(NamespaceSnapshot(values))
}

impl NamespaceSnapshot {
    pub fn capture_current() -> Result<Self, NamespaceError> {
        read_process(&current_procfs()?, std::process::id())
    }

    /// Fixed-size handoff record for the trusted launcher or CI. Its
    /// provenance is a host contract, not authenticated by this serialization.
    pub fn to_handoff_record(self) -> String {
        let mut record = RECORD_PREFIX.to_owned();
        for identity in self.0 {
            record.push_str(&format!(" {}:{}", identity.device, identity.inode));
        }
        record
    }

    /// Only decode the actual pre-transition record from a trusted host.
    /// This is never a model-facing or authorization input.
    pub fn from_trusted_handoff(record: &str) -> Result<Self, NamespaceError> {
        if record.len() > MAX_RECORD_BYTES {
            return Err(NamespaceError::InvalidBaseline);
        }
        let mut parts = record.split(' ');
        if parts.next() != Some(RECORD_PREFIX) {
            return Err(NamespaceError::InvalidBaseline);
        }
        let mut values = [Identity {
            device: 0,
            inode: 0,
        }; KINDS.len()];
        for value in &mut values {
            let (dev, ino) = parts
                .next()
                .and_then(|p| p.split_once(':'))
                .ok_or(NamespaceError::InvalidBaseline)?;
            fn canonical(s: &str) -> Option<u64> {
                if s.is_empty()
                    || !s.bytes().all(|b| b.is_ascii_digit())
                    || (s.len() > 1 && s.starts_with('0'))
                {
                    return None;
                }
                s.parse().ok()
            }
            *value = Identity {
                device: canonical(dev).ok_or(NamespaceError::InvalidBaseline)?,
                inode: canonical(ino)
                    .filter(|ino| *ino != 0)
                    .ok_or(NamespaceError::InvalidBaseline)?,
            };
        }
        if parts.next().is_some() {
            return Err(NamespaceError::InvalidBaseline);
        }
        Ok(Self(values))
    }

    fn require_distinct(self, baseline: Self) -> Result<(), NamespaceError> {
        for (index, name) in KINDS.iter().enumerate() {
            if self.0[index] == baseline.0[index] {
                return Err(NamespaceError::SharedNamespace(name));
            }
        }
        Ok(())
    }
}

/// Observation of the current PID-1 supervisor relative to its trusted
/// outer namespace baseline. Private fields; no path/PID/launch capability.
/// It proves the observed namespace identities differ, not their contents,
/// absence of inherited FDs, network connectivity, privilege or cleanup.
pub struct SupervisorScope {
    baseline: NamespaceSnapshot,
    current: NamespaceSnapshot,
}

fn require_pid1() -> Result<(), NamespaceError> {
    if getpid().as_raw_pid() != 1 || getppid().is_some() {
        return Err(NamespaceError::NotSupervisorPid1);
    }
    Ok(())
}

impl SupervisorScope {
    pub fn verify_current(baseline: NamespaceSnapshot) -> Result<Self, NamespaceError> {
        require_pid1()?;
        let current = NamespaceSnapshot::capture_current()?;
        current.require_distinct(baseline)?;
        Ok(Self { baseline, current })
    }

    pub fn recheck(&self) -> Result<(), NamespaceError> {
        require_pid1()?;
        let current = NamespaceSnapshot::capture_current()?;
        if current != self.current {
            return Err(NamespaceError::ScopeChanged);
        }
        current.require_distinct(self.baseline)
    }

    /// Require a point-in-time PID namespace listing to contain only this
    /// PID-1 supervisor. This feature-only acceptance observation does not
    /// terminate or reap descendants and is not continuous monitoring or
    /// `ResourcesReclaimed` evidence.
    #[cfg(feature = "trusted-app-server-probe")]
    pub fn trusted_probe_census_only_pid1(&self) -> Result<(), NamespaceError> {
        self.recheck()?;
        let proc = current_procfs()?;
        let entries = Dir::read_from(&proc)?.map(|entry| {
            entry
                .map_err(NamespaceError::from)
                .map(|entry| entry.file_name().to_bytes().to_vec())
        });
        require_only_pid1(entries)?;
        self.recheck()
    }

    // Only OwnedDirectChild's exclusive, retained-pidfd path can call this.
    // The numeric pid is internal, never a public lookup/signal interface.
    pub(super) fn observe_owned_pid(&self, pid: u32) -> Result<(), NamespaceError> {
        self.recheck()?;
        let proc = current_procfs()?;
        if read_process(&proc, pid)? != self.current {
            return Err(NamespaceError::ChildScopeMismatch);
        }
        self.recheck()
    }
}

#[cfg(feature = "trusted-app-server-probe")]
fn require_only_pid1(
    entries: impl IntoIterator<Item = Result<Vec<u8>, NamespaceError>>,
) -> Result<(), NamespaceError> {
    let mut saw_pid1 = false;
    for entry in entries {
        let name = entry?;
        let Some(pid) = parse_proc_pid_entry(&name)? else {
            continue;
        };
        match pid {
            1 if !saw_pid1 => saw_pid1 = true,
            1 => return Err(NamespaceError::InvalidProcfs),
            _ => return Err(NamespaceError::OtherProcessPresent),
        }
    }
    if saw_pid1 {
        Ok(())
    } else {
        Err(NamespaceError::SupervisorPid1Missing)
    }
}

#[cfg(feature = "trusted-app-server-probe")]
fn parse_proc_pid_entry(name: &[u8]) -> Result<Option<u32>, NamespaceError> {
    if name.is_empty() || !name.iter().all(u8::is_ascii_digit) {
        return Ok(None);
    }
    let text = std::str::from_utf8(name).map_err(|_| NamespaceError::InvalidProcfs)?;
    let pid = text
        .parse::<u32>()
        .map_err(|_| NamespaceError::InvalidProcfs)?;
    if pid == 0 || pid.to_string().as_bytes() != name {
        return Err(NamespaceError::InvalidProcfs);
    }
    Ok(Some(pid))
}

// Only the fixed synthetic child profile uses this observation. A trusted
// outer baseline remains a prerequisite, not execution authorization.
pub(super) fn verify_synthetic_child_scope(
    baseline: NamespaceSnapshot,
) -> Result<(), NamespaceError> {
    if getpid() == rustix::process::Pid::INIT || getppid() != Some(rustix::process::Pid::INIT) {
        return Err(NamespaceError::NotDirectSupervisorChild);
    }
    let proc = current_procfs()?;
    let own = read_process(&proc, getpid().as_raw_pid() as u32)?;
    own.require_distinct(baseline)?;
    if read_process(&proc, 1)? != own || getppid() != Some(rustix::process::Pid::INIT) {
        return Err(NamespaceError::ChildScopeMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

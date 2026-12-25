//! Fixed credential and per-process resource observation for the trusted
//! synthetic launcher. The separate synthetic child helper applies the
//! fixed profile to its own guarded disposable process only. No spawn,
//! arbitrary PID input, or execution authority. Point-in-time checks are
//! not a continuous monitor, aggregate cgroup limits, or a sandbox proof.
use super::namespace::{current_procfs, proc_directory, NamespaceError};
use rustix::fs::{fstat, fstatfs, openat2, FileType, Mode, OFlags, ResolveFlags, PROC_SUPER_MAGIC};
use rustix::io::Errno;
use std::{
    fs::File,
    io::{self, Read},
    os::fd::OwnedFd,
};

pub const FIXED_UID: u32 = 65534;
pub const FIXED_GID: u32 = 65534;
const MAX_PROC_BYTES: u64 = 64 * 1024;
const CPU_SECONDS: u64 = 120;
const FILE_BYTES: u64 = 64 * 1024 * 1024;
const SYNTHETIC_OPEN_FILES: u64 = 256;
#[cfg(any(test, feature = "trusted-app-server-probe"))]
const TRIAL_APP_SERVER_OPEN_FILES: u64 = 128;

/// Closed, trusted-host-selected profile. The trial ceiling belongs only
/// to the fixed no-account App Server acceptance path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FixedProfile {
    Synthetic,
    #[cfg(any(test, feature = "trusted-app-server-probe"))]
    AppServerTrial,
}

impl FixedProfile {
    const fn open_files(self) -> u64 {
        match self {
            Self::Synthetic => SYNTHETIC_OPEN_FILES,
            #[cfg(any(test, feature = "trusted-app-server-probe"))]
            Self::AppServerTrial => TRIAL_APP_SERVER_OPEN_FILES,
        }
    }
}

const ADDRESS_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const STATUS_KEYS: [&str; 9] = [
    "Uid",
    "Gid",
    "Groups",
    "CapInh",
    "CapPrm",
    "CapEff",
    "CapBnd",
    "CapAmb",
    "NoNewPrivs",
];
fn expected_limits(profile: FixedProfile) -> [(&'static str, u64); 5] {
    [
        ("Max cpu time", CPU_SECONDS),
        ("Max file size", FILE_BYTES),
        ("Max core file size", 0),
        ("Max open files", profile.open_files()),
        ("Max address space", ADDRESS_BYTES),
    ]
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileError {
    Namespace(NamespaceError),
    InvalidProcRecord,
    ProcRecordTooLarge,
    CredentialMismatch,
    SupplementaryGroups,
    CapabilitiesPresent,
    NoNewPrivilegesRequired,
    ResourceLimitMismatch(&'static str),
    FixedProfileMismatch,
    ChildNotRunning,
    Io(io::ErrorKind),
}
impl From<Errno> for ProfileError {
    fn from(e: Errno) -> Self {
        Self::Io(io::Error::from_raw_os_error(e.raw_os_error()).kind())
    }
}
impl From<io::Error> for ProfileError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}
impl From<NamespaceError> for ProfileError {
    fn from(e: NamespaceError) -> Self {
        Self::Namespace(e)
    }
}

fn read_record(process: &OwnedFd, name: &'static str) -> Result<String, ProfileError> {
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
    let stat = fstat(&fd)?;
    if fstatfs(&fd)?.f_type != PROC_SUPER_MAGIC
        || FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
    {
        return Err(ProfileError::InvalidProcRecord);
    }
    let mut data = Vec::new();
    File::from(fd)
        .take(MAX_PROC_BYTES + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > MAX_PROC_BYTES {
        return Err(ProfileError::ProcRecordTooLarge);
    }
    String::from_utf8(data).map_err(|_| ProfileError::InvalidProcRecord)
}

fn parse_decimal(s: &str) -> Result<u64, ProfileError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || (s.len() > 1 && s.starts_with('0'))
    {
        return Err(ProfileError::InvalidProcRecord);
    }
    s.parse().map_err(|_| ProfileError::InvalidProcRecord)
}

fn status_fields(status: &str) -> Result<[&str; 9], ProfileError> {
    let mut values = [None; 9];
    for line in status.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if let Some(index) = STATUS_KEYS.iter().position(|k| *k == key) {
            if values[index].replace(value.trim()).is_some() {
                return Err(ProfileError::InvalidProcRecord);
            }
        }
    }
    if values.iter().any(Option::is_none) {
        return Err(ProfileError::InvalidProcRecord);
    }
    Ok(values.map(|v| v.unwrap_or_default()))
}

fn verify_status(status: &str) -> Result<(), ProfileError> {
    let fields = status_fields(status)?;
    for (index, expected) in [(0, FIXED_UID), (1, FIXED_GID)] {
        let ids: Vec<_> = fields[index].split_ascii_whitespace().collect();
        if ids.len() != 4 {
            return Err(ProfileError::InvalidProcRecord);
        }
        for id in ids {
            if parse_decimal(id)? != u64::from(expected) {
                return Err(ProfileError::CredentialMismatch);
            }
        }
    }
    if !fields[2].is_empty() {
        return Err(ProfileError::SupplementaryGroups);
    }
    for cap in &fields[3..8] {
        if cap.len() != 16 || !cap.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ProfileError::InvalidProcRecord);
        }
        if cap.bytes().any(|b| b != b'0') {
            return Err(ProfileError::CapabilitiesPresent);
        }
    }
    if fields[8] != "1" {
        return Err(ProfileError::NoNewPrivilegesRequired);
    }
    Ok(())
}

fn verify_limits(record: &str, profile: FixedProfile) -> Result<(), ProfileError> {
    let limits = expected_limits(profile);
    let mut seen = [false; 5];
    for line in record.lines() {
        for (index, (name, expected)) in limits.iter().enumerate() {
            let Some(rest) = line.strip_prefix(name) else {
                continue;
            };
            if !rest.starts_with([' ', '\t']) {
                continue;
            }
            if seen[index] {
                return Err(ProfileError::InvalidProcRecord);
            }
            seen[index] = true;
            let fields: Vec<_> = rest.split_ascii_whitespace().collect();
            let unit = match *name {
                "Max cpu time" => "seconds",
                "Max open files" => "files",
                _ => "bytes",
            };
            if fields.len() != 3 || fields[2] != unit {
                return Err(ProfileError::InvalidProcRecord);
            }
            // Exact fixed soft+hard values. "unlimited" and lower/higher
            // values are not this profile; do not silently substitute one.
            for value in &fields[..2] {
                if *value == "unlimited" || parse_decimal(value)? != *expected {
                    return Err(ProfileError::ResourceLimitMismatch(name));
                }
            }
        }
    }
    if !seen.into_iter().all(|v| v) {
        return Err(ProfileError::InvalidProcRecord);
    }
    Ok(())
}

pub(super) fn observe_owned_pid(pid: u32, profile: FixedProfile) -> Result<(), ProfileError> {
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.to_string())?;
    let status = read_record(&process, "status")?;
    verify_status(&status)?;
    let limits = read_record(&process, "limits")?;
    verify_limits(&limits, profile)?;
    // Recheck credential fields after the limit read. A trusted launcher
    // must still prevent subsequent changes and unauthorized worker threads.
    verify_status(&read_record(&process, "status")?)
}

mod synthetic;
#[cfg(feature = "trusted-app-server-probe")]
pub use synthetic::apply_fixed_app_server_probe_child_profile;
pub use synthetic::{apply_fixed_synthetic_child_profile, SyntheticProfileError};

#[cfg(test)]
mod tests;

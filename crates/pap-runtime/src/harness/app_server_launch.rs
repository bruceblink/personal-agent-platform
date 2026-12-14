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
use rustix::fs::{fstat, fstatfs, openat2, FileType, Mode, OFlags, ResolveFlags, PROC_SUPER_MAGIC};
use rustix::io::Errno;
use std::{ffi::OsStr, path::Path, process::Command};
use std::{fs::File, io, io::Read, os::fd::OwnedFd};

pub const APP_SERVER_PATH: &str = "/opt/pap-exec/bin/codex";
pub const APP_SERVER_CWD: &str = "/work";
pub const APP_SERVER_ARGS: [&str; 3] = ["app-server", "--listen", "stdio://"];
// A fresh disposable work directory only; never copy the host environment,
// home, credentials, proxy settings or model-provider configuration.
pub const APP_SERVER_ENV: [(&str, &str); 5] = [
    ("HOME", "/work"),
    ("CODEX_HOME", "/work/.codex"),
    ("PATH", "/opt/pap-exec/bin"),
    ("LANG", "C.UTF-8"),
    ("TMPDIR", "/work"),
];
const MAX_RECORD_BYTES: usize = 4096;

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
}

/// Opaque fixed App Server command and its prepared parent stdio half.
/// Deliberately exposes no Command accessor, mutation or spawn API.
/// Preparation does not prove pre-exec privilege/resource enforcement,
/// atomic executable binding, readiness, or post-exec pipe identities.
#[must_use = "the prepared command owns all stdio endpoints until dropped"]
pub struct PreparedAppServerCommand<'scope, 'binding, 'mount, 'layout> {
    command: Command,
    parent: PreparedParentStdio,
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
        let (parent, [input, output, errors]) = PreparedStdio::prepare(scope)
            .and_then(|prepared| prepared.into_handoff(scope))
            .map_err(LaunchPreparationError::Stdio)?;
        let mut command = fixed_command();
        command.stdin(input).stdout(output).stderr(errors);
        let prepared = Self {
            command,
            parent,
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

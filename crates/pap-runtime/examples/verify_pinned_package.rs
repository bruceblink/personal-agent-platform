//! Developer preflight only. No extraction, launch, or authorization.
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use pap_runtime::harness::package::{verify_pinned_archive, verify_pinned_entrypoints};
    use rustix::fs::{open, Mode, OFlags};
    use std::{env, fs::File, process::ExitCode};

    let mut args = env::args_os().skip(1);
    let (Some(archive), Some(package), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: verify_pinned_package <trusted-archive> <trusted-extracted-directory>");
        return ExitCode::from(2);
    };
    let flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    let check = || -> Result<_, Box<dyn std::error::Error>> {
        let archive = open(archive.as_os_str(), flags, Mode::empty())?;
        let archive = verify_pinned_archive(File::from(archive))
            .map_err(|error| format!("archive verification failed: {error:?}"))?;
        let package = open(
            package.as_os_str(),
            flags | OFlags::DIRECTORY,
            Mode::empty(),
        )?;
        let entries = verify_pinned_entrypoints(package)
            .map_err(|error| format!("entrypoint verification failed: {error:?}"))?;
        Ok((archive.bytes(), entries.executable_sizes()))
    };
    match check() {
        Ok((archive, [codex, exec_server, bwrap])) => {
            println!("PINNED_RELEASE_DIGESTS=PASS archive_bytes={archive} codex_bytes={codex} exec_server_bytes={exec_server} bwrap_bytes={bwrap}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("Pinned Linux package verification is unavailable on this platform.");
    std::process::ExitCode::FAILURE
}

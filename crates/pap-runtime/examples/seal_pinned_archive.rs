//! Developer preflight of the fixed archive's immutable compressed bytes.
//! No extraction, execution, or permission is created by this example.
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use pap_runtime::harness::package::seal_pinned_archive;
    use rustix::fs::{open, Mode, OFlags};
    use std::{env, fs::File, process::ExitCode};

    let mut args = env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: seal_pinned_archive <trusted-local-official-archive>");
        return ExitCode::from(2);
    };
    let flags =
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    match open(path.as_os_str(), flags, Mode::empty())
        .map_err(|error| format!("archive open failed: {error:?}"))
        .and_then(|fd| {
            seal_pinned_archive(File::from(fd))
                .map_err(|error| format!("archive seal failed: {error:?}"))
        }) {
        Ok(archive) => {
            println!("PINNED_ARCHIVE_SEALED=PASS bytes={}", archive.byte_len());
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
    eprintln!("Pinned archive sealing requires supported Linux kernel seals.");
    std::process::ExitCode::FAILURE
}

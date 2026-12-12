//! Developer preflight. Creates a fresh non-executable staging tree only.
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use pap_runtime::harness::package::{seal_pinned_archive, stage_pinned_package};
    use rustix::fs::{open, Mode, OFlags};
    use std::{
        env,
        fs::{DirBuilder, File},
        os::unix::fs::DirBuilderExt,
        process::ExitCode,
    };
    let mut args = env::args_os().skip(1);
    let (Some(archive), Some(destination), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: stage_pinned_package <trusted-archive> <new-private-directory>");
        return ExitCode::from(2);
    };
    let result = || -> Result<_, Box<dyn std::error::Error>> {
        let fd = open(
            archive.as_os_str(),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY,
            Mode::empty(),
        )?;
        let sealed = seal_pinned_archive(File::from(fd))
            .map_err(|e| format!("archive seal failed: {e:?}"))?;
        // Never accept or overwrite an existing destination. The caller
        // provides an exclusive trusted parent and cleans up on failure.
        DirBuilder::new().mode(0o700).create(&destination)?;
        let root = open(
            destination.as_os_str(),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let stage =
            stage_pinned_package(sealed, root).map_err(|e| format!("staging failed: {e:?}"))?;
        stage
            .verify_integrity()
            .map_err(|e| format!("staging recheck failed: {e:?}"))?;
        stage
            .verify_executable_profiles()
            .map_err(|e| format!("entrypoint profile: {e:?}"))?;
        println!("PAP_STAGED_EXECUTABLE_PROFILE=PASS entries=3");
        Ok((stage.entries(), stage.payload_bytes()))
    };
    match result() {
        Ok((entries, bytes)) => {
            println!("PINNED_PACKAGE_STAGING=PASS entries={entries} payload_bytes={bytes}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("Pinned package staging requires supported Linux kernel seals.");
    std::process::ExitCode::FAILURE
}

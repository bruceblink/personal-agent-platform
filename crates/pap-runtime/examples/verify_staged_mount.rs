//! Main-only disposable CI acceptance probe; never launches package files.
//! A trusted host creates a fresh private mount namespace and dedicated
//! bounded tmpfs, then invokes this example. Not a product launcher.
#[cfg(target_os = "linux")]
mod linux {
    use pap_runtime::harness::package::{seal_pinned_archive, stage_pinned_package};
    use rustix::fs::{
        fstat, fstatvfs, open, openat, statx, AtFlags, Mode, OFlags, StatVfsMountFlags, Statx,
        StatxAttributes, StatxFlags,
    };
    use rustix::io::Errno;
    use rustix::mount::{mount_remount, MountFlags};
    use std::{
        env,
        ffi::OsString,
        fs::{self, File},
        io::Read,
        os::fd::{AsFd, OwnedFd},
        path::Path,
        process::ExitCode,
    };

    const MAX_MOUNTINFO: u64 = 1024 * 1024;
    const MAX_TMPFS: u64 = 768 * 1024 * 1024;
    const MAX_INODES: u64 = 128;

    fn stat(fd: impl AsFd) -> Result<Statx, Box<dyn std::error::Error>> {
        let required = StatxFlags::MNT_ID | StatxFlags::INO | StatxFlags::UID | StatxFlags::GID;
        let s = statx(
            fd,
            "",
            AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
            required,
        )?;
        if !StatxFlags::from_bits_retain(s.stx_mask).contains(required)
            || !s.stx_attributes_mask.contains(StatxAttributes::MOUNT_ROOT)
            || !s.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
            || s.stx_uid != 0
            || s.stx_gid != 0
            || s.stx_mnt_id == 0
        {
            return Err("expected root-owned mount root with kernel identity".into());
        }
        Ok(s)
    }

    fn options(s: &str, required: &[&str]) -> bool {
        required
            .iter()
            .all(|option| s.split(',').any(|part| part == *option))
    }

    // The kernel's mountinfo contains both per-mount and superblock options.
    // A read-only bind view of a writable backing FS is not sufficient.
    // Reject other visible mounts of the same device and propagation aliases.
    fn dedicated_mount(info: &str, device: &str, id: u64, readonly: bool) -> bool {
        let mut count = 0;
        for line in info.lines() {
            let Some((left, right)) = line.split_once(" - ") else {
                return false;
            };
            let fields: Vec<_> = left.split_ascii_whitespace().collect();
            let fs: Vec<_> = right.split_ascii_whitespace().collect();
            if fields.len() < 6 || fs.len() != 3 {
                return false;
            }
            if fields[2] != device {
                continue;
            }
            count += 1;
            let state = if readonly { "ro" } else { "rw" };
            let opposite = if readonly { "rw" } else { "ro" };
            if fields[0].parse::<u64>().ok() != Some(id)
                || fields[3] != "/"
                || fields.len() != 6 // no shared/master/propagate_from tags
                || fs[0] != "tmpfs"
                || !options(fields[5], &[state,"nosuid","nodev","noexec"])
                || options(fields[5], &[opposite])
                || !options(fs[2], &[state])
                || options(fs[2], &[opposite])
            {
                return false;
            }
        }
        count == 1
    }

    fn check_mount(fd: &OwnedFd, readonly: bool) -> Result<Statx, Box<dyn std::error::Error>> {
        let s = stat(fd)?;
        let vfs = fstatvfs(fd)?;
        let flags =
            StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV | StatVfsMountFlags::NOEXEC;
        let size = vfs
            .f_blocks
            .checked_mul(vfs.f_frsize)
            .ok_or("tmpfs size overflow")?;
        if !vfs.f_flag.contains(flags)
            || vfs.f_flag.contains(StatVfsMountFlags::RDONLY) != readonly
            || !(540_530_246..=MAX_TMPFS).contains(&size)
            || vfs.f_files == 0
            || vfs.f_files > MAX_INODES
        {
            return Err("mount flags or bounded tmpfs capacity invalid".into());
        }
        let mut bytes = Vec::new();
        File::open("/proc/self/mountinfo")?
            .take(MAX_MOUNTINFO + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MOUNTINFO {
            return Err("mountinfo budget exceeded".into());
        }
        let info = std::str::from_utf8(&bytes)?;
        let device = format!("{}:{}", s.stx_dev_major, s.stx_dev_minor);
        if !dedicated_mount(info, &device, s.stx_mnt_id, readonly) {
            return Err(
                "expected one private tmpfs with matching mount and superblock flags".into(),
            );
        }
        Ok(s)
    }

    fn same_root(a: Statx, b: Statx) -> bool {
        (
            a.stx_mnt_id,
            a.stx_dev_major,
            a.stx_dev_minor,
            a.stx_ino,
            a.stx_uid,
            a.stx_gid,
        ) == (
            b.stx_mnt_id,
            b.stx_dev_major,
            b.stx_dev_minor,
            b.stx_ino,
            b.stx_uid,
            b.stx_gid,
        )
    }

    fn root(path: &Path) -> Result<OwnedFd, Errno> {
        open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
    }

    fn probe(
        archive: OsString,
        destination: OsString,
        parent_ns: OsString,
        minimal_layout: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let current_ns = fs::read_link("/proc/self/ns/mnt")?;
        if current_ns.as_os_str() == parent_ns
            || !parent_ns.as_encoded_bytes().starts_with(b"mnt:[")
        {
            return Err("private mount namespace required".into());
        }
        let path = Path::new(&destination);
        let initial = root(path)?;
        let before = check_mount(&initial, false)?;
        if fstat(&initial)?.st_mode & 0o7777 != 0o700 {
            return Err("expected fresh private 0700 tmpfs".into());
        }
        let source = open(
            Path::new(&archive),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let sealed =
            seal_pinned_archive(File::from(source)).map_err(|e| format!("seal failed: {e:?}"))?;
        let staged =
            stage_pinned_package(sealed, initial).map_err(|e| format!("stage failed: {e:?}"))?;
        let recheck = root(path)?;
        if !same_root(before, check_mount(&recheck, false)?) {
            return Err("mount replaced during staging".into());
        }
        drop(recheck);

        // The two acceptance cases use different freshly mounted tmpfs
        // filesystems. Preparation never removes NOEXEC or starts a program.
        let (staged, prepared) = if minimal_layout {
            let layout = staged
                .prepare_minimal_layout()
                .map_err(|e| format!("minimal permission preparation failed: {e:?}"))?;
            layout
                .verify_integrity()
                .map_err(|e| format!("prepared layout recheck failed: {e:?}"))?;
            if layout.executable_count() != 3 {
                return Err("unexpected number of prepared execution entry modes".into());
            }
            (None, Some(layout))
        } else {
            (Some(staged), None)
        };

        // Remount the entire dedicated tmpfs, not just a bind view.
        // Even prepared entry files remain on a noexec filesystem.
        mount_remount(
            path,
            MountFlags::RDONLY | MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC,
            "",
        )?;
        let mounted = root(path)?;
        if !same_root(before, check_mount(&mounted, true)?) {
            return Err("mount changed during remount".into());
        }
        // Preserve the original non-executable staging probe and validate
        // the new fixed permission projection as a distinct acceptance case.
        let verify: Box<dyn Fn() -> Result<(), Box<dyn std::error::Error>>> =
            match (staged, prepared) {
                (Some(staged), None) => {
                    let view = staged
                        .into_readonly_view(mounted)
                        .map_err(|e| format!("read-only view failed: {e:?}"))?;
                    Box::new(move || {
                        view.verify_integrity()
                            .map_err(|e| format!("read-only recheck failed: {e:?}").into())
                    })
                }
                (None, Some(prepared)) => {
                    let view = prepared
                        .into_readonly_layout(mounted)
                        .map_err(|e| format!("read-only prepared layout failed: {e:?}"))?;
                    if view.executable_count() != 3 {
                        return Err("unexpected frozen permission layout".into());
                    }
                    Box::new(move || {
                        view.verify_integrity()
                            .map_err(|e| format!("read-only layout recheck failed: {e:?}").into())
                    })
                }
                _ => return Err("invalid probe state".into()),
            };
        verify()?;
        let observed = root(path)?;
        if !same_root(before, check_mount(&observed, true)?) {
            return Err("mount changed during recheck".into());
        }
        // Attempt only non-destructive creation of a fresh sentinel in the
        // disposable test filesystem, and require the actual kernel EROFS.
        match openat(
            &observed,
            "pap-must-not-exist",
            OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        ) {
            Err(Errno::ROFS) => {}
            _ => {
                return Err("kernel did not deny a create on the read-only mount with EROFS".into())
            }
        }
        // Recheck that no extra entry was created and no view was changed.
        verify()?;
        if minimal_layout {
            println!("PINNED_MINIMAL_LAYOUT=PASS entries=52 executable_mode_files=3 mount_noexec=true superblock_ro=true kernel_create_denied=EROFS");
        } else {
            println!("PINNED_READONLY_MOUNT=PASS entries=52 payload_bytes=540530246 kernel_create_denied=EROFS superblock_ro=true");
        }
        Ok(())
    }

    pub fn main() -> ExitCode {
        let mut args = env::args_os().skip(1);
        let (Some(a), Some(d), Some(p)) = (args.next(), args.next(), args.next()) else {
            eprintln!("usage: verify_staged_mount <trusted-archive> <dedicated-tmpfs-root> <parent-mount-namespace> [--minimal-layout]");
            return ExitCode::from(2);
        };
        let minimal_layout = match args.next() {
            None => false,
            Some(flag) if flag == "--minimal-layout" && args.next().is_none() => true,
            _ => {
                eprintln!("invalid acceptance mode");
                return ExitCode::from(2);
            }
        };
        match probe(a, d, p, minimal_layout) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        const RO: &str = "42 1 0:123 / /private ro,nosuid,nodev,noexec - tmpfs tmpfs ro,size=786432k,nr_inodes=128";
        const RW: &str = "42 1 0:123 / /private rw,nosuid,nodev,noexec - tmpfs tmpfs rw,size=786432k,nr_inodes=128";

        #[test]
        fn matches_mount_and_superblock_readonly_flags() {
            assert!(dedicated_mount(RO, "0:123", 42, true));
            assert!(dedicated_mount(RW, "0:123", 42, false));
            assert!(!dedicated_mount(RW, "0:123", 42, true));
            assert!(!dedicated_mount(
                &RO.replace("tmpfs tmpfs ro,", "tmpfs tmpfs rw,"),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(
                &RO.replace("ro,nosuid,nodev,noexec", "ro,nosuid,nodev"),
                "0:123",
                42,
                true
            ));
        }

        #[test]
        fn rejects_aliases_propagation_wrong_root_and_filesystem() {
            assert!(!dedicated_mount(
                &format!("{RO}\n{}", RO.replace("42 1", "43 1")),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(
                &RO.replace(" - ", " shared:2 - "),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(
                &RO.replace(" / /private", " /sub /private"),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(
                &RO.replace(" - tmpfs", " - ext4"),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(RO, "0:123", 43, true));
        }

        #[test]
        fn ignores_unrelated_mounts_but_rejects_malformed_input() {
            let unrelated = RW.replace("0:123", "0:124").replace("42 1", "41 1");
            assert!(dedicated_mount(
                &format!("{unrelated}\n{RO}"),
                "0:123",
                42,
                true
            ));
            assert!(!dedicated_mount(
                "not a mountinfo record",
                "0:123",
                42,
                true
            ));
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("This acceptance probe requires Linux.");
    std::process::ExitCode::FAILURE
}

//! Fixed synthetic image observation and retained exec descriptor preflight.
//! This module is compiled only into the reviewed acceptance example.
use rustix::fs::{
    fstatfs, fstatvfs, open, openat, openat2, readlinkat_raw, statx, AtFlags, Mode, OFlags,
    ResolveFlags, StatVfsMountFlags, StatxFlags, PROC_SUPER_MAGIC,
};
use rustix::io::{fcntl_getfd, FdFlags};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata},
    io::Read,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::fs::MetadataExt,
    },
};

pub(super) const NAME: &str = "entry-fixture";
#[derive(Clone, Copy)]
pub(super) enum Fixture {
    Expected,
    SameBytesCopy,
}
impl Fixture {
    pub(super) fn token(self) -> &'static str {
        match self {
            Self::Expected => "expected",
            Self::SameBytesCopy => "same-bytes-copy",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Expected => NAME,
            Self::SameBytesCopy => "entry-fixture-copy",
        }
    }
    pub(super) fn path(self) -> &'static str {
        match self {
            Self::Expected => "/entry-fixture",
            Self::SameBytesCopy => "/entry-fixture-copy",
        }
    }
}
const MAX_IMAGE_BYTES: u64 = 65536;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Identity {
    device: u64,
    inode: u64,
    size: u64,
}
fn identify(m: &Metadata) -> Result<Identity> {
    if !m.is_file()
        || m.uid() != 0
        || m.gid() != 0
        || m.mode() & 0o7777 != 0o555
        || m.nlink() != 1
        || m.ino() == 0
        || !(1..=MAX_IMAGE_BYTES).contains(&m.len())
    {
        return Err("unexpected fixed synthetic entry metadata".into());
    }
    Ok(Identity {
        device: m.dev(),
        inode: m.ino(),
        size: m.len(),
    })
}
pub(super) fn observe_entry(root: &OwnedFd, digest: &str) -> Result<(Identity, File)> {
    observe_fixture_entry(root, digest, Fixture::Expected)
}

pub(super) fn observe_fixture_entry(
    root: &OwnedFd,
    digest: &str,
    fixture: Fixture,
) -> Result<(Identity, File)> {
    if !valid_digest(digest) {
        return Err("invalid trusted fixture digest".into());
    }
    let resolve = ResolveFlags::BENEATH
        | ResolveFlags::NO_XDEV
        | ResolveFlags::NO_SYMLINKS
        | ResolveFlags::NO_MAGICLINKS;
    // Inspect the inode without opening any special file for I/O.
    let path = File::from(openat2(
        root,
        fixture.name(),
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
        resolve,
    )?);
    let before = identify(&path.metadata()?)?;
    let file = File::from(openat2(
        root,
        fixture.name(),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
        resolve,
    )?);
    if identify(&file.metadata()?)? != before {
        return Err("synthetic entry replaced before read".into());
    }
    let mut bytes = Vec::new();
    (&file).take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != before.size
        || format!("{:x}", Sha256::digest(&bytes)) != digest
        || identify(&file.metadata()?)? != before
        || identify(&path.metadata()?)? != before
    {
        return Err("fixed synthetic entry content or identity mismatch".into());
    }
    Ok((before, file))
}

fn mount_id(file: &File) -> Result<u64> {
    let stat = statx(
        file,
        "",
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW | AtFlags::NO_AUTOMOUNT,
        StatxFlags::MNT_ID,
    )?;
    if !StatxFlags::from_bits_retain(stat.stx_mask).contains(StatxFlags::MNT_ID)
        || stat.stx_mnt_id == 0
    {
        return Err("synthetic exec descriptor mount identity unavailable".into());
    }
    Ok(stat.stx_mnt_id)
}

// Only called with an already digest-verified fixed fixture. Keep the
// original file open through exec, and reject any mismatch before
// constructing the private procfs path. No external FD/path input.
pub(super) fn retained_exec_path(file: &File, expected: Identity) -> Result<String> {
    const TMPFS_MAGIC: i64 = 0x0102_1994;
    if identify(&file.metadata()?)? != expected {
        return Err("synthetic exec descriptor identity mismatch".into());
    }
    if !fcntl_getfd(file)?.contains(FdFlags::CLOEXEC) || fstatfs(file)?.f_type as i64 != TMPFS_MAGIC
    {
        return Err("invalid synthetic exec descriptor".into());
    }
    let flags = fstatvfs(file)?.f_flag;
    if !flags
        .contains(StatVfsMountFlags::RDONLY | StatVfsMountFlags::NOSUID | StatVfsMountFlags::NODEV)
        || flags.contains(StatVfsMountFlags::NOEXEC)
    {
        return Err("synthetic exec descriptor mount rejected".into());
    }
    let proc = open(
        "/proc",
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let mut self_link = [0_u8; 32];
    if fstatfs(&proc)?.f_type != PROC_SUPER_MAGIC {
        return Err("synthetic exec requires kernel procfs".into());
    }
    let n = readlinkat_raw(&proc, "self", &mut self_link[..])?;
    if self_link[..n] != *std::process::id().to_string().as_bytes() {
        return Err("synthetic exec procfs PID view mismatch".into());
    }
    // Deliberately follow only this process's own retained descriptor
    // magic link, not a request-selected path or numeric process ID.
    let relative = format!("self/fd/{}", file.as_raw_fd());
    let observed = File::from(openat(
        &proc,
        relative.as_str(),
        OFlags::PATH | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if identify(&observed.metadata()?)? != expected
        || identify(&file.metadata()?)? != expected
        || mount_id(&observed)? != mount_id(file)?
    {
        return Err("synthetic exec procfs descriptor mismatch".into());
    }
    Ok(format!("/proc/{relative}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_digest_has_exact_canonical_shape() {
        assert!(valid_digest(&"ab01".repeat(16)));
        for bad in [
            "",
            "a",
            &"a".repeat(63),
            &"a".repeat(65),
            &"A".repeat(64),
            &"g".repeat(64),
        ] {
            assert!(!valid_digest(bad));
        }
    }

    #[test]
    fn fixture_names_remain_a_closed_set() {
        assert_eq!(Fixture::Expected.name(), "entry-fixture");
        assert_eq!(Fixture::Expected.path(), "/entry-fixture");
        assert_eq!(Fixture::SameBytesCopy.name(), "entry-fixture-copy");
        assert_eq!(Fixture::SameBytesCopy.path(), "/entry-fixture-copy");
        assert_ne!(Fixture::Expected.token(), Fixture::SameBytesCopy.token());
    }
}

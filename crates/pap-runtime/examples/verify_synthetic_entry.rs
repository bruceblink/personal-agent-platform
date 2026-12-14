//! Reviewed-main acceptance only. Launch one fixed synthetic image in the
//! already verified synthetic root. The build digest is a trusted CI
//! handoff, not a production identity, execution grant, or arbitrary launcher.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux {
    use pap_runtime::harness::{
        child_profile::apply_fixed_synthetic_child_profile,
        fd_boundary::{PreparedParentStdio, PreparedStdio},
        loopback::LoopbackScope,
        namespace::{NamespaceError, NamespaceSnapshot, SupervisorScope},
        owned_child::{
            ChildError, DirectChildExit, DirectChildState, ExecutableIdentityError,
            OwnedDirectChild,
        },
        root_scope::{OuterRoot, RootScope, SyntheticMountAllowlist},
        transport::{StdioTransport, TransportLimits},
        DecodeLimits, FrameKind,
    };
    use rustix::fs::{open, openat2, Mode, OFlags, ResolveFlags};
    use rustix::io::Errno;
    use sha2::{Digest, Sha256};
    use std::{
        fs::{File, Metadata},
        io::{self, Read},
        os::{
            fd::OwnedFd,
            unix::{fs::MetadataExt, process::CommandExt},
        },
        process::{Command, ExitCode},
        time::{Duration, Instant},
    };

    const NAME: &str = "entry-fixture";
    #[derive(Clone, Copy)]
    enum Fixture {
        Expected,
        SameBytesCopy,
    }
    impl Fixture {
        fn token(self) -> &'static str {
            match self {
                Self::Expected => "expected",
                Self::SameBytesCopy => "same-bytes-copy",
            }
        }
        fn path(self) -> &'static str {
            match self {
                Self::Expected => "/entry-fixture",
                Self::SameBytesCopy => "/entry-fixture-copy",
            }
        }
    }
    const MAX_IMAGE_BYTES: u64 = 65536;
    const READY: &[u8] = b"{\"method\":\"pap/fixtureReady\",\"params\":{}}\n";
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn valid_digest(s: &str) -> bool {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct Identity {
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
    fn observe_entry(root: &OwnedFd, digest: &str) -> Result<(Identity, File)> {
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
            NAME,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
            resolve,
        )?);
        let before = identify(&path.metadata()?)?;
        let file = File::from(openat2(
            root,
            NAME,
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

    // Not a production launch API. The trusted disposable CI parent owns
    // this one fixed process, root, mount setup and namespace teardown.
    fn spawn_fixture(
        fixture: Fixture,
        scope: &SupervisorScope,
        native: Option<(&str, &str, &str)>,
    ) -> Result<(OwnedDirectChild, PreparedParentStdio)> {
        let (parent, [input, output, errors]) = PreparedStdio::prepare(scope)
            .and_then(|prepared| prepared.into_handoff(scope))
            .map_err(|e| format!("synthetic prepared stdio: {e:?}"))?;
        let mut command = if let Some((ns, outer, digest)) = native {
            let mut command = Command::new("/probe");
            command.args([
                "--fixed-synthetic-child",
                fixture.token(),
                ns,
                outer,
                digest,
            ]);
            command
        } else {
            let mut command = Command::new("/usr/bin/prlimit");
            command.args([
                "--cpu=120:120",
                "--fsize=67108864:67108864",
                "--core=0:0",
                "--nofile=256:256",
                "--as=2147483648:2147483648",
                "--",
                "/usr/bin/setpriv",
                "--reuid=65534",
                "--regid=65534",
                "--clear-groups",
                "--bounding-set=-all",
                "--inh-caps=-all",
                "--ambient-caps=-all",
                "--no-new-privs",
                fixture.path(),
            ]);
            command
        };
        let child = command
            .env_clear()
            .current_dir("/work")
            .stdin(input)
            .stdout(output)
            .stderr(errors)
            .spawn()?;
        // A failed adoption is fatal to the disposable PID namespace.
        // There is no bare numeric-PID signalling or host fallback.
        let owner = OwnedDirectChild::adopt(child)
            .map_err(|e| format!("fixed synthetic child adoption: {:?}", e.reason))?;
        Ok((owner, parent))
    }

    fn wait_prepared_ready(
        owner: &mut OwnedDirectChild,
        parent: &PreparedParentStdio,
        scope: &SupervisorScope,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("synthetic prepared readiness deadline".into());
            }
            if owner
                .poll_exit(Duration::ZERO)
                .map_err(|e| format!("synthetic child wait: {e:?}"))?
                != DirectChildState::Running
            {
                return Err("synthetic child exited before prepared binding".into());
            }
            if parent
                .poll_stdout_ready(scope, remaining)
                .map_err(|e| format!("synthetic prepared readiness: {e:?}"))?
            {
                if Instant::now() >= deadline {
                    return Err("synthetic prepared readiness deadline".into());
                }
                return Ok(());
            }
        }
    }

    fn wait_ready(transport: &mut StdioTransport) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if Instant::now() >= deadline {
                return Err("synthetic entry readiness deadline".into());
            }
            let batch = transport
                .pump()
                .map_err(|e| format!("synthetic readiness transport: {e:?}"))?;
            if batch.stdout_eof || batch.stderr_eof || transport.stderr_bytes() != 0 {
                return Err("synthetic entry exited or produced stderr before readiness".into());
            }
            if !batch.frames.is_empty() {
                if batch.frames.len() != 1
                    || batch.frames[0].kind() != FrameKind::Notification
                    || batch.frames[0].method() != Some("pap/fixtureReady")
                    || batch.frames[0].wire_bytes() != READY.len()
                {
                    return Err("unexpected synthetic readiness frame".into());
                }
                return Ok(());
            }
        }
    }
    fn finish(owner: &mut OwnedDirectChild, transport: &mut StdioTransport) -> Result<()> {
        transport
            .close_input()
            .map_err(|e| format!("synthetic stdin close: {e:?}"))?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while !transport.is_drained() {
            if Instant::now() >= deadline {
                return Err("synthetic output drain deadline".into());
            }
            let batch = transport
                .pump()
                .map_err(|e| format!("synthetic output drain: {e:?}"))?;
            if !batch.frames.is_empty() || transport.stderr_bytes() != 0 {
                return Err("unexpected output after synthetic readiness".into());
            }
        }
        loop {
            match owner
                .poll_exit(Duration::from_millis(50))
                .map_err(|e| format!("synthetic child wait: {e:?}"))?
            {
                DirectChildState::Reaped(DirectChildExit::Exited(0)) => return Ok(()),
                DirectChildState::Running if Instant::now() < deadline => {}
                other => return Err(format!("synthetic direct child not reaped: {other:?}").into()),
            }
        }
    }

    fn require_kernel_readonly(root: &OwnedFd) -> Result<()> {
        let resolve = ResolveFlags::BENEATH
            | ResolveFlags::NO_XDEV
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS;
        // Fixed, non-truncating open and exclusive creation attempts inside
        // the disposable synthetic root. Any result other than EROFS fails.
        if !matches!(
            openat2(
                root,
                NAME,
                OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::empty(),
                resolve
            ),
            Err(Errno::ROFS)
        ) || !matches!(
            openat2(
                root,
                "pap-frozen-write-probe",
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                Mode::RUSR | Mode::WUSR,
                resolve
            ),
            Err(Errno::ROFS)
        ) {
            return Err("synthetic root is not kernel-enforced readonly".into());
        }
        Ok(())
    }

    fn execute_fixture(
        scope: &SupervisorScope,
        root: &RootScope,
        mounts: &SyntheticMountAllowlist,
        network: &LoopbackScope,
        verified_file: &File,
        fixture: Fixture,
        native: Option<(&str, &str, &str)>,
    ) -> Result<()> {
        mounts
            .recheck(scope, root)
            .map_err(|e| format!("synthetic pre-spawn mounts: {e:?}"))?;
        network
            .recheck(scope)
            .map_err(|e| format!("synthetic pre-spawn network: {e:?}"))?;
        let (mut owner, parent) = spawn_fixture(fixture, scope, native)?;
        // Do not consume the readiness frame until pipe identities and the
        // fixed child profile have been bound to the retained process owner.
        wait_prepared_ready(&mut owner, &parent, scope)?;
        let mut transport = owner
            .take_prepared_transport(
                scope,
                parent,
                TransportLimits {
                    decode: DecodeLimits {
                        frame_bytes: 128,
                        stream_bytes: 128,
                        frames: 1,
                    },
                    pending_bytes: 128,
                    pending_frames: 1,
                    total_input_bytes: 128,
                    stderr_bytes: 128,
                    wall_time: Duration::from_secs(8),
                },
            )
            .map_err(|e| format!("synthetic transport adoption: {e:?}"))?;
        wait_ready(&mut transport)?;
        owner
            .verify_stdio_boundary(scope, &transport)
            .map_err(|e| format!("synthetic stdio and profile: {e:?}"))?;
        owner
            .verify_synthetic_mount_allowlist(scope, root, mounts)
            .map_err(|e| format!("synthetic child root and mounts: {e:?}"))?;
        owner
            .verify_loopback_scope(scope, network)
            .map_err(|e| format!("synthetic child loopback: {e:?}"))?;
        let observed = owner.verify_frozen_synthetic_executable(scope, root, mounts, verified_file);
        match (fixture, observed) {
            (Fixture::Expected, Ok(()))
            | (
                Fixture::SameBytesCopy,
                Err(ChildError::ExecutableIdentity(ExecutableIdentityError::RunningMismatch)),
            ) => {}
            (_, other) => {
                return Err(format!("unexpected running executable identity: {other:?}").into())
            }
        }
        finish(&mut owner, &mut transport)?;
        if !matches!(
            owner.verify_frozen_synthetic_executable(scope, root, mounts, verified_file),
            Err(ChildError::Namespace(NamespaceError::ChildNotRunning))
        ) {
            return Err("reaped child executable observation was not rejected".into());
        }
        Ok(())
    }

    fn verify(ns: &str, outer_record: &str, digest: &str) -> Result<()> {
        // Fail before any fixed-path open or launch when not the private PID1.
        let baseline = NamespaceSnapshot::from_trusted_handoff(ns)
            .map_err(|e| format!("namespace baseline: {e:?}"))?;
        let outer = OuterRoot::from_trusted_handoff(outer_record)
            .map_err(|e| format!("root baseline: {e:?}"))?;
        let scope = SupervisorScope::verify_current(baseline)
            .map_err(|e| format!("supervisor rejected: {e:?}"))?;
        let root = RootScope::verify_current(&scope, outer)
            .map_err(|e| format!("root rejected: {e:?}"))?;
        let mounts = SyntheticMountAllowlist::verify_frozen_current(&scope, &root)
            .map_err(|e| format!("synthetic mounts rejected: {e:?}"))?;
        let network = LoopbackScope::verify_current(&scope)
            .map_err(|e| format!("loopback rejected: {e:?}"))?;
        let root_fd = open(
            "/",
            OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let (identity, verified_file) = observe_entry(&root_fd, digest)?;
        require_kernel_readonly(&root_fd)?;
        println!("PAP_SYNTHETIC_ROOT_FROZEN=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS");
        // Actual content mismatch must fail before a process is started.
        let wrong = if digest.starts_with('0') {
            "1".repeat(64)
        } else {
            "0".repeat(64)
        };
        match observe_entry(&root_fd, &wrong) {
            Err(e) if e.to_string() == "fixed synthetic entry content or identity mismatch" => {}
            _ => return Err("wrong synthetic digest was not explicitly rejected".into()),
        }
        mounts
            .recheck(&scope, &root)
            .map_err(|e| format!("prelaunch mounts changed: {e:?}"))?;
        network
            .recheck(&scope)
            .map_err(|e| format!("prelaunch network changed: {e:?}"))?;
        // Keep the previously accepted wrapper as an independent control.
        // Repeat positive and wrong-inode cases through the native helper.
        for native in [None, Some((ns, outer_record, digest))] {
            for fixture in [Fixture::Expected, Fixture::SameBytesCopy] {
                execute_fixture(
                    &scope,
                    &root,
                    &mounts,
                    &network,
                    &verified_file,
                    fixture,
                    native,
                )?;
            }
        }
        mounts
            .recheck(&scope, &root)
            .map_err(|e| format!("final synthetic mounts: {e:?}"))?;
        network
            .recheck(&scope)
            .map_err(|e| format!("final synthetic network: {e:?}"))?;
        if observe_entry(&root_fd, digest)?.0 != identity {
            return Err("synthetic executable changed during execution".into());
        }
        if !matches!(
            std::fs::symlink_metadata("/old-root"),
            Err(e) if e.kind() == io::ErrorKind::NotFound
        ) {
            return Err("old root path unexpectedly present".into());
        }
        require_kernel_readonly(&root_fd)?;
        println!("PAP_NATIVE_SYNTHETIC_PROFILE=PASS exact_credentials=true exact_limits=true caps_empty=true no_new_privs=true image_bound=true wrong_inode_rejected=true both_native_children_reaped=true legacy_control_passed=true");
        println!("PAP_SYNTHETIC_PREPARED_HANDOFF=PASS prebind_no_read=true actual_profile=true actual_pipes_bound=true both_children_reaped=true");
        println!("PAP_SYNTHETIC_FROZEN_IDENTITY=PASS root_mount_ro=true superblock_ro=true kernel_write_denied=EROFS running_image_bound=true same_bytes_other_inode_rejected=true both_children_reaped=true reaped_child_rejected=true");
        println!("PAP_SYNTHETIC_MINIMAL_ENTRY=PASS fixed_image=true wrong_digest_rejected=true readiness=true fixed_profile=true stdio_verified=true root_mounts_verified=true loopback_verified=true natural_direct_child_reaped=true image_unchanged=true");
        Ok(())
    }

    // Closed synthetic child mode only. No paths from the arguments are
    // ever executed. On any preflight/profile error exit immediately.
    fn fixed_child(token: &str, ns: &str, outer: &str, digest: &str) -> Result<()> {
        let fixture = match token {
            "expected" => Fixture::Expected,
            "same-bytes-copy" => Fixture::SameBytesCopy,
            _ => return Err("invalid fixed synthetic child mode".into()),
        };
        let baseline = NamespaceSnapshot::from_trusted_handoff(ns)
            .map_err(|e| format!("child namespace baseline: {e:?}"))?;
        let outer = OuterRoot::from_trusted_handoff(outer)
            .map_err(|e| format!("child root baseline: {e:?}"))?;
        apply_fixed_synthetic_child_profile(baseline, outer)
            .map_err(|e| format!("native synthetic child profile: {e:?}"))?;
        // After irreversible privilege reduction, verify the fixed expected
        // fixture digest again in the frozen root. The identical-copy negative
        // remains a deliberate parent-side running inode rejection.
        let root = open(
            "/",
            OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let (_, image) = observe_entry(&root, digest)?;
        drop(image);
        drop(root);
        Err(Command::new(fixture.path())
            .env_clear()
            .current_dir("/work")
            .exec()
            .into())
    }

    pub fn main() -> ExitCode {
        let args: Vec<_> = std::env::args().skip(1).collect();
        match args.as_slice() {
            [mode, token, ns, root, digest] if mode == "--fixed-synthetic-child" => {
                match fixed_child(token, ns, root, digest) {
                    Ok(()) => ExitCode::FAILURE,
                    Err(e) => {
                        eprintln!("{e}");
                        ExitCode::FAILURE
                    }
                }
            }
            [ns, root, digest] => match verify(ns, root, digest) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            },
            _ => {
                eprintln!("usage: verify_synthetic_entry <trusted-namespace-record> <trusted-root-record> <trusted-build-sha256>");
                ExitCode::from(2)
            }
        }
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
        fn readiness_frame_is_one_fixed_notification() {
            let mut decoder =
                pap_runtime::harness::JsonlDecoder::new(DecodeLimits::default()).unwrap();
            let frames = decoder.feed(READY).unwrap();
            assert_eq!(frames.len(), 1);
            assert_eq!(frames[0].kind(), FrameKind::Notification);
            assert_eq!(frames[0].method(), Some("pap/fixtureReady"));
            assert_eq!(frames[0].wire_bytes(), READY.len());
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn main() -> std::process::ExitCode {
    linux::main()
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("Synthetic entry acceptance requires Linux x86-64.");
    std::process::ExitCode::FAILURE
}

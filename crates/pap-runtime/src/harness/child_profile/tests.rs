use super::*;
const STATUS:&str="Name:\tcat\nUid:\t65534\t65534\t65534\t65534\nGid:\t65534\t65534\t65534\t65534\nGroups:\t\nCapInh:\t0000000000000000\nCapPrm:\t0000000000000000\nCapEff:\t0000000000000000\nCapBnd:\t0000000000000000\nCapAmb:\t0000000000000000\nNoNewPrivs:\t1\n";
const BOUNDS:&str="Limit Soft Limit Hard Limit Units\nMax cpu time 120 120 seconds\nMax file size 67108864 67108864 bytes\nMax core file size 0 0 bytes\nMax open files 256 256 files\nMax address space 2147483648 2147483648 bytes\n";
#[test]
fn exact_profile_matches() {
    assert_eq!(verify_status(STATUS), Ok(()));
    assert_eq!(verify_limits(BOUNDS, FixedProfile::Synthetic), Ok(()));
}
#[test]
fn all_four_uid_and_gid_fields_are_required() {
    for key in ["Uid", "Gid"] {
        let record = format!("{key}:\t65534\t65534\t65534\t65534");
        let wrong = format!("{key}:\t65534\t65534\t0\t65534");
        assert_eq!(
            verify_status(&STATUS.replace(&record, &wrong)),
            Err(ProfileError::CredentialMismatch)
        );
        assert_eq!(
            verify_status(&STATUS.replace(&record, &format!("{key}:\t65534"))),
            Err(ProfileError::InvalidProcRecord)
        );
    }
}
#[test]
fn groups_capabilities_and_no_new_privileges_are_independent() {
    assert_eq!(
        verify_status(&STATUS.replace("Groups:\t", "Groups:\t1")),
        Err(ProfileError::SupplementaryGroups)
    );
    for key in &STATUS_KEYS[3..8] {
        assert_eq!(
            verify_status(&STATUS.replace(
                &format!("{key}:\t0000000000000000"),
                &format!("{key}:\t0000000000000001")
            )),
            Err(ProfileError::CapabilitiesPresent)
        );
    }
    assert_eq!(
        verify_status(&STATUS.replace("NoNewPrivs:\t1", "NoNewPrivs:\t0")),
        Err(ProfileError::NoNewPrivilegesRequired)
    );
}
#[test]
fn missing_duplicate_and_malformed_status_are_rejected() {
    assert_eq!(
        verify_status(&STATUS.replace("CapAmb:\t0000000000000000\n", "")),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_status(&format!("{STATUS}Uid: 65534 65534 65534 65534\n")),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_status(&STATUS.replace("CapAmb:\t0000000000000000", "CapAmb:\tinvalid")),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_status(&STATUS.replace("65534", "065534")),
        Err(ProfileError::InvalidProcRecord)
    );
}
#[test]
fn every_soft_and_hard_limit_is_checked() {
    for (name, value) in expected_limits(FixedProfile::Synthetic) {
        let pair = format!("{name} {value} {value}");
        for wrong in [
            format!("{name} unlimited {value}"),
            format!("{name} {value} unlimited"),
            format!("{name} {value} {}", value + 1),
        ] {
            assert_eq!(
                verify_limits(&BOUNDS.replace(&pair, &wrong), FixedProfile::Synthetic),
                Err(ProfileError::ResourceLimitMismatch(name))
            );
        }
    }
}
#[test]
fn malformed_missing_duplicate_limit_records_are_rejected() {
    assert_eq!(
        verify_limits(
            &BOUNDS.replace("Max open files 256 256 files\n", ""),
            FixedProfile::Synthetic
        ),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_limits(
            &format!("{BOUNDS}Max open files 256 256 files\n"),
            FixedProfile::Synthetic
        ),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_limits(
            &BOUNDS.replace("256 256 files", "256 256 bytes"),
            FixedProfile::Synthetic
        ),
        Err(ProfileError::InvalidProcRecord)
    );
    assert_eq!(
        verify_limits(
            &BOUNDS.replace("256 256 files", "256 +256 files"),
            FixedProfile::Synthetic
        ),
        Err(ProfileError::InvalidProcRecord)
    );
}
#[test]
fn app_server_trial_requires_exact_128_soft_and_hard_nofile() {
    let trial = BOUNDS.replace("256 256 files", "128 128 files");
    assert_eq!(verify_limits(&trial, FixedProfile::AppServerTrial), Ok(()));
    let mismatch = Err(ProfileError::ResourceLimitMismatch("Max open files"));
    assert_eq!(
        verify_limits(BOUNDS, FixedProfile::AppServerTrial),
        mismatch
    );
    assert_eq!(verify_limits(&trial, FixedProfile::Synthetic), mismatch);
    for wrong in [
        "127 128",
        "128 127",
        "128 129",
        "129 128",
        "unlimited 128",
        "128 unlimited",
    ] {
        assert_eq!(
            verify_limits(
                &trial.replace("128 128 files", &format!("{wrong} files")),
                FixedProfile::AppServerTrial
            ),
            mismatch
        );
    }
    // The trial does not relax any other resource limit.
    for (name, value) in expected_limits(FixedProfile::AppServerTrial) {
        let original = format!("{name} {value} {value}");
        let wrong = format!("{name} {value} {}", value + 1);
        assert_eq!(
            verify_limits(
                &trial.replace(&original, &wrong),
                FixedProfile::AppServerTrial
            ),
            Err(ProfileError::ResourceLimitMismatch(name))
        );
    }
}

#[test]
fn observes_actual_kernel_limits_on_fixed_synthetic_process() {
    observe_actual_kernel_limits(
        FixedProfile::Synthetic,
        FixedProfile::AppServerTrial,
        "--nofile=256:256",
    );
}

#[test]
fn observes_actual_kernel_nofile_limits_on_fixed_app_server_trial_process() {
    observe_actual_kernel_limits(
        FixedProfile::AppServerTrial,
        FixedProfile::Synthetic,
        "--nofile=128:128",
    );
}

fn observe_actual_kernel_limits(profile: FixedProfile, other_profile: FixedProfile, nofile: &str) {
    use crate::harness::owned_child::{DirectChildExit, DirectChildState, OwnedDirectChild};
    use crate::harness::transport::TransportLimits;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let child = Command::new("/usr/bin/prlimit")
        .args([
            "--cpu=120:120",
            "--fsize=67108864:67108864",
            "--core=0:0",
            nofile,
            "--as=2147483648:2147483648",
            "--",
            "/bin/cat",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut owner = OwnedDirectChild::adopt(child).unwrap();
    let mut transport = owner.take_transport(TransportLimits::default()).unwrap();
    transport
        .enqueue(b"{\"id\":1,\"result\":{}}\n".to_vec())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut frames = 0;
    while transport.pending_bytes() != 0 || frames == 0 {
        assert!(Instant::now() < deadline, "fixed fixture echo deadline");
        let batch = transport.pump().unwrap();
        assert!(!batch.stdout_eof);
        frames += batch.frames.len();
    }
    assert_eq!(frames, 1);
    let proc = current_procfs().unwrap();
    let process = proc_directory(&proc, &pid.to_string()).unwrap();
    let limits = read_record(&process, "limits").unwrap();
    assert_eq!(verify_limits(&limits, profile), Ok(()));
    assert_eq!(
        verify_limits(&limits, other_profile),
        Err(ProfileError::ResourceLimitMismatch("Max open files"))
    );
    transport.close_input().unwrap();
    loop {
        match owner.poll_exit(Duration::from_millis(50)).unwrap() {
            DirectChildState::Reaped(DirectChildExit::Exited(0)) => break,
            DirectChildState::Running if Instant::now() < deadline => {}
            state => panic!("fixture not reaped: {state:?}"),
        }
    }
}

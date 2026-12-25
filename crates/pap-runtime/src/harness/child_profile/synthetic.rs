//! Child-side kernel profile application for the reviewed synthetic probe.
//! No command, spawn, arbitrary PID, or production launch authority.
use super::{
    read_record, verify_limits, verify_status, FixedProfile, ProfileError, ADDRESS_BYTES,
    CPU_SECONDS, FILE_BYTES, FIXED_GID, FIXED_UID,
};
#[cfg(feature = "trusted-app-server-probe")]
use crate::harness::root_scope::verify_app_server_probe_child_root;
use crate::harness::{
    fd_boundary::verify_current_inheritable_fds,
    namespace::{current_procfs, proc_directory, verify_synthetic_child_scope, NamespaceSnapshot},
    root_scope::{verify_synthetic_child_root, OuterRoot, RootScopeError},
};
use rustix::{
    fs::Dir,
    io::Errno,
    process::{
        getegid, geteuid, getgid, getpid, getrlimit, getuid, setrlimit, Gid, Resource, Rlimit, Uid,
    },
    thread::{
        capabilities, clear_ambient_capability_set, gettid, remove_capability_from_bounding_set,
        set_capabilities, set_no_new_privs, set_thread_groups, set_thread_res_gid,
        set_thread_res_uid, CapabilitySet, CapabilitySets,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntheticProfileError {
    Profile(ProfileError),
    Root(RootScopeError),
    Fd(crate::harness::fd_boundary::FdBoundaryError),
    NotSingleThreaded,
    NotRoot,
    LimitWouldIncrease,
    Kernel(Errno),
}
impl From<ProfileError> for SyntheticProfileError {
    fn from(error: ProfileError) -> Self {
        Self::Profile(error)
    }
}
impl From<crate::harness::namespace::NamespaceError> for SyntheticProfileError {
    fn from(error: crate::harness::namespace::NamespaceError) -> Self {
        Self::Profile(ProfileError::Namespace(error))
    }
}
impl From<Errno> for SyntheticProfileError {
    fn from(error: Errno) -> Self {
        Self::Kernel(error)
    }
}

fn kernel_limits(profile: FixedProfile) -> [(Resource, u64); 5] {
    [
        (Resource::Cpu, CPU_SECONDS),
        (Resource::Fsize, FILE_BYTES),
        (Resource::Core, 0),
        (Resource::Nofile, profile.open_files()),
        (Resource::As, ADDRESS_BYTES),
    ]
}

fn require_single_thread() -> Result<(), SyntheticProfileError> {
    let pid = getpid();
    if gettid() != pid {
        return Err(SyntheticProfileError::NotSingleThreaded);
    }
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &pid.as_raw_pid().to_string())?;
    let task = proc_directory(&process, "task")?;
    let expected = pid.as_raw_pid().to_string();
    let mut seen = false;
    for entry in Dir::read_from(&task)? {
        let entry = entry?;
        match entry.file_name().to_bytes() {
            b"." | b".." => {}
            name if name == expected.as_bytes() && !seen => seen = true,
            _ => return Err(SyntheticProfileError::NotSingleThreaded),
        }
    }
    if !seen {
        return Err(SyntheticProfileError::NotSingleThreaded);
    }
    Ok(())
}

fn check_context(
    baseline: NamespaceSnapshot,
    outer: OuterRoot,
) -> Result<(), SyntheticProfileError> {
    check_context_root_mode(baseline, outer, true)
}

fn check_context_root_mode(
    baseline: NamespaceSnapshot,
    outer: OuterRoot,
    readonly_root: bool,
) -> Result<(), SyntheticProfileError> {
    verify_synthetic_child_scope(baseline)?;
    if readonly_root {
        verify_synthetic_child_root(outer).map_err(SyntheticProfileError::Root)?;
    } else {
        #[cfg(feature = "trusted-app-server-probe")]
        verify_app_server_probe_child_root(outer).map_err(SyntheticProfileError::Root)?;
        #[cfg(not(feature = "trusted-app-server-probe"))]
        return Err(SyntheticProfileError::Root(
            RootScopeError::InvalidRootMount,
        ));
    }
    require_single_thread()?;
    verify_current_inheritable_fds().map_err(SyntheticProfileError::Fd)?;
    if getuid() != Uid::ROOT
        || geteuid() != Uid::ROOT
        || getgid() != Gid::ROOT
        || getegid() != Gid::ROOT
    {
        return Err(SyntheticProfileError::NotRoot);
    }
    Ok(())
}

/// Apply the fixed profile to the single-threaded, already spawned child of
/// a private PID-1 supervisor in the frozen synthetic root only. The caller
/// must guarantee a disposable quiescent child, trusted outer observations,
/// no concurrent threads, and MUST exit on any error (partial changes may
/// have occurred). This function changes only the calling child's kernel
/// state, never spawns or authorizes a program. The trusted parent must
/// independently verify the post-exec child again.
pub fn apply_fixed_synthetic_child_profile(
    baseline: NamespaceSnapshot,
    outer: OuterRoot,
) -> Result<(), SyntheticProfileError> {
    apply_fixed_child_profile(baseline, outer, FixedProfile::Synthetic)
}

#[cfg(feature = "trusted-app-server-probe")]
pub fn apply_fixed_app_server_probe_child_profile(
    baseline: NamespaceSnapshot,
    outer: OuterRoot,
) -> Result<(), SyntheticProfileError> {
    apply_fixed_child_profile(baseline, outer, FixedProfile::AppServerTrial)
}

fn apply_fixed_child_profile(
    baseline: NamespaceSnapshot,
    outer: OuterRoot,
    profile: FixedProfile,
) -> Result<(), SyntheticProfileError> {
    match profile {
        FixedProfile::Synthetic => check_context(baseline, outer)?,
        #[cfg(any(test, feature = "trusted-app-server-probe"))]
        FixedProfile::AppServerTrial => check_context_root_mode(baseline, outer, false)?,
    }
    // Never increase either an inherited soft limit or hard limit.
    let limits = kernel_limits(profile);
    for (resource, value) in limits {
        let current = getrlimit(resource);
        if current.current.is_some_and(|n| n < value) || current.maximum.is_some_and(|n| n < value)
        {
            return Err(SyntheticProfileError::LimitWouldIncrease);
        }
    }
    for (resource, value) in limits {
        setrlimit(
            resource,
            Rlimit {
                current: Some(value),
                maximum: Some(value),
            },
        )?;
    }
    set_no_new_privs(true)?;
    clear_ambient_capability_set()?;
    // Linux numbers capabilities contiguously. Drop every supported bit
    // before relinquishing CAP_SETPCAP. The exact post-profile procfs
    // observation also requires all five capability sets to be zero.
    for bit in 0..64 {
        match remove_capability_from_bounding_set(CapabilitySet::from_bits_retain(1u64 << bit)) {
            Ok(()) => {}
            Err(Errno::INVAL) => break,
            Err(error) => return Err(error.into()),
        }
    }
    set_thread_groups(&[])?;
    let gid = Gid::from_raw(FIXED_GID);
    set_thread_res_gid(gid, gid, gid)?;
    let uid = Uid::from_raw(FIXED_UID);
    set_thread_res_uid(uid, uid, uid)?;
    let empty = CapabilitySets {
        effective: CapabilitySet::empty(),
        permitted: CapabilitySet::empty(),
        inheritable: CapabilitySet::empty(),
    };
    set_capabilities(None, empty)?;
    if capabilities(None)? != empty {
        return Err(ProfileError::CapabilitiesPresent.into());
    }
    // Self observation, not an attempt to inspect the privileged parent
    // after dropping credentials. Parent repeats all scope/FD checks.
    require_single_thread()?;
    let proc = current_procfs()?;
    let process = proc_directory(&proc, &getpid().as_raw_pid().to_string())?;
    verify_status(&read_record(&process, "status")?)?;
    verify_limits(&read_record(&process, "limits")?, profile)?;
    verify_status(&read_record(&process, "status")?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_namespace_cannot_be_used_as_outer_baseline() {
        // The context check must fail before changing any process state,
        // even when this test happens to run under root.
        let baseline = NamespaceSnapshot::capture_current().unwrap();
        let outer = OuterRoot::capture_current().unwrap();
        assert!(check_context(baseline, outer).is_err());
    }
}

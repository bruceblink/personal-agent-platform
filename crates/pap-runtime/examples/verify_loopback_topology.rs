//! Read-only diagnostic example, no authorization. Run only fixed
//! synthetic network tests inside a new user/network namespace.
#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use pap_runtime::harness::loopback::LoopbackTopology;
    match LoopbackTopology::observe_current() {
        Ok(topology) => {
            println!(
                "PAP_LOOPBACK_TOPOLOGY=PASS ipv4=true ipv6={}",
                topology.ipv6_loopback_present()
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("loopback topology rejected: {e:?}");
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}

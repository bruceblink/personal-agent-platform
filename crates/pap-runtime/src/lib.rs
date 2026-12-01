//! Deterministic, side-effect-free runtime slice used before a real Harness is trusted.

use pap_domain::{Budget, CapabilityId};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MockRequest {
    pub capability: CapabilityId,
    pub input: String,
    pub work_ms: u64,
    pub output: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RunOutcome {
    Succeeded { output: String },
    RejectedUnauthorized,
    TimedOut,
    Cancelled,
    OutputLimitExceeded,
}

#[derive(Clone, Debug)]
pub struct MockHarness {
    allowed: Vec<CapabilityId>,
    budget: Budget,
}

impl MockHarness {
    pub fn new(allowed: Vec<CapabilityId>, budget: Budget) -> Self {
        Self { allowed, budget }
    }
    pub fn run(&self, request: MockRequest, cancel: &Cancellation) -> RunOutcome {
        if !self.allowed.iter().any(|cap| cap == &request.capability) {
            return RunOutcome::RejectedUnauthorized;
        }
        if request.output.len() > self.budget.max_output_bytes {
            return RunOutcome::OutputLimitExceeded;
        }
        if cancel.is_cancelled() {
            return RunOutcome::Cancelled;
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(request.work_ms) {
            if cancel.is_cancelled() {
                return RunOutcome::Cancelled;
            }
            if start.elapsed() >= Duration::from_millis(self.budget.max_duration_ms) {
                return RunOutcome::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if cancel.is_cancelled() {
            RunOutcome::Cancelled
        } else if start.elapsed() > Duration::from_millis(self.budget.max_duration_ms) {
            RunOutcome::TimedOut
        } else {
            RunOutcome::Succeeded {
                output: request.output,
            }
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn harness() -> MockHarness {
        MockHarness::new(
            vec![CapabilityId::new("system.get_metrics").unwrap()],
            Budget {
                max_duration_ms: 40,
                max_output_bytes: 32,
            },
        )
    }
    fn request(ms: u64) -> MockRequest {
        MockRequest {
            capability: CapabilityId::new("system.get_metrics").unwrap(),
            input: "synthetic".into(),
            work_ms: ms,
            output: "cpu=1".into(),
        }
    }
    #[test]
    fn authorized_request_succeeds() {
        assert_eq!(
            harness().run(request(0), &Cancellation::default()),
            RunOutcome::Succeeded {
                output: "cpu=1".into()
            }
        );
    }
    #[test]
    fn cancellation_is_observed_before_zero_work() {
        let cancel = Cancellation::default();
        cancel.cancel();
        assert_eq!(
            harness().run(request(0), &cancel),
            RunOutcome::Cancelled
        );
    }

    #[test]
    fn unauthorized_request_has_no_side_effect() {
        let r = MockRequest {
            capability: CapabilityId::new("mail.send").unwrap(),
            ..request(0)
        };
        assert_eq!(
            harness().run(r, &Cancellation::default()),
            RunOutcome::RejectedUnauthorized
        );
    }
    #[test]
    fn timeout_is_explicit() {
        assert_eq!(
            harness().run(request(100), &Cancellation::default()),
            RunOutcome::TimedOut
        );
    }
    #[test]
    fn cancellation_is_observed() {
        let c = Cancellation::default();
        let worker = c.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            worker.cancel();
        });
        let result = harness().run(request(100), &c);
        t.join().unwrap();
        assert_eq!(result, RunOutcome::Cancelled);
    }
    #[test]
    fn output_budget_is_enforced_before_execution() {
        let r = MockRequest {
            output: "x".repeat(33),
            ..request(0)
        };
        assert_eq!(
            harness().run(r, &Cancellation::default()),
            RunOutcome::OutputLimitExceeded
        );
    }
}

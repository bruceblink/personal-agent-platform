//! Stable domain vocabulary and legal state transitions for Personal Agent Platform.

use std::fmt;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Id(String);

impl Id {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::EmptyId);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SecurityDomain {
    Personal,
    Office,
    System,
}

/// The Phase 0 synchronous Mock subset, without persistence or real executors.
/// Real cancellation acknowledgement and reconciliation need additional states.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskState {
    Created,
    Admitted,
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
    OutcomeUnknown,
}

impl TaskState {
    pub fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Created, Self::Admitted)
                | (Self::Created, Self::Cancelled)
                | (Self::Admitted, Self::Queued)
                | (Self::Admitted, Self::Cancelled)
                | (Self::Queued, Self::Running)
                | (Self::Queued, Self::Cancelled)
                | (
                    Self::Running,
                    Self::Succeeded
                        | Self::Failed
                        | Self::Cancelled
                        | Self::TimedOut
                        | Self::OutcomeUnknown
                )
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Task {
    pub id: Id,
    pub security_domain: SecurityDomain,
    state: TaskState,
}

impl Task {
    pub fn new(id: Id, security_domain: SecurityDomain) -> Self {
        Self {
            id,
            security_domain,
            state: TaskState::Created,
        }
    }

    pub fn state(&self) -> TaskState {
        self.state
    }

    pub fn transition(&mut self, next: TaskState) -> Result<(), DomainError> {
        if self.state.can_transition_to(next) {
            self.state = next;
            Ok(())
        } else {
            Err(DomainError::IllegalTransition {
                from: self.state,
                to: next,
            })
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CapabilityId(String);

impl CapabilityId {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::EmptyCapability);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Budget {
    pub max_duration_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    EmptyId,
    EmptyCapability,
    IllegalTransition { from: TaskState, to: TaskState },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyId => write!(f, "id must not be empty"),
            Self::EmptyCapability => write!(f, "capability must not be empty"),
            Self::IllegalTransition { from, to } => {
                write!(f, "illegal task transition: {from:?} -> {to:?}")
            }
        }
    }
}

impl std::error::Error for DomainError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn running_task() -> Task {
        let mut task = Task::new(Id::new("task").unwrap(), SecurityDomain::Personal);
        for state in [TaskState::Admitted, TaskState::Queued, TaskState::Running] {
            task.transition(state).unwrap();
        }
        task
    }

    #[test]
    fn execution_cannot_skip_admission_or_queueing() {
        let mut task = Task::new(Id::new("task").unwrap(), SecurityDomain::Personal);
        for next in [TaskState::Queued, TaskState::Running, TaskState::Succeeded] {
            assert_eq!(
                task.transition(next),
                Err(DomainError::IllegalTransition {
                    from: TaskState::Created,
                    to: next
                })
            );
            assert_eq!(task.state(), TaskState::Created);
        }
        task.transition(TaskState::Admitted).unwrap();
        assert!(task.transition(TaskState::Running).is_err());
        assert_eq!(task.state(), TaskState::Admitted);
    }

    #[test]
    fn cancellation_before_execution_stops_all_later_work() {
        for stop_at in [TaskState::Created, TaskState::Admitted, TaskState::Queued] {
            let mut task = Task::new(Id::new("task").unwrap(), SecurityDomain::Personal);
            if stop_at != TaskState::Created {
                task.transition(TaskState::Admitted).unwrap();
            }
            if stop_at == TaskState::Queued {
                task.transition(TaskState::Queued).unwrap();
            }
            task.transition(TaskState::Cancelled).unwrap();
            for late in [
                TaskState::Cancelled,
                TaskState::Queued,
                TaskState::Running,
                TaskState::Succeeded,
            ] {
                assert!(task.transition(late).is_err());
                assert_eq!(task.state(), TaskState::Cancelled);
            }
        }
    }

    #[test]
    fn terminal_results_reject_late_completion_cancellation_and_revival() {
        for terminal in [
            TaskState::Succeeded,
            TaskState::Failed,
            TaskState::Cancelled,
            TaskState::TimedOut,
            TaskState::OutcomeUnknown,
        ] {
            let mut task = running_task();
            task.transition(terminal).unwrap();
            for late in [
                TaskState::Created,
                TaskState::Admitted,
                TaskState::Queued,
                TaskState::Running,
                TaskState::Succeeded,
                TaskState::Failed,
                TaskState::Cancelled,
                TaskState::TimedOut,
                TaskState::OutcomeUnknown,
            ] {
                assert!(task.transition(late).is_err(), "{terminal:?} -> {late:?}");
                assert_eq!(task.state(), terminal);
            }
        }
    }

    #[test]
    fn invalid_running_transition_preserves_identity_domain_and_state() {
        let mut task = running_task();
        let before = task.clone();
        assert!(task.transition(TaskState::Queued).is_err());
        assert_eq!(task, before);
    }

    #[test]
    fn task_state_machine_rejects_terminal_revival() {
        let mut task = Task::new(Id::new("t1").unwrap(), SecurityDomain::Personal);
        for state in [
            TaskState::Admitted,
            TaskState::Queued,
            TaskState::Running,
            TaskState::Succeeded,
        ] {
            task.transition(state).unwrap();
        }
        assert_eq!(task.state(), TaskState::Succeeded);
        assert!(task.transition(TaskState::Running).is_err());
        assert!(task.transition(TaskState::Cancelled).is_err());
    }
}

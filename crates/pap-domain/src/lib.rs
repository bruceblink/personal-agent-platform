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
                | (Self::Admitted, Self::Queued)
                | (Self::Queued, Self::Running)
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
    pub state: TaskState,
}

impl Task {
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
    #[test]
    fn task_state_machine_rejects_terminal_revival() {
        let mut task = Task {
            id: Id::new("t1").unwrap(),
            security_domain: SecurityDomain::Personal,
            state: TaskState::Created,
        };
        for state in [
            TaskState::Admitted,
            TaskState::Queued,
            TaskState::Running,
            TaskState::Succeeded,
        ] {
            task.transition(state).unwrap();
        }
        assert!(task.transition(TaskState::Running).is_err());
    }
}

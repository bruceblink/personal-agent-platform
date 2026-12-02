use crate::{ActionId, DomainError, EvidenceId, RunId, TaskId};

/// Common lifecycle vocabulary; Task, Run and Action have distinct identities.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TaskState {
    Created,
    Admitted,
    Queued,
    Running,
    WaitingApproval,
    Suspended,
    Cancelling,
    Succeeded,
    Failed,
    Rejected,
    Cancelled,
    TimedOut,
    OutcomeUnknown,
}

impl TaskState {
    pub fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Created,
                Self::Admitted | Self::Rejected | Self::Cancelled
            ) | (Self::Admitted, Self::Queued | Self::Cancelled)
                | (Self::Queued, Self::Running | Self::Cancelled)
                | (
                    Self::Running,
                    Self::WaitingApproval
                        | Self::Suspended
                        | Self::Cancelling
                        | Self::Succeeded
                        | Self::Failed
                        | Self::TimedOut
                        | Self::OutcomeUnknown
                )
                | (
                    Self::WaitingApproval | Self::Suspended,
                    Self::Running | Self::Cancelling | Self::OutcomeUnknown
                )
                | (Self::Cancelling, Self::Cancelled | Self::OutcomeUnknown)
        )
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Rejected | Self::Cancelled | Self::TimedOut
        )
    }
}

/// An evidence reference supplied by the trusted executor/reconciler.
/// A reference is not a cryptographic attestation or proof that an OS action ran.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evidence {
    reference: EvidenceId,
    kind: EvidenceKind,
    subject: EvidenceSubject,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EvidenceSubject {
    Task(TaskId),
    Run(RunId),
    Action(ActionId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceKind {
    ResourcesReclaimed,
    VerifiedSuccess,
    VerifiedFailure,
}

impl Evidence {
    pub fn new(reference: EvidenceId, kind: EvidenceKind, subject: EvidenceSubject) -> Self {
        Self {
            reference,
            kind,
            subject,
        }
    }
    pub fn reference(&self) -> &EvidenceId {
        &self.reference
    }
    pub fn kind(&self) -> EvidenceKind {
        self.kind
    }
    pub fn subject(&self) -> &EvidenceSubject {
        &self.subject
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateTransition {
    pub revision: u64,
    pub from: TaskState,
    pub to: TaskState,
    pub evidence: Option<Evidence>,
}

/// A bounded journal whose persisted history must pass the same transition rules.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Lifecycle {
    state: TaskState,
    revision: u64,
    history: Vec<StateTransition>,
}

impl Lifecycle {
    pub(crate) fn new(state: TaskState) -> Self {
        Self {
            state,
            revision: 0,
            history: Vec::new(),
        }
    }

    /// Rebuild a snapshot by replaying validated events, never by trusting a
    /// persisted final state or revision. This does not authorize new execution.
    pub(crate) fn restore(
        initial: TaskState,
        subject: &EvidenceSubject,
        history: Vec<StateTransition>,
    ) -> Result<Self, DomainError> {
        if history.len() > 64 {
            return Err(DomainError::HistoryLimitExceeded);
        }
        let mut lifecycle = Self::new(initial);
        for event in history {
            let next_revision = lifecycle
                .revision
                .checked_add(1)
                .ok_or(DomainError::RevisionExhausted)?;
            if event.revision != next_revision || event.from != lifecycle.state {
                return Err(DomainError::InvalidHistory);
            }
            match &event.evidence {
                None => lifecycle.transition(lifecycle.revision, event.to)?,
                Some(evidence) => {
                    if evidence.subject() != subject {
                        return Err(DomainError::InvalidEvidence);
                    }
                    match evidence.kind() {
                        EvidenceKind::ResourcesReclaimed => {
                            lifecycle.confirm_cancel(lifecycle.revision, evidence.clone())?
                        }
                        EvidenceKind::VerifiedSuccess | EvidenceKind::VerifiedFailure => {
                            lifecycle.reconcile(lifecycle.revision, evidence.clone())?;
                        }
                    }
                }
            }
            // Evidence determines its target state. A contradictory persisted
            // target must fail instead of being silently corrected on restore.
            if lifecycle.history.last() != Some(&event) {
                return Err(DomainError::InvalidHistory);
            }
        }
        Ok(lifecycle)
    }

    pub(crate) fn state(&self) -> TaskState {
        self.state
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn history(&self) -> &[StateTransition] {
        &self.history
    }

    fn apply(
        &mut self,
        expected: u64,
        next: TaskState,
        evidence: Option<Evidence>,
    ) -> Result<(), DomainError> {
        if expected != self.revision {
            return Err(DomainError::StaleRevision);
        }
        if self.history.len() >= 64 {
            return Err(DomainError::HistoryLimitExceeded);
        }
        // Reserve three records for Cancelling -> OutcomeUnknown -> reconciliation.
        // Saturated normal activity must not prevent a stop or a verified close.
        if self.history.len() >= 61
            && !matches!(
                next,
                TaskState::Cancelling
                    | TaskState::Cancelled
                    | TaskState::OutcomeUnknown
                    | TaskState::Succeeded
                    | TaskState::Failed
                    | TaskState::Rejected
                    | TaskState::TimedOut
            )
        {
            return Err(DomainError::HistoryLimitExceeded);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(DomainError::RevisionExhausted)?;
        let event = StateTransition {
            revision,
            from: self.state,
            to: next,
            evidence,
        };
        self.history.push(event);
        self.state = next;
        self.revision = revision;
        Ok(())
    }

    pub(crate) fn transition(&mut self, expected: u64, next: TaskState) -> Result<(), DomainError> {
        if !self.state.can_transition_to(next) {
            return Err(DomainError::IllegalTransition {
                from: self.state,
                to: next,
            });
        }
        if self.state == TaskState::Cancelling && next == TaskState::Cancelled {
            return Err(DomainError::EvidenceRequired);
        }
        self.apply(expected, next, None)
    }

    pub(crate) fn confirm_cancel(
        &mut self,
        expected: u64,
        evidence: Evidence,
    ) -> Result<(), DomainError> {
        if self.state != TaskState::Cancelling {
            return Err(DomainError::WrongState);
        }
        if evidence.kind != EvidenceKind::ResourcesReclaimed {
            return Err(DomainError::InvalidEvidence);
        }
        self.apply(expected, TaskState::Cancelled, Some(evidence))
    }

    pub(crate) fn reconcile(
        &mut self,
        expected: u64,
        evidence: Evidence,
    ) -> Result<(), DomainError> {
        if self.state != TaskState::OutcomeUnknown {
            return Err(DomainError::WrongState);
        }
        let next = match evidence.kind {
            EvidenceKind::VerifiedSuccess => TaskState::Succeeded,
            EvidenceKind::VerifiedFailure => TaskState::Failed,
            _ => return Err(DomainError::InvalidEvidence),
        };
        self.apply(expected, next, Some(evidence))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Lifecycle {
        let mut state = Lifecycle::new(TaskState::Created);
        for next in [TaskState::Admitted, TaskState::Queued, TaskState::Running] {
            state.transition(state.revision(), next).unwrap();
        }
        state
    }

    #[test]
    fn admission_cannot_be_skipped_and_errors_leave_state_unchanged() {
        let mut state = Lifecycle::new(TaskState::Created);
        let before = state.clone();
        for next in [TaskState::Queued, TaskState::Running, TaskState::Succeeded] {
            assert!(state.transition(0, next).is_err());
            assert_eq!(state, before);
        }
        state.transition(0, TaskState::Admitted).unwrap();
        let before = state.clone();
        assert_eq!(
            state.transition(0, TaskState::Queued),
            Err(DomainError::StaleRevision)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn cancellation_before_execution_needs_no_executor_acknowledgement() {
        for end in [TaskState::Created, TaskState::Admitted, TaskState::Queued] {
            let mut state = Lifecycle::new(TaskState::Created);
            if end != TaskState::Created {
                state.transition(0, TaskState::Admitted).unwrap();
            }
            if end == TaskState::Queued {
                state.transition(1, TaskState::Queued).unwrap();
            }
            state
                .transition(state.revision(), TaskState::Cancelled)
                .unwrap();
            assert!(state
                .transition(state.revision(), TaskState::Running)
                .is_err());
        }
    }

    #[test]
    fn running_cancellation_requires_a_separate_acknowledgement() {
        let mut state = running();
        assert!(state.transition(3, TaskState::Cancelled).is_err());
        state.transition(3, TaskState::Cancelling).unwrap();
        assert_eq!(
            state.transition(4, TaskState::Cancelled),
            Err(DomainError::EvidenceRequired)
        );
        let bad = Evidence::new(
            EvidenceId::new("wrong").unwrap(),
            EvidenceKind::VerifiedSuccess,
            EvidenceSubject::Task(TaskId::new("task").unwrap()),
        );
        assert_eq!(
            state.confirm_cancel(4, bad),
            Err(DomainError::InvalidEvidence)
        );
        let evidence = Evidence::new(
            EvidenceId::new("executor-exit").unwrap(),
            EvidenceKind::ResourcesReclaimed,
            EvidenceSubject::Task(TaskId::new("task").unwrap()),
        );
        state.confirm_cancel(4, evidence.clone()).unwrap();
        assert_eq!(state.state(), TaskState::Cancelled);
        assert_eq!(
            state.history().last().unwrap().evidence.as_ref(),
            Some(&evidence)
        );
    }

    #[test]
    fn unknown_outcome_only_closes_through_explicit_reconciliation() {
        for kind in [EvidenceKind::VerifiedSuccess, EvidenceKind::VerifiedFailure] {
            let mut state = running();
            state.transition(3, TaskState::OutcomeUnknown).unwrap();
            assert!(state.transition(4, TaskState::Succeeded).is_err());
            assert!(state.transition(4, TaskState::Queued).is_err());
            state
                .reconcile(
                    4,
                    Evidence::new(
                        EvidenceId::new("verified-result").unwrap(),
                        kind,
                        EvidenceSubject::Task(TaskId::new("task").unwrap()),
                    ),
                )
                .unwrap();
            assert!(state.state().is_terminal());
            assert_eq!(state.history().len(), 5);
        }
    }

    #[test]
    fn terminal_outcomes_reject_late_events_and_revival() {
        for end in [TaskState::Succeeded, TaskState::Failed, TaskState::TimedOut] {
            let mut state = running();
            state.transition(3, end).unwrap();
            let before = state.clone();
            for next in [
                TaskState::Succeeded,
                TaskState::Cancelled,
                TaskState::Running,
                TaskState::OutcomeUnknown,
            ] {
                assert!(state.transition(4, next).is_err());
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn waiting_and_suspension_are_bounded_and_versioned() {
        let mut state = running();
        for next in [
            TaskState::WaitingApproval,
            TaskState::Running,
            TaskState::Suspended,
            TaskState::Running,
        ] {
            state.transition(state.revision(), next).unwrap();
        }
        while state.history().len() < 61 {
            let next = if state.state() == TaskState::Running {
                TaskState::Suspended
            } else {
                TaskState::Running
            };
            state.transition(state.revision(), next).unwrap();
        }
        let before = state.clone();
        let next = if state.state() == TaskState::Running {
            TaskState::Suspended
        } else {
            TaskState::Running
        };
        assert_eq!(
            state.transition(state.revision(), next),
            Err(DomainError::HistoryLimitExceeded)
        );
        assert_eq!(state, before);
        state
            .transition(state.revision(), TaskState::Cancelling)
            .unwrap();
        let mut confirmed = state.clone();
        confirmed
            .confirm_cancel(
                confirmed.revision(),
                Evidence::new(
                    EvidenceId::new("cancel-at-capacity").unwrap(),
                    EvidenceKind::ResourcesReclaimed,
                    EvidenceSubject::Task(TaskId::new("task").unwrap()),
                ),
            )
            .unwrap();
        assert_eq!(confirmed.state(), TaskState::Cancelled);
        state
            .transition(state.revision(), TaskState::OutcomeUnknown)
            .unwrap();
        state
            .reconcile(
                state.revision(),
                Evidence::new(
                    EvidenceId::new("reconcile-at-capacity").unwrap(),
                    EvidenceKind::VerifiedFailure,
                    EvidenceSubject::Task(TaskId::new("task").unwrap()),
                ),
            )
            .unwrap();
        assert_eq!(state.state(), TaskState::Failed);
        assert_eq!(state.history().len(), 64);
    }

    #[test]
    fn restore_rejects_corrupt_revisions_sources_and_terminal_revival() {
        let subject = EvidenceSubject::Task(TaskId::new("task").unwrap());
        let mut state = running();
        state.transition(3, TaskState::Succeeded).unwrap();
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, state.history().to_vec()),
            Ok(state.clone())
        );
        for revision in [0, 1, 3, u64::MAX] {
            let mut history = state.history().to_vec();
            history[1].revision = revision;
            assert_eq!(
                Lifecycle::restore(TaskState::Created, &subject, history),
                Err(DomainError::InvalidHistory)
            );
        }
        let mut history = state.history().to_vec();
        history[1].from = TaskState::Created;
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, history),
            Err(DomainError::InvalidHistory)
        );
        let mut history = state.history().to_vec();
        history[0].to = TaskState::Running;
        assert!(Lifecycle::restore(TaskState::Created, &subject, history).is_err());
        let mut history = state.history().to_vec();
        history.push(StateTransition {
            revision: 5,
            from: TaskState::Succeeded,
            to: TaskState::Running,
            evidence: None,
        });
        assert!(Lifecycle::restore(TaskState::Created, &subject, history).is_err());
    }

    #[test]
    fn restore_rejects_missing_misbound_and_contradictory_evidence() {
        let subject = EvidenceSubject::Task(TaskId::new("task").unwrap());
        let mut state = running();
        state.transition(3, TaskState::Cancelling).unwrap();
        state
            .confirm_cancel(
                4,
                Evidence::new(
                    EvidenceId::new("reclaimed").unwrap(),
                    EvidenceKind::ResourcesReclaimed,
                    subject.clone(),
                ),
            )
            .unwrap();
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, state.history().to_vec()),
            Ok(state.clone())
        );
        let mut history = state.history().to_vec();
        history.last_mut().unwrap().evidence = None;
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, history),
            Err(DomainError::EvidenceRequired)
        );
        for wrong_subject in [
            EvidenceSubject::Task(TaskId::new("other").unwrap()),
            EvidenceSubject::Run(RunId::new("task").unwrap()),
        ] {
            let mut history = state.history().to_vec();
            history.last_mut().unwrap().evidence = Some(Evidence::new(
                EvidenceId::new("reclaimed").unwrap(),
                EvidenceKind::ResourcesReclaimed,
                wrong_subject,
            ));
            assert_eq!(
                Lifecycle::restore(TaskState::Created, &subject, history),
                Err(DomainError::InvalidEvidence)
            );
        }
        let mut history = state.history().to_vec();
        history.last_mut().unwrap().to = TaskState::Failed;
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, history),
            Err(DomainError::InvalidHistory)
        );
        let mut history = state.history().to_vec();
        history.last_mut().unwrap().evidence = Some(Evidence::new(
            EvidenceId::new("wrong-kind").unwrap(),
            EvidenceKind::VerifiedSuccess,
            subject.clone(),
        ));
        assert!(Lifecycle::restore(TaskState::Created, &subject, history).is_err());
    }

    #[test]
    fn restore_reconciliation_requires_matching_verified_result() {
        let subject = EvidenceSubject::Task(TaskId::new("task").unwrap());
        for kind in [EvidenceKind::VerifiedSuccess, EvidenceKind::VerifiedFailure] {
            let mut state = running();
            state.transition(3, TaskState::OutcomeUnknown).unwrap();
            state
                .reconcile(
                    4,
                    Evidence::new(EvidenceId::new("verified").unwrap(), kind, subject.clone()),
                )
                .unwrap();
            assert_eq!(
                Lifecycle::restore(TaskState::Created, &subject, state.history().to_vec()),
                Ok(state.clone())
            );
            let mut history = state.history().to_vec();
            history.last_mut().unwrap().evidence = None;
            assert!(Lifecycle::restore(TaskState::Created, &subject, history).is_err());
            let mut history = state.history().to_vec();
            history.last_mut().unwrap().to = if kind == EvidenceKind::VerifiedSuccess {
                TaskState::Failed
            } else {
                TaskState::Succeeded
            };
            assert_eq!(
                Lifecycle::restore(TaskState::Created, &subject, history),
                Err(DomainError::InvalidHistory)
            );
        }
    }

    #[test]
    fn restore_preserves_history_limit_and_reserved_closure_capacity() {
        let subject = EvidenceSubject::Task(TaskId::new("task").unwrap());
        let mut state = running();
        while state.history().len() < 61 {
            let next = if state.state() == TaskState::Running {
                TaskState::Suspended
            } else {
                TaskState::Running
            };
            state.transition(state.revision(), next).unwrap();
        }
        let mut invalid = state.history().to_vec();
        invalid.push(StateTransition {
            revision: 62,
            from: TaskState::Running,
            to: TaskState::Suspended,
            evidence: None,
        });
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, invalid),
            Err(DomainError::HistoryLimitExceeded)
        );
        state.transition(61, TaskState::Cancelling).unwrap();
        state.transition(62, TaskState::OutcomeUnknown).unwrap();
        state
            .reconcile(
                63,
                Evidence::new(
                    EvidenceId::new("verified-at-limit").unwrap(),
                    EvidenceKind::VerifiedFailure,
                    subject.clone(),
                ),
            )
            .unwrap();
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, state.history().to_vec()),
            Ok(state.clone())
        );
        let mut excessive = state.history().to_vec();
        excessive.push(state.history().last().unwrap().clone());
        assert_eq!(
            Lifecycle::restore(TaskState::Created, &subject, excessive),
            Err(DomainError::HistoryLimitExceeded)
        );
    }
}

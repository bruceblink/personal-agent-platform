//! Application contracts for a durable, synthetic-only single-action runtime.
//!
//! Store implementations and callers are trusted host components. None of these
//! control-plane operations are model tools. Authorization contexts stay in
//! memory and are issued afresh when a queued task is claimed after a restart.

use crate::{MockCompletion, MockExecution, MockHarness, MockRequest, MockTimeline, RunOutcome};
use pap_domain::{
    Action, ActionId, AdmissionSnapshot, Agent, AgentId, AuthorizationError, AuthorizedContext,
    DomainError, Evidence, EvidenceId, EvidenceKind, EvidenceSubject, GrantId, Policy, ResourceId,
    Run, RunId, SecurityDomain, Session, SessionId, Task, TaskId, TaskState,
};
use std::fmt;

/// Persisted host limits. Opening an existing store with different limits fails.
/// Total task capacity also bounds retained histories and the pending outbox:
/// each of three entity histories has at most 64 transitions. No ID is recycled.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StoreLimits {
    pub max_agents: u32,
    pub max_tasks: u32,
    pub max_queued: u32,
    pub max_active: u32,
    pub max_reserved_cost_microunits: u64,
}

impl Default for StoreLimits {
    fn default() -> Self {
        Self {
            max_agents: 64,
            max_tasks: 10_000,
            max_queued: 256,
            max_active: 4,
            max_reserved_cost_microunits: 1_000_000,
        }
    }
}

impl StoreLimits {
    pub fn validate(self) -> Result<Self, StoreError> {
        if self.max_agents == 0
            || self.max_tasks == 0
            || self.max_queued == 0
            || self.max_active == 0
            || self.max_queued > self.max_tasks
            || self.max_active > self.max_tasks
            || self.max_reserved_cost_microunits > i64::MAX as u64
        {
            return Err(StoreError::InvalidInput);
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    Domain(DomainError),
    Authorization(AuthorizationError),
    NotFound,
    Conflict,
    Capacity,
    InvalidInput,
    CorruptData,
    UnsupportedSchema,
    ConfigurationMismatch,
    Busy,
    Storage(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for StoreError {}
impl From<DomainError> for StoreError {
    fn from(value: DomainError) -> Self {
        Self::Domain(value)
    }
}
impl From<AuthorizationError> for StoreError {
    fn from(value: AuthorizationError) -> Self {
        Self::Authorization(value)
    }
}

/// TaskId is the submission idempotency key. The entire immutable request must
/// match on reuse. A different payload under the same ID is a conflict.
#[derive(Clone, Eq, PartialEq)]
pub struct TaskSubmission {
    pub agent_id: AgentId,
    pub session_id: SessionId,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub action_id: ActionId,
    pub grant_id: GrantId,
    pub capability_version: u32,
    pub resource: ResourceId,
    pub request: MockRequest,
    /// Reservation, not billing or a model-supplied estimate. Set by the host.
    pub estimated_cost_microunits: u64,
}

impl fmt::Debug for TaskSubmission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskSubmission")
            .field("task_id", &self.task_id)
            .field("agent_id", &self.agent_id)
            .finish_non_exhaustive()
    }
}

/// An authoritative persisted snapshot; mutable copies are not write authority.
#[derive(Clone)]
pub struct TaskRecord {
    pub agent: Agent,
    pub session: Session,
    pub task: Task,
    pub run: Run,
    pub action: Action,
    pub grant_id: GrantId,
    pub request: MockRequest,
    pub estimated_cost_microunits: u64,
    pub execution: Option<MockExecution>,
}

impl fmt::Debug for TaskRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskRecord")
            .field("task_id", self.task.id())
            .field("state", &self.task.state())
            .field("revision", &self.task.revision())
            .finish_non_exhaustive()
    }
}

impl TaskRecord {
    pub fn queued(agent: Agent, input: TaskSubmission) -> Result<Self, StoreError> {
        if agent.id() != &input.agent_id
            || agent.domain() != SecurityDomain::Sandbox
            || !input.resource.as_str().starts_with("synthetic:")
            || input.estimated_cost_microunits > i64::MAX as u64
            || input.request.work_ms > i64::MAX as u64
        {
            return Err(StoreError::InvalidInput);
        }
        let arguments = input.request.canonical_arguments()?;
        let session = Session::new(input.session_id, &agent);
        let mut task = Task::new(input.task_id, &agent);
        task.transition(0, TaskState::Admitted)?;
        task.transition(1, TaskState::Queued)?;
        let run = Run::new(input.run_id, &task, &session)?;
        let action = Action::new(
            input.action_id,
            &run,
            input.request.capability.clone(),
            input.capability_version,
            input.resource,
            arguments,
        )?;
        Ok(Self {
            agent,
            session,
            task,
            run,
            action,
            grant_id: input.grant_id,
            request: input.request,
            estimated_cost_microunits: input.estimated_cost_microunits,
            execution: None,
        })
    }

    pub fn matches_submission(&self, input: &TaskSubmission) -> bool {
        self.agent.id() == &input.agent_id
            && self.session.id() == &input.session_id
            && self.task.id() == &input.task_id
            && self.run.id() == &input.run_id
            && self.action.id() == &input.action_id
            && self.grant_id == input.grant_id
            && self.action.invocation().capability_version() == input.capability_version
            && self.action.invocation().resource() == &input.resource
            && self.request == input.request
            && self.estimated_cost_microunits == input.estimated_cost_microunits
    }

    pub fn start(&mut self) -> Result<(), StoreError> {
        self.action
            .validate_ready(&self.task, &self.run, &self.session)?;
        let mut next = self.clone();
        next.task
            .transition(next.task.revision(), TaskState::Running)?;
        next.run
            .transition(next.run.revision(), TaskState::Running)?;
        for state in [TaskState::Admitted, TaskState::Queued, TaskState::Running] {
            next.action.transition(next.action.revision(), state)?;
        }
        *self = next;
        Ok(())
    }

    /// Cancelling is an intent; it is not an acknowledgement of resource cleanup.
    pub fn request_cancel(&mut self) -> Result<(), StoreError> {
        let target = match self.task.state() {
            TaskState::Queued => TaskState::Cancelled,
            TaskState::Running => TaskState::Cancelling,
            TaskState::Cancelling => return Ok(()),
            state if state.is_terminal() => return Ok(()),
            _ => return Err(StoreError::Conflict),
        };
        let mut next = self.clone();
        next.task.transition(next.task.revision(), target)?;
        next.run.transition(next.run.revision(), target)?;
        next.action.transition(next.action.revision(), target)?;
        *self = next;
        Ok(())
    }

    pub fn mark_unknown(&mut self) -> Result<(), StoreError> {
        let mut next = self.clone();
        next.task
            .transition(next.task.revision(), TaskState::OutcomeUnknown)?;
        next.run
            .transition(next.run.revision(), TaskState::OutcomeUnknown)?;
        next.action
            .transition(next.action.revision(), TaskState::OutcomeUnknown)?;
        next.execution = None;
        *self = next;
        Ok(())
    }

    /// This is only evidence for an in-process simulator that owns no OS work.
    /// A production adapter must provide its own separately verified evidence.
    pub fn finish_mock(&mut self, mut execution: MockExecution) -> Result<(), StoreError> {
        let mut next = self.clone();
        if next.task.state() == TaskState::Cancelling {
            execution.outcome = RunOutcome::Cancelled;
        } else if next.task.state() != TaskState::Running {
            return Err(StoreError::Conflict);
        }
        let target = match execution.outcome {
            RunOutcome::Succeeded { .. } => TaskState::Succeeded,
            RunOutcome::TimedOut => TaskState::TimedOut,
            RunOutcome::Cancelled => TaskState::Cancelling,
            _ => TaskState::Failed,
        };
        if next.task.state() != target {
            next.task.transition(next.task.revision(), target)?;
            next.run.transition(next.run.revision(), target)?;
            next.action.transition(next.action.revision(), target)?;
        }
        if target == TaskState::Cancelling {
            let reference = EvidenceId::new("mock:no-execution-resources")?;
            let subjects = next.subjects();
            next.task.confirm_cancel(
                next.task.revision(),
                Evidence::new(
                    reference.clone(),
                    EvidenceKind::ResourcesReclaimed,
                    subjects[0].clone(),
                ),
            )?;
            next.run.confirm_cancel(
                next.run.revision(),
                Evidence::new(
                    reference.clone(),
                    EvidenceKind::ResourcesReclaimed,
                    subjects[1].clone(),
                ),
            )?;
            next.action.confirm_cancel(
                next.action.revision(),
                Evidence::new(
                    reference,
                    EvidenceKind::ResourcesReclaimed,
                    subjects[2].clone(),
                ),
            )?;
        }
        next.execution = Some(execution);
        *self = next;
        Ok(())
    }

    pub fn subjects(&self) -> [EvidenceSubject; 3] {
        [
            EvidenceSubject::Task(self.task.id().clone()),
            EvidenceSubject::Run(self.run.id().clone()),
            EvidenceSubject::Action(self.action.id().clone()),
        ]
    }

    pub fn reconcile(&mut self, evidence: &Reconciliation) -> Result<(), StoreError> {
        let subjects = self.subjects();
        let kind = evidence.results[0].kind();
        if !matches!(
            kind,
            EvidenceKind::VerifiedSuccess | EvidenceKind::VerifiedFailure
        ) {
            return Err(DomainError::InvalidEvidence.into());
        }
        for (index, subject) in subjects.iter().enumerate() {
            if evidence.results[index].kind() != kind
                || evidence.results[index].subject() != subject
                || evidence.reclaimed[index].kind() != EvidenceKind::ResourcesReclaimed
                || evidence.reclaimed[index].subject() != subject
            {
                return Err(DomainError::InvalidEvidence.into());
            }
        }
        let mut next = self.clone();
        next.task
            .reconcile(next.task.revision(), evidence.results[0].clone())?;
        next.run
            .reconcile(next.run.revision(), evidence.results[1].clone())?;
        next.action
            .reconcile(next.action.revision(), evidence.results[2].clone())?;
        // Verified outcome alone does not fabricate an output or elapsed time.
        next.execution = None;
        *self = next;
        Ok(())
    }
}

/// Explicit trusted reconciliation must attest both result and resource cleanup.
/// Array order is Task, Run, Action. References must be persisted with the close.
#[derive(Clone, Debug)]
pub struct Reconciliation {
    pub results: [Evidence; 3],
    pub reclaimed: [Evidence; 3],
}

/// Durable generation fences result writes after recovery. It cannot stop a
/// running process; recovery requires the host to stop the previous executor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimTicket {
    pub task_id: TaskId,
    pub generation: u64,
}

#[derive(Debug)]
pub struct ClaimedTask {
    pub ticket: ClaimTicket,
    pub record: TaskRecord,
    pub context: AuthorizedContext,
    pub load: AdmissionSnapshot,
}

/// Infrastructure implements atomic claim/finish. It must re-read authoritative
/// records, enforce immutable IDs, and couple every transition with its Outbox.
pub trait TaskStore {
    fn claim_next(
        &mut self,
        policy: &Policy,
        now_ms: u64,
    ) -> Result<Option<ClaimedTask>, StoreError>;
    fn claim_state(&mut self, ticket: &ClaimTicket) -> Result<TaskState, StoreError>;
    fn complete_mock(
        &mut self,
        ticket: &ClaimTicket,
        execution: MockExecution,
    ) -> Result<TaskRecord, StoreError>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MockControl {
    pub now_ms: u64,
    pub timeline: MockTimeline,
    pub completion: MockCompletion,
}

/// The durable claim is committed before the simulator is called. No database
/// transaction spans execution. Lost results remain claimed for explicit recovery.
pub fn execute_next<S: TaskStore>(
    store: &mut S,
    policy: &mut Policy,
    control: MockControl,
) -> Result<Option<TaskRecord>, StoreError> {
    let Some(claim) = store.claim_next(policy, control.now_ms)? else {
        return Ok(None);
    };
    execute_claim(store, policy, claim, control).map(Some)
}

pub fn execute_claim<S: TaskStore>(
    store: &mut S,
    policy: &mut Policy,
    claim: ClaimedTask,
    control: MockControl,
) -> Result<TaskRecord, StoreError> {
    let invocation = claim.record.action.invocation();
    if claim.ticket.task_id != *claim.record.task.id()
        || claim.ticket.task_id != *invocation.task_id()
        || invocation.run_id() != claim.record.run.id()
        || invocation.session_id() != claim.record.session.id()
        || invocation.agent_id() != claim.record.agent.id()
        || claim.record.run.task_id() != claim.record.task.id()
        || claim.record.run.session_id() != claim.record.session.id()
        || claim.record.task.agent_id() != claim.record.agent.id()
        || claim.record.run.agent_id() != claim.record.agent.id()
        || claim.record.session.agent_id() != claim.record.agent.id()
        || invocation.domain() != claim.record.agent.domain()
        || claim.record.task.domain() != claim.record.agent.domain()
        || claim.record.run.domain() != claim.record.agent.domain()
        || claim.record.session.domain() != claim.record.agent.domain()
    {
        return Err(StoreError::CorruptData);
    }
    let state = match store.claim_state(&claim.ticket) {
        Ok(state) => state,
        Err(error @ StoreError::Authorization(_))
        | Err(error @ StoreError::Domain(DomainError::SessionClosed)) => {
            store.complete_mock(
                &claim.ticket,
                MockExecution {
                    outcome: RunOutcome::RejectedUnauthorized,
                    elapsed_ms: 0,
                },
            )?;
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    if state == TaskState::Cancelling {
        return store.complete_mock(
            &claim.ticket,
            MockExecution {
                outcome: RunOutcome::Cancelled,
                elapsed_ms: 0,
            },
        );
    }
    if state != TaskState::Running {
        return Err(StoreError::Conflict);
    }
    if claim.record.action.invocation().arguments()
        != &claim.record.request.canonical_arguments()?
        || claim.record.action.invocation().capability() != &claim.record.request.capability
    {
        return Err(StoreError::CorruptData);
    }
    let budget = match policy.consume(
        claim.context,
        claim.record.action.invocation(),
        control.now_ms,
        claim.load,
    ) {
        Ok(budget) => budget,
        Err(error) => {
            // The committed claim is an intent, not proof that work ran. This
            // branch is known not to have invoked the simulator, so close it
            // atomically instead of leaking the agent slot until recovery.
            store.complete_mock(
                &claim.ticket,
                MockExecution {
                    outcome: RunOutcome::RejectedUnauthorized,
                    elapsed_ms: 0,
                },
            )?;
            return Err(error.into());
        }
    };
    let execution = MockHarness::new(
        vec![claim.record.request.capability.clone()],
        budget.execution_budget(),
    )
    .run_with_completion(claim.record.request, control.timeline, control.completion);
    store.complete_mock(&claim.ticket, execution)
}

/// Stable event IDs support at-least-once delivery and idempotent consumers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredEvent {
    pub id: u64,
    pub task_id: TaskId,
    pub subject: EvidenceSubject,
    pub transition: pap_domain::StateTransition,
}

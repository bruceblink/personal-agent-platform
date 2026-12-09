use crate::{MockCompletion, MockExecution, MockHarness, MockRequest, MockTimeline, RunOutcome};
use pap_domain::{
    Action, ActionId, AdmissionSnapshot, AgentId, AuthorizationError, AuthorizedContext,
    CapabilityId, DomainError, Evidence, EvidenceId, EvidenceKind, EvidenceSubject, Policy,
    ResourceId, Run, RunId, SecurityDomain, Session, SessionId, Task, TaskId, TaskState,
};

/// The host holds these current records exclusively during synchronous dispatch.
pub struct ExecutionEntities<'a> {
    pub session: &'a Session,
    pub task: &'a mut Task,
    pub run: &'a mut Run,
    pub action: &'a mut Action,
}

/// Trusted clock, admission snapshot and synthetic fault driver.
/// These values must not be taken from an Agent's request.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct DispatchControl {
    pub now_ms: u64,
    pub load: AdmissionSnapshot,
    pub timeline: MockTimeline,
    pub completion: MockCompletion,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DispatchError {
    Domain(DomainError),
    Authorization(AuthorizationError),
    RequestMismatch,
}

impl From<DomainError> for DispatchError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}
impl From<AuthorizationError> for DispatchError {
    fn from(error: AuthorizationError) -> Self {
        Self::Authorization(error)
    }
}

/// Synthetic result with entity correlation; no request arguments are retained.
/// Resource reclamation here means the Mock allocated no execution resources.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DispatchReport {
    pub agent_id: AgentId,
    pub session_id: SessionId,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub action_id: ActionId,
    pub domain: SecurityDomain,
    pub capability: CapabilityId,
    pub resource: ResourceId,
    pub execution: MockExecution,
    pub task_state: TaskState,
    pub run_state: TaskState,
    pub action_state: TaskState,
}

/// Phase 0's one-action, side-effect-free execution boundary.
/// The only budget and capability allowance come from the consumed context.
/// The low-level MockHarness is a test simulator, not an authorization boundary.
pub fn dispatch_mock(
    policy: &mut Policy,
    context: AuthorizedContext,
    entities: ExecutionEntities<'_>,
    request: MockRequest,
    control: DispatchControl,
) -> Result<DispatchReport, DispatchError> {
    entities
        .action
        .validate_ready(entities.task, entities.run, entities.session)?;
    let invocation = entities.action.invocation();
    if request.capability != *invocation.capability()
        || request.canonical_arguments()? != *invocation.arguments()
    {
        return Err(DispatchError::RequestMismatch);
    }

    let capability = invocation.capability().clone();
    dispatch_authorized(policy, context, entities, control, |budget| {
        MockHarness::new(vec![capability], budget.execution_budget()).run_with_completion(
            request,
            control.timeline,
            control.completion,
        )
    })
}

// The callback is crate-private and only called by trusted synthetic dispatchers.
pub(crate) fn dispatch_authorized(
    policy: &mut Policy,
    context: AuthorizedContext,
    entities: ExecutionEntities<'_>,
    control: DispatchControl,
    execute: impl FnOnce(pap_domain::ResourceBudget) -> MockExecution,
) -> Result<DispatchReport, DispatchError> {
    entities
        .action
        .validate_ready(entities.task, entities.run, entities.session)?;
    let invocation = entities.action.invocation();

    // Stage state changes so rejected admission never partially changes records.
    let mut task = entities.task.clone();
    let mut run = entities.run.clone();
    let mut action = entities.action.clone();
    task.transition(task.revision(), TaskState::Running)?;
    run.transition(run.revision(), TaskState::Running)?;
    for state in [TaskState::Admitted, TaskState::Queued, TaskState::Running] {
        action.transition(action.revision(), state)?;
    }

    let budget = policy.consume(context, invocation, control.now_ms, control.load)?;
    let execution = execute(budget);
    let state = match execution.outcome {
        RunOutcome::Succeeded { .. } => TaskState::Succeeded,
        RunOutcome::TimedOut => TaskState::TimedOut,
        RunOutcome::Cancelled => TaskState::Cancelling,
        RunOutcome::Failed | RunOutcome::OutputLimitExceeded | RunOutcome::RejectedUnauthorized => {
            TaskState::Failed
        }
    };
    task.transition(task.revision(), state)?;
    run.transition(run.revision(), state)?;
    action.transition(action.revision(), state)?;
    if state == TaskState::Cancelling {
        // This evidence has synthetic scope. It is never used for real OS work.
        let reference = EvidenceId::new("mock:no-execution-resources")?;
        task.confirm_cancel(
            task.revision(),
            Evidence::new(
                reference.clone(),
                EvidenceKind::ResourcesReclaimed,
                EvidenceSubject::Task(task.id().clone()),
            ),
        )?;
        run.confirm_cancel(
            run.revision(),
            Evidence::new(
                reference.clone(),
                EvidenceKind::ResourcesReclaimed,
                EvidenceSubject::Run(run.id().clone()),
            ),
        )?;
        action.confirm_cancel(
            action.revision(),
            Evidence::new(
                reference,
                EvidenceKind::ResourcesReclaimed,
                EvidenceSubject::Action(action.id().clone()),
            ),
        )?;
    }
    let report = DispatchReport {
        agent_id: invocation.agent_id().clone(),
        session_id: invocation.session_id().clone(),
        task_id: invocation.task_id().clone(),
        run_id: invocation.run_id().clone(),
        action_id: invocation.action_id().clone(),
        domain: invocation.domain(),
        capability: invocation.capability().clone(),
        resource: invocation.resource().clone(),
        execution,
        task_state: task.state(),
        run_state: run.state(),
        action_state: action.state(),
    };
    *entities.task = task;
    *entities.run = run;
    *entities.action = action;
    Ok(report)
}

#[cfg(test)]
mod tests;

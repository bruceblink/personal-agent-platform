use crate::{
    lifecycle::Lifecycle, ActionId, AgentId, Arguments, CapabilityId, DomainError, Evidence,
    EvidenceSubject, ResourceId, RunId, SecurityDomain, SessionId, StateTransition, TaskId,
    TaskState,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Agent {
    id: AgentId,
    name: String,
    domain: SecurityDomain,
}

impl Agent {
    pub fn new(
        id: AgentId,
        name: impl Into<String>,
        domain: SecurityDomain,
    ) -> Result<Self, DomainError> {
        let name = name.into();
        if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            return Err(DomainError::InvalidName);
        }
        Ok(Self { id, name, domain })
    }
    pub fn id(&self) -> &AgentId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn domain(&self) -> SecurityDomain {
        self.domain
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    id: SessionId,
    agent_id: AgentId,
    domain: SecurityDomain,
    open: Arc<AtomicBool>,
}

impl PartialEq for Session {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.agent_id == other.agent_id
            && self.domain == other.domain
            && Arc::ptr_eq(&self.open, &other.open)
    }
}
impl Eq for Session {}

impl Session {
    pub fn new(id: SessionId, agent: &Agent) -> Self {
        Self {
            id,
            agent_id: agent.id.clone(),
            domain: agent.domain,
            open: Arc::new(AtomicBool::new(true)),
        }
    }
    pub fn id(&self) -> &SessionId {
        &self.id
    }
    pub fn agent_id(&self) -> &AgentId {
        &self.agent_id
    }
    pub fn domain(&self) -> SecurityDomain {
        self.domain
    }
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }
    pub fn close(&mut self) {
        self.open.store(false, Ordering::Release);
    }
}

macro_rules! lifecycle_methods {
    ($subject:ident) => {
        pub fn state(&self) -> TaskState {
            self.lifecycle.state()
        }
        pub fn revision(&self) -> u64 {
            self.lifecycle.revision()
        }
        pub fn history(&self) -> &[StateTransition] {
            self.lifecycle.history()
        }
        pub fn transition(&mut self, expected: u64, next: TaskState) -> Result<(), DomainError> {
            self.lifecycle.transition(expected, next)
        }
        pub fn confirm_cancel(
            &mut self,
            expected: u64,
            evidence: Evidence,
        ) -> Result<(), DomainError> {
            if evidence.subject() != &EvidenceSubject::$subject(self.id().clone()) {
                return Err(DomainError::InvalidEvidence);
            }
            self.lifecycle.confirm_cancel(expected, evidence)
        }
        pub fn reconcile(&mut self, expected: u64, evidence: Evidence) -> Result<(), DomainError> {
            if evidence.subject() != &EvidenceSubject::$subject(self.id().clone()) {
                return Err(DomainError::InvalidEvidence);
            }
            self.lifecycle.reconcile(expected, evidence)
        }
    };
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Task {
    id: TaskId,
    agent_id: AgentId,
    domain: SecurityDomain,
    lifecycle: Lifecycle,
}

impl Task {
    pub fn new(id: TaskId, agent: &Agent) -> Self {
        Self {
            id,
            agent_id: agent.id.clone(),
            domain: agent.domain,
            lifecycle: Lifecycle::new(TaskState::Created),
        }
    }

    /// Restore a historical snapshot from its complete, validated journal.
    /// The trusted storage layer must verify its persisted owner and domain.
    pub fn restore(
        id: TaskId,
        agent: &Agent,
        history: Vec<StateTransition>,
    ) -> Result<Self, DomainError> {
        let lifecycle = Lifecycle::restore(
            TaskState::Created,
            &EvidenceSubject::Task(id.clone()),
            history,
        )?;
        Ok(Self {
            id,
            agent_id: agent.id.clone(),
            domain: agent.domain,
            lifecycle,
        })
    }

    pub fn id(&self) -> &TaskId {
        &self.id
    }
    pub fn agent_id(&self) -> &AgentId {
        &self.agent_id
    }
    pub fn domain(&self) -> SecurityDomain {
        self.domain
    }
    lifecycle_methods!(Task);
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    id: RunId,
    task_id: TaskId,
    session_id: SessionId,
    agent_id: AgentId,
    domain: SecurityDomain,
    lifecycle: Lifecycle,
}

impl Run {
    pub fn new(id: RunId, task: &Task, session: &Session) -> Result<Self, DomainError> {
        if !session.is_open() {
            return Err(DomainError::SessionClosed);
        }
        if task.agent_id != session.agent_id || task.domain != session.domain {
            return Err(DomainError::RelationshipMismatch);
        }
        if task.state() != TaskState::Queued {
            return Err(DomainError::WrongState);
        }
        Ok(Self {
            id,
            task_id: task.id.clone(),
            session_id: session.id.clone(),
            agent_id: task.agent_id.clone(),
            domain: task.domain,
            lifecycle: Lifecycle::new(TaskState::Queued),
        })
    }

    /// Restore an existing run, including terminal parents or closed sessions.
    /// This is a snapshot operation, not permission to create or retry a run.
    pub fn restore(
        id: RunId,
        task: &Task,
        session: &Session,
        history: Vec<StateTransition>,
    ) -> Result<Self, DomainError> {
        if task.agent_id != session.agent_id || task.domain != session.domain {
            return Err(DomainError::RelationshipMismatch);
        }
        let lifecycle = Lifecycle::restore(
            TaskState::Queued,
            &EvidenceSubject::Run(id.clone()),
            history,
        )?;
        Ok(Self {
            id,
            task_id: task.id.clone(),
            session_id: session.id.clone(),
            agent_id: task.agent_id.clone(),
            domain: task.domain,
            lifecycle,
        })
    }

    pub fn id(&self) -> &RunId {
        &self.id
    }
    pub fn task_id(&self) -> &TaskId {
        &self.task_id
    }
    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }
    pub fn agent_id(&self) -> &AgentId {
        &self.agent_id
    }
    pub fn domain(&self) -> SecurityDomain {
        self.domain
    }
    lifecycle_methods!(Run);
}

/// A complete immutable invocation. Its arguments never appear in Debug output.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invocation {
    agent_id: AgentId,
    session_id: SessionId,
    task_id: TaskId,
    run_id: RunId,
    action_id: ActionId,
    domain: SecurityDomain,
    capability: CapabilityId,
    capability_version: u32,
    resource: ResourceId,
    arguments: Arguments,
}

impl Invocation {
    pub fn agent_id(&self) -> &AgentId {
        &self.agent_id
    }
    pub fn session_id(&self) -> &SessionId {
        &self.session_id
    }
    pub fn task_id(&self) -> &TaskId {
        &self.task_id
    }
    pub fn run_id(&self) -> &RunId {
        &self.run_id
    }
    pub fn action_id(&self) -> &ActionId {
        &self.action_id
    }
    pub fn domain(&self) -> SecurityDomain {
        self.domain
    }
    pub fn capability(&self) -> &CapabilityId {
        &self.capability
    }
    pub fn capability_version(&self) -> u32 {
        self.capability_version
    }
    pub fn resource(&self) -> &ResourceId {
        &self.resource
    }
    pub fn arguments(&self) -> &Arguments {
        &self.arguments
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Action {
    invocation: Invocation,
    lifecycle: Lifecycle,
}

impl Action {
    pub fn new(
        id: ActionId,
        run: &Run,
        capability: CapabilityId,
        capability_version: u32,
        resource: ResourceId,
        arguments: Arguments,
    ) -> Result<Self, DomainError> {
        if run.state() != TaskState::Queued {
            return Err(DomainError::WrongState);
        }
        Self::restore(
            id,
            run,
            capability,
            capability_version,
            resource,
            arguments,
            Vec::new(),
        )
    }

    /// Restore an existing action independently of its parent's current state.
    /// Its immutable invocation is bound to the supplied authoritative run.
    pub fn restore(
        id: ActionId,
        run: &Run,
        capability: CapabilityId,
        capability_version: u32,
        resource: ResourceId,
        arguments: Arguments,
        history: Vec<StateTransition>,
    ) -> Result<Self, DomainError> {
        if capability_version == 0 {
            return Err(DomainError::InvalidVersion);
        }
        let lifecycle = Lifecycle::restore(
            TaskState::Created,
            &EvidenceSubject::Action(id.clone()),
            history,
        )?;
        Ok(Self {
            invocation: Invocation {
                agent_id: run.agent_id.clone(),
                session_id: run.session_id.clone(),
                task_id: run.task_id.clone(),
                run_id: run.id.clone(),
                action_id: id,
                domain: run.domain,
                capability,
                capability_version,
                resource,
                arguments,
            },
            lifecycle,
        })
    }
    pub fn invocation(&self) -> &Invocation {
        &self.invocation
    }
    pub fn id(&self) -> &ActionId {
        self.invocation.action_id()
    }
    lifecycle_methods!(Action);

    /// Recheck current entity relationships and state immediately before dispatch.
    pub fn validate_ready(
        &self,
        task: &Task,
        run: &Run,
        session: &Session,
    ) -> Result<(), DomainError> {
        let i = &self.invocation;
        if !session.is_open() {
            return Err(DomainError::SessionClosed);
        }
        if i.agent_id != *task.agent_id()
            || i.agent_id != *run.agent_id()
            || i.agent_id != *session.agent_id()
            || i.task_id != *task.id()
            || i.task_id != *run.task_id()
            || i.session_id != *session.id()
            || i.session_id != *run.session_id()
            || i.run_id != *run.id()
            || i.domain != task.domain()
            || i.domain != run.domain()
            || i.domain != session.domain()
        {
            return Err(DomainError::RelationshipMismatch);
        }
        if self.state() != TaskState::Created
            || task.state() != TaskState::Queued
            || run.state() != TaskState::Queued
        {
            return Err(DomainError::WrongState);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, domain: SecurityDomain) -> Agent {
        Agent::new(AgentId::new(id).unwrap(), "test agent", domain).unwrap()
    }
    fn queued(owner: &Agent) -> Task {
        let mut task = Task::new(TaskId::new("task").unwrap(), owner);
        task.transition(0, TaskState::Admitted).unwrap();
        task.transition(1, TaskState::Queued).unwrap();
        task
    }

    #[test]
    fn run_requires_same_agent_domain_and_an_open_session() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let task = queued(&owner);
        let other = agent("two", SecurityDomain::Sandbox);
        let session = Session::new(SessionId::new("session").unwrap(), &other);
        assert_eq!(
            Run::new(RunId::new("run").unwrap(), &task, &session),
            Err(DomainError::RelationshipMismatch)
        );
        let spoofed = agent("one", SecurityDomain::Office);
        let session = Session::new(SessionId::new("session").unwrap(), &spoofed);
        assert!(Run::new(RunId::new("run").unwrap(), &task, &session).is_err());
        let mut session = Session::new(SessionId::new("session").unwrap(), &owner);
        session.close();
        assert_eq!(
            Run::new(RunId::new("run").unwrap(), &task, &session),
            Err(DomainError::SessionClosed)
        );
    }

    #[test]
    fn unknown_task_cannot_be_automatically_retried() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let mut task = queued(&owner);
        let session = Session::new(SessionId::new("session").unwrap(), &owner);
        task.transition(2, TaskState::Running).unwrap();
        task.transition(3, TaskState::OutcomeUnknown).unwrap();
        assert_eq!(
            Run::new(RunId::new("retry").unwrap(), &task, &session),
            Err(DomainError::WrongState)
        );
    }

    #[test]
    fn action_rechecks_parent_state_and_relationships() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let task = queued(&owner);
        let mut session = Session::new(SessionId::new("session").unwrap(), &owner);
        let run = Run::new(RunId::new("run").unwrap(), &task, &session).unwrap();
        let action = Action::new(
            ActionId::new("action").unwrap(),
            &run,
            CapabilityId::new("synthetic.echo").unwrap(),
            1,
            ResourceId::new("synthetic:one").unwrap(),
            Arguments::new(vec![]).unwrap(),
        )
        .unwrap();
        action.validate_ready(&task, &run, &session).unwrap();
        session.close();
        assert_eq!(
            action.validate_ready(&task, &run, &session),
            Err(DomainError::SessionClosed)
        );
    }

    #[test]
    fn closing_a_session_invalidates_all_shared_handles() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let mut session = Session::new(SessionId::new("session").unwrap(), &owner);
        let handle = session.clone();
        session.close();
        assert!(!handle.is_open());
        assert_eq!(
            Run::new(RunId::new("run").unwrap(), &queued(&owner), &handle),
            Err(DomainError::SessionClosed)
        );
    }

    #[test]
    fn cancellation_and_reconciliation_evidence_are_bound_to_the_entity() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let mut task = queued(&owner);
        task.transition(2, TaskState::Running).unwrap();
        task.transition(3, TaskState::Cancelling).unwrap();
        for subject in [
            EvidenceSubject::Task(TaskId::new("other").unwrap()),
            EvidenceSubject::Run(RunId::new("task").unwrap()),
        ] {
            let evidence = Evidence::new(
                crate::EvidenceId::new("wrong-entity").unwrap(),
                crate::EvidenceKind::ResourcesReclaimed,
                subject.clone(),
            );
            assert_eq!(
                task.confirm_cancel(4, evidence),
                Err(DomainError::InvalidEvidence)
            );
            assert_eq!(task.state(), TaskState::Cancelling);
        }
        task.transition(4, TaskState::OutcomeUnknown).unwrap();
        let wrong = Evidence::new(
            crate::EvidenceId::new("wrong-result").unwrap(),
            crate::EvidenceKind::VerifiedSuccess,
            EvidenceSubject::Task(TaskId::new("other").unwrap()),
        );
        assert_eq!(task.reconcile(5, wrong), Err(DomainError::InvalidEvidence));
        let correct = Evidence::new(
            crate::EvidenceId::new("verified-result").unwrap(),
            crate::EvidenceKind::VerifiedSuccess,
            EvidenceSubject::Task(task.id().clone()),
        );
        task.reconcile(5, correct).unwrap();
        assert_eq!(task.state(), TaskState::Succeeded);
    }

    #[test]
    fn restore_round_trips_terminal_entities_with_a_closed_session() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let mut task = queued(&owner);
        let mut session = Session::new(SessionId::new("session").unwrap(), &owner);
        let mut run = Run::new(RunId::new("run").unwrap(), &task, &session).unwrap();
        let mut action = Action::new(
            ActionId::new("action").unwrap(),
            &run,
            CapabilityId::new("synthetic.echo").unwrap(),
            1,
            ResourceId::new("synthetic:one").unwrap(),
            Arguments::new(vec![1, 2, 3]).unwrap(),
        )
        .unwrap();
        for next in [TaskState::Running, TaskState::Succeeded] {
            task.transition(task.revision(), next).unwrap();
            run.transition(run.revision(), next).unwrap();
        }
        for next in [
            TaskState::Admitted,
            TaskState::Queued,
            TaskState::Running,
            TaskState::Succeeded,
        ] {
            action.transition(action.revision(), next).unwrap();
        }
        session.close();
        let restored_task =
            Task::restore(task.id().clone(), &owner, task.history().to_vec()).unwrap();
        assert_eq!(restored_task, task);
        let restored_run = Run::restore(
            run.id().clone(),
            &restored_task,
            &session,
            run.history().to_vec(),
        )
        .unwrap();
        assert_eq!(restored_run, run);
        let invocation = action.invocation();
        let restored_action = Action::restore(
            action.id().clone(),
            &restored_run,
            invocation.capability().clone(),
            invocation.capability_version(),
            invocation.resource().clone(),
            invocation.arguments().clone(),
            action.history().to_vec(),
        )
        .unwrap();
        assert_eq!(restored_action, action);
        assert_eq!(
            restored_action.validate_ready(&restored_task, &restored_run, &session),
            Err(DomainError::SessionClosed)
        );
        let open_session = Session::new(SessionId::new("session").unwrap(), &owner);
        assert_eq!(
            restored_action.validate_ready(&restored_task, &restored_run, &open_session),
            Err(DomainError::WrongState)
        );
    }

    #[test]
    fn restore_preserves_initial_states_and_checks_relationships_and_versions() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let task = Task::restore(TaskId::new("task").unwrap(), &owner, Vec::new()).unwrap();
        assert_eq!(task.state(), TaskState::Created);
        assert_eq!(task.revision(), 0);
        let task = queued(&owner);
        for other in [
            agent("two", SecurityDomain::Sandbox),
            agent("one", SecurityDomain::Office),
        ] {
            let session = Session::new(SessionId::new("session").unwrap(), &other);
            assert_eq!(
                Run::restore(RunId::new("run").unwrap(), &task, &session, Vec::new()),
                Err(DomainError::RelationshipMismatch)
            );
        }
        let session = Session::new(SessionId::new("session").unwrap(), &owner);
        let run = Run::restore(RunId::new("run").unwrap(), &task, &session, Vec::new()).unwrap();
        assert_eq!(run.state(), TaskState::Queued);
        assert_eq!(run.revision(), 0);
        assert_eq!(
            Action::restore(
                ActionId::new("action").unwrap(),
                &run,
                CapabilityId::new("synthetic.echo").unwrap(),
                0,
                ResourceId::new("synthetic:one").unwrap(),
                Arguments::new(vec![]).unwrap(),
                Vec::new(),
            ),
            Err(DomainError::InvalidVersion)
        );
        let action = Action::restore(
            ActionId::new("action").unwrap(),
            &run,
            CapabilityId::new("synthetic.echo").unwrap(),
            1,
            ResourceId::new("synthetic:one").unwrap(),
            Arguments::new(vec![]).unwrap(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(action.state(), TaskState::Created);
        assert_eq!(action.revision(), 0);
        action.validate_ready(&task, &run, &session).unwrap();
    }

    #[test]
    fn restore_binds_cancel_evidence_to_each_entity_type_and_id() {
        let owner = agent("one", SecurityDomain::Sandbox);
        let mut task = queued(&owner);
        let session = Session::new(SessionId::new("session").unwrap(), &owner);
        let mut run = Run::new(RunId::new("run").unwrap(), &task, &session).unwrap();
        let mut action = Action::new(
            ActionId::new("action").unwrap(),
            &run,
            CapabilityId::new("synthetic.echo").unwrap(),
            1,
            ResourceId::new("synthetic:one").unwrap(),
            Arguments::new(vec![]).unwrap(),
        )
        .unwrap();
        for next in [TaskState::Running, TaskState::Cancelling] {
            task.transition(task.revision(), next).unwrap();
            run.transition(run.revision(), next).unwrap();
        }
        for next in [
            TaskState::Admitted,
            TaskState::Queued,
            TaskState::Running,
            TaskState::Cancelling,
        ] {
            action.transition(action.revision(), next).unwrap();
        }
        let evidence = |subject| {
            Evidence::new(
                crate::EvidenceId::new("reclaimed").unwrap(),
                crate::EvidenceKind::ResourcesReclaimed,
                subject,
            )
        };
        task.confirm_cancel(
            task.revision(),
            evidence(EvidenceSubject::Task(task.id().clone())),
        )
        .unwrap();
        run.confirm_cancel(
            run.revision(),
            evidence(EvidenceSubject::Run(run.id().clone())),
        )
        .unwrap();
        action
            .confirm_cancel(
                action.revision(),
                evidence(EvidenceSubject::Action(action.id().clone())),
            )
            .unwrap();
        assert_eq!(
            Task::restore(task.id().clone(), &owner, task.history().to_vec()),
            Ok(task.clone())
        );
        assert_eq!(
            Run::restore(run.id().clone(), &task, &session, run.history().to_vec()),
            Ok(run.clone())
        );
        let restore_action = |id, history| {
            let invocation = action.invocation();
            Action::restore(
                id,
                &run,
                invocation.capability().clone(),
                invocation.capability_version(),
                invocation.resource().clone(),
                invocation.arguments().clone(),
                history,
            )
        };
        assert_eq!(
            restore_action(action.id().clone(), action.history().to_vec()),
            Ok(action.clone())
        );
        assert_eq!(
            Task::restore(
                TaskId::new("other").unwrap(),
                &owner,
                task.history().to_vec()
            ),
            Err(DomainError::InvalidEvidence)
        );
        assert_eq!(
            Run::restore(
                RunId::new("other").unwrap(),
                &task,
                &session,
                run.history().to_vec(),
            ),
            Err(DomainError::InvalidEvidence)
        );
        assert_eq!(
            restore_action(ActionId::new("other").unwrap(), action.history().to_vec()),
            Err(DomainError::InvalidEvidence)
        );
        let mut history = action.history().to_vec();
        history.last_mut().unwrap().evidence = Some(evidence(EvidenceSubject::Run(
            RunId::new("action").unwrap(),
        )));
        assert_eq!(
            restore_action(action.id().clone(), history),
            Err(DomainError::InvalidEvidence)
        );
    }
}

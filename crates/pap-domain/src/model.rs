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
        if capability_version == 0 {
            return Err(DomainError::InvalidVersion);
        }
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
            lifecycle: Lifecycle::new(TaskState::Created),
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
}

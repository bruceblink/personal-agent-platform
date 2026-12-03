use crate::{
    ActionId, Agent, AgentId, Arguments, Budget, CapabilityId, GrantId, Invocation, ResourceId,
    SecurityDomain,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityKind {
    SyntheticRead,
    Read,
    Write,
    Execute,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapabilityDescriptor {
    pub id: CapabilityId,
    pub version: u32,
    /// This descriptor is registered by the trusted host, never by model input.
    pub kind: CapabilityKind,
}

/// A contract for trusted admission. This is not a running scheduler or OS quota.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceBudget {
    pub max_concurrent_runs: usize,
    pub max_queued_runs: usize,
    pub max_duration_ms: u64,
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_cost_microunits: u64,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct AdmissionSnapshot {
    pub active_runs: usize,
    pub queued_runs: usize,
    pub reserved_cost_microunits: u64,
    pub requested_cost_microunits: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdmissionDecision {
    Start,
    Queue,
}

impl ResourceBudget {
    pub fn admit(
        &self,
        snapshot: AdmissionSnapshot,
    ) -> Result<AdmissionDecision, AuthorizationError> {
        let cost = snapshot
            .reserved_cost_microunits
            .checked_add(snapshot.requested_cost_microunits)
            .ok_or(AuthorizationError::BudgetOverflow)?;
        if cost > self.max_cost_microunits {
            return Err(AuthorizationError::CostLimit);
        }
        let active = snapshot
            .active_runs
            .checked_add(1)
            .ok_or(AuthorizationError::BudgetOverflow)?;
        if active <= self.max_concurrent_runs {
            return Ok(AdmissionDecision::Start);
        }
        let queued = snapshot
            .queued_runs
            .checked_add(1)
            .ok_or(AuthorizationError::BudgetOverflow)?;
        if queued <= self.max_queued_runs {
            Ok(AdmissionDecision::Queue)
        } else {
            Err(AuthorizationError::QueueLimit)
        }
    }
    pub fn execution_budget(self) -> Budget {
        Budget {
            max_duration_ms: self.max_duration_ms,
            max_output_bytes: self.max_output_bytes,
        }
    }
}

/// Trusted host configuration. Never deserialize a grant from an Agent request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grant {
    pub id: GrantId,
    pub agent_id: AgentId,
    pub domain: SecurityDomain,
    pub capability: CapabilityId,
    pub capability_version: u32,
    pub resource: ResourceId,
    pub arguments: Arguments,
    pub budget: ResourceBudget,
    /// Exclusive expiry in a trusted monotonic clock's epoch.
    pub expires_at_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthorizationError {
    UnknownAgent,
    AgentDisabled,
    UnknownCapability,
    UnsupportedCapability,
    InvalidVersion,
    DuplicateIdentifier,
    UnknownGrant,
    ScopeMismatch,
    Expired,
    InvalidIssuer,
    StalePolicy,
    BindingMismatch,
    Replay,
    InputLimit,
    CostLimit,
    QueueLimit,
    WouldQueue,
    BudgetOverflow,
    RevisionExhausted,
    LedgerFull,
}

impl fmt::Display for AuthorizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for AuthorizationError {}

struct Issuer;

/// A non-serializable, single-dispatch authorization issued by one Policy.
/// It is an in-process capability, not a signed network token.
///
/// ```compile_fail
/// use pap_domain::AuthorizedContext;
/// let context = AuthorizedContext {};
/// ```
pub struct AuthorizedContext {
    issuer: Arc<Issuer>,
    revision: u64,
    grant_id: GrantId,
    invocation: Invocation,
    budget: ResourceBudget,
    expires_at_ms: u64,
}

impl fmt::Debug for AuthorizedContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthorizedContext")
            .field("revision", &self.revision)
            .field("action_id", self.invocation.action_id())
            .field("expires_at_ms", &self.expires_at_ms)
            .finish_non_exhaustive()
    }
}

impl AuthorizedContext {
    /// Read-only admission limits for the trusted durable claim transaction.
    /// This does not consume the context or authorize execution by itself.
    pub fn budget(&self) -> ResourceBudget {
        self.budget
    }
}

struct RegisteredAgent {
    agent: Agent,
    enabled: bool,
}

/// The trusted host owns this authority. Grant/registry methods are control-plane
/// operations and must never be exposed as model tools. This policy has no I/O.
pub struct Policy {
    issuer: Arc<Issuer>,
    revision: u64,
    agents: BTreeMap<AgentId, RegisteredAgent>,
    capabilities: BTreeMap<(CapabilityId, u32), CapabilityDescriptor>,
    grants: BTreeMap<GrantId, Grant>,
    spent_actions: BTreeSet<ActionId>,
    max_tracked_actions: usize,
}

impl Policy {
    pub fn new(max_tracked_actions: usize) -> Self {
        Self {
            issuer: Arc::new(Issuer),
            revision: 0,
            agents: BTreeMap::new(),
            capabilities: BTreeMap::new(),
            grants: BTreeMap::new(),
            spent_actions: BTreeSet::new(),
            max_tracked_actions,
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn spent_action_count(&self) -> usize {
        self.spent_actions.len()
    }
    fn next_revision(&self) -> Result<u64, AuthorizationError> {
        self.revision
            .checked_add(1)
            .ok_or(AuthorizationError::RevisionExhausted)
    }

    pub fn register_agent(&mut self, agent: Agent) -> Result<(), AuthorizationError> {
        if self.agents.contains_key(agent.id()) {
            return Err(AuthorizationError::DuplicateIdentifier);
        }
        let revision = self.next_revision()?;
        self.agents.insert(
            agent.id().clone(),
            RegisteredAgent {
                agent,
                enabled: true,
            },
        );
        self.revision = revision;
        Ok(())
    }

    pub fn disable_agent(&mut self, id: &AgentId) -> Result<(), AuthorizationError> {
        if !self.agents.contains_key(id) {
            return Err(AuthorizationError::UnknownAgent);
        }
        let revision = self.next_revision()?;
        self.agents.get_mut(id).expect("checked entry").enabled = false;
        self.revision = revision;
        Ok(())
    }

    pub fn register_capability(
        &mut self,
        descriptor: CapabilityDescriptor,
    ) -> Result<(), AuthorizationError> {
        if descriptor.version == 0 {
            return Err(AuthorizationError::InvalidVersion);
        }
        let key = (descriptor.id.clone(), descriptor.version);
        if self.capabilities.contains_key(&key) {
            return Err(AuthorizationError::DuplicateIdentifier);
        }
        let revision = self.next_revision()?;
        self.capabilities.insert(key, descriptor);
        self.revision = revision;
        Ok(())
    }

    pub fn grant(&mut self, grant: Grant) -> Result<(), AuthorizationError> {
        if self.grants.contains_key(&grant.id) {
            return Err(AuthorizationError::DuplicateIdentifier);
        }
        let agent = self
            .agents
            .get(&grant.agent_id)
            .ok_or(AuthorizationError::UnknownAgent)?;
        if !agent.enabled {
            return Err(AuthorizationError::AgentDisabled);
        }
        let descriptor = self
            .capabilities
            .get(&(grant.capability.clone(), grant.capability_version))
            .ok_or(AuthorizationError::UnknownCapability)?;
        // Phase 0 never authorizes a real provider or crosses a security domain.
        if descriptor.kind != CapabilityKind::SyntheticRead {
            return Err(AuthorizationError::UnsupportedCapability);
        }
        if grant.domain != SecurityDomain::Sandbox
            || agent.agent.domain() != grant.domain
            || !grant.resource.as_str().starts_with("synthetic:")
        {
            return Err(AuthorizationError::ScopeMismatch);
        }
        if grant.arguments.len() > grant.budget.max_input_bytes {
            return Err(AuthorizationError::InputLimit);
        }
        let revision = self.next_revision()?;
        self.grants.insert(grant.id.clone(), grant);
        self.revision = revision;
        Ok(())
    }

    pub fn revoke(&mut self, id: &GrantId) -> Result<(), AuthorizationError> {
        if !self.grants.contains_key(id) {
            return Err(AuthorizationError::UnknownGrant);
        }
        let revision = self.next_revision()?;
        self.grants.remove(id);
        self.revision = revision;
        Ok(())
    }

    fn current_grant(
        &self,
        grant_id: &GrantId,
        invocation: &Invocation,
        now_ms: u64,
    ) -> Result<&Grant, AuthorizationError> {
        let grant = self
            .grants
            .get(grant_id)
            .ok_or(AuthorizationError::UnknownGrant)?;
        let agent = self
            .agents
            .get(invocation.agent_id())
            .ok_or(AuthorizationError::UnknownAgent)?;
        if !agent.enabled {
            return Err(AuthorizationError::AgentDisabled);
        }
        let descriptor = self
            .capabilities
            .get(&(
                invocation.capability().clone(),
                invocation.capability_version(),
            ))
            .ok_or(AuthorizationError::UnknownCapability)?;
        if descriptor.kind != CapabilityKind::SyntheticRead {
            return Err(AuthorizationError::UnsupportedCapability);
        }
        if now_ms >= grant.expires_at_ms {
            return Err(AuthorizationError::Expired);
        }
        if grant.agent_id != *invocation.agent_id()
            || grant.domain != invocation.domain()
            || agent.agent.domain() != invocation.domain()
            || invocation.domain() != SecurityDomain::Sandbox
            || grant.capability != *invocation.capability()
            || grant.capability_version != invocation.capability_version()
            || grant.resource != *invocation.resource()
            || grant.arguments != *invocation.arguments()
        {
            return Err(AuthorizationError::ScopeMismatch);
        }
        if invocation.arguments().len() > grant.budget.max_input_bytes {
            return Err(AuthorizationError::InputLimit);
        }
        if self.spent_actions.contains(invocation.action_id()) {
            return Err(AuthorizationError::Replay);
        }
        if self.spent_actions.len() >= self.max_tracked_actions {
            return Err(AuthorizationError::LedgerFull);
        }
        Ok(grant)
    }

    /// Snapshot issuance does not reserve a worker. The synchronous dispatcher
    /// consumes it under exclusive access to this Policy immediately before work.
    pub fn authorize(
        &self,
        grant_id: &GrantId,
        invocation: &Invocation,
        now_ms: u64,
        load: AdmissionSnapshot,
    ) -> Result<AuthorizedContext, AuthorizationError> {
        let grant = self.current_grant(grant_id, invocation, now_ms)?;
        if grant.budget.admit(load)? != AdmissionDecision::Start {
            return Err(AuthorizationError::WouldQueue);
        }
        Ok(AuthorizedContext {
            issuer: Arc::clone(&self.issuer),
            revision: self.revision,
            grant_id: grant_id.clone(),
            invocation: invocation.clone(),
            budget: grant.budget,
            expires_at_ms: grant.expires_at_ms,
        })
    }

    /// Revalidate and consume once. Any policy change invalidates pending contexts.
    /// No persisted ledger exists yet; the token cannot survive process restart.
    pub fn consume(
        &mut self,
        context: AuthorizedContext,
        invocation: &Invocation,
        now_ms: u64,
        load: AdmissionSnapshot,
    ) -> Result<ResourceBudget, AuthorizationError> {
        if !Arc::ptr_eq(&self.issuer, &context.issuer) {
            return Err(AuthorizationError::InvalidIssuer);
        }
        if self.revision != context.revision {
            return Err(AuthorizationError::StalePolicy);
        }
        if context.invocation != *invocation {
            return Err(AuthorizationError::BindingMismatch);
        }
        if now_ms >= context.expires_at_ms {
            return Err(AuthorizationError::Expired);
        }
        let grant = self.current_grant(&context.grant_id, invocation, now_ms)?;
        if grant.budget != context.budget {
            return Err(AuthorizationError::BindingMismatch);
        }
        if grant.budget.admit(load)? != AdmissionDecision::Start {
            return Err(AuthorizationError::WouldQueue);
        }
        let budget = grant.budget;
        self.spent_actions.insert(invocation.action_id().clone());
        Ok(budget)
    }
}

#[cfg(test)]
mod tests;

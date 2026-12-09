//! S3 synthetic capability gateway for a trusted, serial host.
//! Only built-in, side-effect-free providers are reachable. No OS or account I/O.
use crate::dispatch::{
    dispatch_authorized, DispatchControl, DispatchError, DispatchReport, ExecutionEntities,
};
use crate::{MockHarness, MockRequest, RunOutcome};
use pap_domain::{
    ActionId, AgentId, Arguments, AuthorizedContext, CapabilityDescriptor, CapabilityId,
    CapabilityKind, DomainError, GrantId, Policy, ResourceId, RunId, SecurityDomain, SessionId,
    TaskId,
};

pub const CAPABILITY_VERSION: u32 = 1;
pub const MAX_TASK_ITEMS: u8 = 3;
pub const MAX_PROVIDER_OUTPUT_BYTES: usize = 1024;
pub const MAX_AUDIT_ENTRIES: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityRequest {
    TasksList { limit: u8 },
    SystemMetrics,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderDescriptor {
    pub capability: CapabilityDescriptor,
    pub resource: ResourceId,
}

impl CapabilityRequest {
    pub fn descriptor(self) -> ProviderDescriptor {
        let (id, resource) = match self {
            Self::TasksList { .. } => ("tasks.list", "synthetic:tasks"),
            Self::SystemMetrics => ("system.get_metrics", "synthetic:system"),
        };
        ProviderDescriptor {
            capability: CapabilityDescriptor {
                id: CapabilityId::new(id).expect("fixed capability ID"),
                version: CAPABILITY_VERSION,
                kind: CapabilityKind::SyntheticRead,
            },
            resource: ResourceId::new(resource).expect("fixed resource ID"),
        }
    }

    /// A distinct encoding from MockRequest (whose first byte is 1).
    /// Version 2, provider tag, and the exact bounded task limit where applicable.
    pub fn canonical_arguments(self) -> Result<Arguments, DomainError> {
        match self {
            Self::TasksList { limit } if (1..=MAX_TASK_ITEMS).contains(&limit) => {
                Arguments::new(vec![2, 1, limit])
            }
            Self::SystemMetrics => Arguments::new(vec![2, 2]),
            _ => Err(DomainError::InvalidArguments),
        }
    }
}

// The interface is deliberately private: a host or model cannot register an
// arbitrary callback and inherit the synthetic authorization contract.
trait SyntheticProvider {
    fn output(&self) -> String;
    fn logical_work_ms(&self) -> u64;
}

struct TasksProvider {
    limit: usize,
}

impl SyntheticProvider for TasksProvider {
    fn output(&self) -> String {
        // All JSON fragments are fixed fixtures, not user-controlled strings.
        const ITEMS: [&str; 3] = [
            r#"{"id":"todo-1","title":"Prepare example report","status":"pending"}"#,
            r#"{"id":"todo-2","title":"Review sample notes","status":"completed"}"#,
            r#"{"id":"todo-3","title":"Check example priorities","status":"pending"}"#,
        ];
        format!(
            r#"{{"schema_version":1,"source":"synthetic","items":[{}]}}"#,
            ITEMS[..self.limit].join(",")
        )
    }

    fn logical_work_ms(&self) -> u64 {
        2
    }
}

struct SystemProvider;

impl SyntheticProvider for SystemProvider {
    fn output(&self) -> String {
        r#"{"schema_version":1,"source":"synthetic","cpu_percent":24,"memory_percent":58,"disk_percent":37}"#.into()
    }

    fn logical_work_ms(&self) -> u64 {
        1
    }
}

pub enum GatewayAuthorization<'a> {
    /// Trusted host grant lookup; this is not a model-supplied authority.
    Grant(&'a GrantId),
    /// An existing context, rechecked and consumed by the same Policy.
    Context(Box<AuthorizedContext>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GatewayError {
    InvalidAuditCapacity,
    AuditFull,
    RequestMismatch,
    Dispatch(DispatchError),
}

impl From<DomainError> for GatewayError {
    fn from(error: DomainError) -> Self {
        Self::Dispatch(DispatchError::Domain(error))
    }
}

impl From<DispatchError> for GatewayError {
    fn from(error: DispatchError) -> Self {
        Self::Dispatch(error)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuditOutcome {
    Succeeded,
    Failed,
    TimedOut,
    Cancelled,
    OutputLimitExceeded,
    RejectedUnauthorized,
    Rejected(GatewayError),
}

#[derive(Clone, Debug, Eq, PartialEq)]
/// Correlation fields describe the attempted invocation, not authenticated
/// identity on rejected calls. Audit records are not authorization evidence.
pub struct GatewayAuditEntry {
    pub sequence: usize,
    pub agent_id: AgentId,
    pub session_id: SessionId,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub action_id: ActionId,
    pub domain: SecurityDomain,
    pub capability: CapabilityId,
    pub capability_version: u32,
    pub resource: ResourceId,
    pub outcome: AuditOutcome,
}

/// In-process, bounded attempt audit. No eviction, raw inputs, or result data.
/// A full ledger refuses further attempts before authorization or execution.
/// The trusted host must retain this gateway and Policy for the same live
/// execution scope. This is not a persistent audit log or an OS sandbox.
pub struct CapabilityGateway {
    audit: Vec<GatewayAuditEntry>,
    max_audit_entries: usize,
}

impl CapabilityGateway {
    pub fn new(max_audit_entries: usize) -> Result<Self, GatewayError> {
        if !(1..=MAX_AUDIT_ENTRIES).contains(&max_audit_entries) {
            return Err(GatewayError::InvalidAuditCapacity);
        }
        Ok(Self {
            audit: Vec::new(),
            max_audit_entries,
        })
    }

    pub fn descriptors() -> [ProviderDescriptor; 2] {
        [
            CapabilityRequest::TasksList { limit: 1 }.descriptor(),
            CapabilityRequest::SystemMetrics.descriptor(),
        ]
    }

    pub fn audit(&self) -> &[GatewayAuditEntry] {
        &self.audit
    }

    /// Synchronous, synthetic single-action execution with existing lifecycle
    /// and policy semantics. Rejected calls never execute a provider. A bounded
    /// rejection record is the only gateway mutation on preflight rejection.
    pub fn invoke(
        &mut self,
        policy: &mut Policy,
        authorization: GatewayAuthorization<'_>,
        entities: ExecutionEntities<'_>,
        request: CapabilityRequest,
        control: DispatchControl,
    ) -> Result<DispatchReport, GatewayError> {
        if self.audit.len() >= self.max_audit_entries {
            return Err(GatewayError::AuditFull);
        }
        let i = entities.action.invocation();
        let mut entry = GatewayAuditEntry {
            sequence: self.audit.len() + 1,
            agent_id: i.agent_id().clone(),
            session_id: i.session_id().clone(),
            task_id: i.task_id().clone(),
            run_id: i.run_id().clone(),
            action_id: i.action_id().clone(),
            domain: i.domain(),
            capability: i.capability().clone(),
            capability_version: i.capability_version(),
            resource: i.resource().clone(),
            outcome: AuditOutcome::RejectedUnauthorized,
        };
        let result = invoke_inner(policy, authorization, entities, request, control);
        entry.outcome = match &result {
            Ok(report) => match report.execution.outcome {
                RunOutcome::Succeeded { .. } => AuditOutcome::Succeeded,
                RunOutcome::Failed => AuditOutcome::Failed,
                RunOutcome::TimedOut => AuditOutcome::TimedOut,
                RunOutcome::Cancelled => AuditOutcome::Cancelled,
                RunOutcome::OutputLimitExceeded => AuditOutcome::OutputLimitExceeded,
                RunOutcome::RejectedUnauthorized => AuditOutcome::RejectedUnauthorized,
            },
            Err(error) => AuditOutcome::Rejected(error.clone()),
        };
        self.audit.push(entry);
        result
    }
}

fn invoke_inner(
    policy: &mut Policy,
    authorization: GatewayAuthorization<'_>,
    entities: ExecutionEntities<'_>,
    request: CapabilityRequest,
    control: DispatchControl,
) -> Result<DispatchReport, GatewayError> {
    entities
        .action
        .validate_ready(entities.task, entities.run, entities.session)?;
    let invocation = entities.action.invocation();
    let descriptor = request.descriptor();
    let arguments = request.canonical_arguments()?;
    if invocation.capability() != &descriptor.capability.id
        || invocation.capability_version() != descriptor.capability.version
        || invocation.resource() != &descriptor.resource
        || invocation.arguments() != &arguments
    {
        return Err(GatewayError::RequestMismatch);
    }

    let context = match authorization {
        GatewayAuthorization::Grant(grant) => policy
            .authorize(grant, invocation, control.now_ms, control.load)
            .map_err(DispatchError::Authorization)?,
        GatewayAuthorization::Context(context) => *context,
    };

    // The callback cannot be supplied by a caller and is invoked only after
    // Policy::consume succeeds in the existing shared dispatch implementation.
    dispatch_authorized(policy, context, entities, control, |budget| {
        let provider: Box<dyn SyntheticProvider> = match request {
            CapabilityRequest::TasksList { limit } => Box::new(TasksProvider {
                limit: usize::from(limit),
            }),
            CapabilityRequest::SystemMetrics => Box::new(SystemProvider),
        };
        let mut execution_budget = budget.execution_budget();
        execution_budget.max_output_bytes = execution_budget
            .max_output_bytes
            .min(MAX_PROVIDER_OUTPUT_BYTES);
        let capability = descriptor.capability.id;
        MockHarness::new(vec![capability.clone()], execution_budget).run_with_completion(
            MockRequest {
                capability,
                input: String::new(),
                work_ms: provider.logical_work_ms(),
                output: provider.output(),
            },
            control.timeline,
            control.completion,
        )
    })
    .map_err(GatewayError::from)
}

#[cfg(test)]
mod tests;

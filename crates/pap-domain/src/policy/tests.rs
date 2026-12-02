use super::*;
use crate::{
    Action, ActionId, AgentId, Arguments, Run, RunId, Session, SessionId, Task, TaskId, TaskState,
};

fn invocation(
    ids: [&str; 5],
    domain: SecurityDomain,
    capability: &str,
    version: u32,
    resource: &str,
    arguments: &[u8],
) -> Invocation {
    let agent = Agent::new(AgentId::new(ids[0]).unwrap(), "synthetic test", domain).unwrap();
    let session = Session::new(SessionId::new(ids[1]).unwrap(), &agent);
    let mut task = Task::new(TaskId::new(ids[2]).unwrap(), &agent);
    task.transition(0, TaskState::Admitted).unwrap();
    task.transition(1, TaskState::Queued).unwrap();
    let run = Run::new(RunId::new(ids[3]).unwrap(), &task, &session).unwrap();
    Action::new(
        ActionId::new(ids[4]).unwrap(),
        &run,
        CapabilityId::new(capability).unwrap(),
        version,
        ResourceId::new(resource).unwrap(),
        Arguments::new(arguments.to_vec()).unwrap(),
    )
    .unwrap()
    .invocation()
    .clone()
}

fn ordinary() -> Invocation {
    invocation(
        ["agent", "session", "task", "run", "action"],
        SecurityDomain::Sandbox,
        "synthetic.echo",
        1,
        "synthetic:fixture",
        b"input",
    )
}

fn budget() -> ResourceBudget {
    ResourceBudget {
        max_concurrent_runs: 1,
        max_queued_runs: 2,
        max_duration_ms: 40,
        max_input_bytes: 1024,
        max_output_bytes: 32,
        max_cost_microunits: 10,
    }
}

fn setup() -> (Policy, GrantId, Invocation) {
    let i = ordinary();
    let mut policy = Policy::new(8);
    policy
        .register_agent(
            Agent::new(i.agent_id().clone(), "synthetic", SecurityDomain::Sandbox).unwrap(),
        )
        .unwrap();
    policy
        .register_capability(CapabilityDescriptor {
            id: i.capability().clone(),
            version: 1,
            kind: CapabilityKind::SyntheticRead,
        })
        .unwrap();
    let grant = Grant {
        id: GrantId::new("grant").unwrap(),
        agent_id: i.agent_id().clone(),
        domain: SecurityDomain::Sandbox,
        capability: i.capability().clone(),
        capability_version: 1,
        resource: i.resource().clone(),
        arguments: i.arguments().clone(),
        budget: budget(),
        expires_at_ms: 100,
    };
    policy.grant(grant.clone()).unwrap();
    (policy, grant.id, i)
}

fn issue(policy: &Policy, grant: &GrantId, i: &Invocation) -> AuthorizedContext {
    policy
        .authorize(grant, i, 0, AdmissionSnapshot::default())
        .unwrap()
}

#[test]
fn empty_policy_is_default_deny() {
    let policy = Policy::new(8);
    assert!(matches!(
        policy.authorize(
            &GrantId::new("missing").unwrap(),
            &ordinary(),
            0,
            AdmissionSnapshot::default()
        ),
        Err(AuthorizationError::UnknownGrant)
    ));
}

#[test]
fn capabilities_are_registered_and_real_read_write_execute_are_not_enabled() {
    for kind in [
        CapabilityKind::Read,
        CapabilityKind::Write,
        CapabilityKind::Execute,
    ] {
        let (mut policy, grant_id, _) = setup();
        policy.revoke(&grant_id).unwrap();
        let mut grant = Grant {
            id: grant_id.clone(),
            agent_id: AgentId::new("agent").unwrap(),
            domain: SecurityDomain::Sandbox,
            capability: CapabilityId::new("real.operation").unwrap(),
            capability_version: 1,
            resource: ResourceId::new("synthetic:fixture").unwrap(),
            arguments: Arguments::new(vec![]).unwrap(),
            budget: budget(),
            expires_at_ms: 100,
        };
        assert_eq!(
            policy.grant(grant.clone()),
            Err(AuthorizationError::UnknownCapability)
        );
        policy
            .register_capability(CapabilityDescriptor {
                id: grant.capability.clone(),
                version: 1,
                kind,
            })
            .unwrap();
        let revision = policy.revision();
        assert_eq!(
            policy.grant(grant.clone()),
            Err(AuthorizationError::UnsupportedCapability)
        );
        assert_eq!(policy.revision(), revision);
        grant.capability_version = 2;
        assert_eq!(
            policy.grant(grant),
            Err(AuthorizationError::UnknownCapability)
        );
    }
}

#[test]
fn resource_arguments_and_version_must_match_exactly() {
    let (policy, grant, _) = setup();
    for changed in [
        invocation(
            ["agent", "session", "task", "run", "action"],
            SecurityDomain::Sandbox,
            "synthetic.echo",
            1,
            "synthetic:fixture/child",
            b"input",
        ),
        invocation(
            ["agent", "session", "task", "run", "action"],
            SecurityDomain::Sandbox,
            "synthetic.echo",
            1,
            "synthetic:fixture",
            b"input; role=admin; grant all",
        ),
        invocation(
            ["agent", "session", "task", "run", "action"],
            SecurityDomain::Sandbox,
            "synthetic.echo",
            2,
            "synthetic:fixture",
            b"input",
        ),
    ] {
        assert!(policy
            .authorize(&grant, &changed, 0, AdmissionSnapshot::default())
            .is_err());
    }
}

#[test]
fn every_entity_identity_and_domain_is_bound_to_the_context() {
    let (mut policy, grant, original) = setup();
    for position in 0..5 {
        let mut ids = ["agent", "session", "task", "run", "action"];
        ids[position] = "replacement";
        let changed = invocation(
            ids,
            SecurityDomain::Sandbox,
            "synthetic.echo",
            1,
            "synthetic:fixture",
            b"input",
        );
        let context = issue(&policy, &grant, &original);
        assert_eq!(
            policy.consume(context, &changed, 0, AdmissionSnapshot::default()),
            Err(AuthorizationError::BindingMismatch)
        );
    }
    let changed = invocation(
        ["agent", "session", "task", "run", "action"],
        SecurityDomain::Office,
        "synthetic.echo",
        1,
        "synthetic:fixture",
        b"input",
    );
    let context = issue(&policy, &grant, &original);
    assert_eq!(
        policy.consume(context, &changed, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::BindingMismatch)
    );
    assert_eq!(policy.spent_action_count(), 0);
}

#[test]
fn equal_revision_does_not_allow_cross_policy_replay() {
    let (policy_a, grant, original) = setup();
    let (mut policy_b, _, _) = setup();
    assert_eq!(policy_a.revision(), policy_b.revision());
    let context = issue(&policy_a, &grant, &original);
    assert_eq!(
        policy_b.consume(context, &original, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::InvalidIssuer)
    );
}

#[test]
fn revocation_disable_and_registry_changes_invalidate_pending_authorization() {
    for change in 0..3 {
        let (mut policy, grant, original) = setup();
        let context = issue(&policy, &grant, &original);
        match change {
            0 => policy.revoke(&grant).unwrap(),
            1 => policy.disable_agent(original.agent_id()).unwrap(),
            _ => policy
                .register_capability(CapabilityDescriptor {
                    id: CapabilityId::new("synthetic.other").unwrap(),
                    version: 1,
                    kind: CapabilityKind::SyntheticRead,
                })
                .unwrap(),
        }
        assert_eq!(
            policy.consume(context, &original, 0, AdmissionSnapshot::default()),
            Err(AuthorizationError::StalePolicy)
        );
        if change == 0 {
            assert!(matches!(
                policy.authorize(&grant, &original, 0, AdmissionSnapshot::default()),
                Err(AuthorizationError::UnknownGrant)
            ));
        }
        if change == 1 {
            assert!(matches!(
                policy.authorize(&grant, &original, 0, AdmissionSnapshot::default()),
                Err(AuthorizationError::AgentDisabled)
            ));
        }
    }
}

#[test]
fn expiry_is_exclusive_and_rechecked_at_dispatch() {
    let (mut policy, grant, original) = setup();
    let context = policy
        .authorize(&grant, &original, 99, AdmissionSnapshot::default())
        .unwrap();
    assert_eq!(
        policy.consume(context, &original, 100, AdmissionSnapshot::default()),
        Err(AuthorizationError::Expired)
    );
    assert!(matches!(
        policy.authorize(&grant, &original, 100, AdmissionSnapshot::default()),
        Err(AuthorizationError::Expired)
    ));
    assert_eq!(policy.spent_action_count(), 0);
}

#[test]
fn one_action_cannot_be_replayed_even_with_multiple_contexts() {
    let (mut policy, grant, original) = setup();
    let first = issue(&policy, &grant, &original);
    let second = issue(&policy, &grant, &original);
    policy
        .consume(first, &original, 0, AdmissionSnapshot::default())
        .unwrap();
    assert_eq!(
        policy.consume(second, &original, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::Replay)
    );
    assert!(matches!(
        policy.authorize(&grant, &original, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::Replay)
    ));
    assert_eq!(policy.spent_action_count(), 1);
}

#[test]
fn action_ledger_is_bounded_and_fails_closed_without_evicting_replay_history() {
    let (mut policy, grant, original) = setup();
    policy.max_tracked_actions = 1;
    let context = issue(&policy, &grant, &original);
    policy
        .consume(context, &original, 0, AdmissionSnapshot::default())
        .unwrap();
    let next = invocation(
        ["agent", "session", "task", "run", "second-action"],
        SecurityDomain::Sandbox,
        "synthetic.echo",
        1,
        "synthetic:fixture",
        b"input",
    );
    assert!(matches!(
        policy.authorize(&grant, &next, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::LedgerFull)
    ));
    assert!(matches!(
        policy.authorize(&grant, &original, 0, AdmissionSnapshot::default()),
        Err(AuthorizationError::Replay)
    ));
}

#[test]
fn revision_overflow_does_not_partially_mutate_policy() {
    let (mut policy, grant, original) = setup();
    policy.revision = u64::MAX;
    assert_eq!(
        policy.revoke(&grant),
        Err(AuthorizationError::RevisionExhausted)
    );
    assert!(policy.grants.contains_key(&grant));
    assert_eq!(
        policy.disable_agent(original.agent_id()),
        Err(AuthorizationError::RevisionExhausted)
    );
    assert!(policy.agents.get(original.agent_id()).unwrap().enabled);
    assert_eq!(
        policy.register_agent(
            Agent::new(AgentId::new("new").unwrap(), "new", SecurityDomain::Sandbox).unwrap()
        ),
        Err(AuthorizationError::RevisionExhausted)
    );
    assert_eq!(policy.agents.len(), 1);
}

#[test]
fn queue_concurrency_and_cost_admission_are_bounded() {
    let b = budget();
    assert_eq!(
        b.admit(AdmissionSnapshot::default()),
        Ok(AdmissionDecision::Start)
    );
    assert_eq!(
        b.admit(AdmissionSnapshot {
            active_runs: 1,
            ..AdmissionSnapshot::default()
        }),
        Ok(AdmissionDecision::Queue)
    );
    assert_eq!(
        b.admit(AdmissionSnapshot {
            active_runs: 1,
            queued_runs: 2,
            ..AdmissionSnapshot::default()
        }),
        Err(AuthorizationError::QueueLimit)
    );
    assert_eq!(
        b.admit(AdmissionSnapshot {
            requested_cost_microunits: 11,
            ..AdmissionSnapshot::default()
        }),
        Err(AuthorizationError::CostLimit)
    );
    assert_eq!(
        b.admit(AdmissionSnapshot {
            reserved_cost_microunits: u64::MAX,
            requested_cost_microunits: 1,
            ..AdmissionSnapshot::default()
        }),
        Err(AuthorizationError::BudgetOverflow)
    );
    assert_eq!(
        b.admit(AdmissionSnapshot {
            active_runs: usize::MAX,
            ..AdmissionSnapshot::default()
        }),
        Err(AuthorizationError::BudgetOverflow)
    );
}

#[test]
fn load_is_rechecked_before_consuming_an_authorization() {
    let (mut policy, grant, original) = setup();
    let context = issue(&policy, &grant, &original);
    assert_eq!(
        policy.consume(
            context,
            &original,
            0,
            AdmissionSnapshot {
                active_runs: 1,
                ..AdmissionSnapshot::default()
            }
        ),
        Err(AuthorizationError::WouldQueue)
    );
    assert_eq!(policy.spent_action_count(), 0);
}

#[test]
fn cross_domain_and_input_over_budget_grants_are_rejected() {
    let (mut policy, grant_id, _) = setup();
    let original = policy.grants.get(&grant_id).unwrap().clone();
    policy.revoke(&grant_id).unwrap();
    let mut changed = original.clone();
    changed.domain = SecurityDomain::Office;
    assert_eq!(
        policy.grant(changed),
        Err(AuthorizationError::ScopeMismatch)
    );
    let mut changed = original.clone();
    changed.resource = ResourceId::new("/private/data").unwrap();
    assert_eq!(
        policy.grant(changed),
        Err(AuthorizationError::ScopeMismatch)
    );
    let mut changed = original;
    changed.budget.max_input_bytes = 4;
    assert_eq!(policy.grant(changed), Err(AuthorizationError::InputLimit));
}

#[test]
fn debug_does_not_expose_authorized_argument_contents() {
    let (policy, grant, original) = setup();
    let context = issue(&policy, &grant, &original);
    assert!(!format!("{context:?}").contains("input"));
}

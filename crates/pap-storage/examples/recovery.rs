//! Synthetic-only recovery walkthrough. Requires a new database path.
use pap_domain::*;
use pap_runtime::{durable::*, MockRequest, RunOutcome};
use pap_storage::SqliteStore;

fn submission(agent: &Agent, id: &str) -> Result<TaskSubmission, DomainError> {
    Ok(TaskSubmission {
        agent_id: agent.id().clone(),
        session_id: SessionId::new(format!("session:{id}"))?,
        task_id: TaskId::new(id)?,
        run_id: RunId::new(format!("run:{id}"))?,
        action_id: ActionId::new(format!("action:{id}"))?,
        grant_id: GrantId::new(format!("grant:{id}"))?,
        capability_version: 1,
        resource: ResourceId::new("synthetic:daily-tasks")?,
        request: MockRequest {
            capability: CapabilityId::new("synthetic.report")?,
            input: "Synthetic tasks: review design; verify recovery".into(),
            work_ms: 5,
            output: "SYNTHETIC REPORT: two tasks prepared; no real accounts queried".into(),
        },
        estimated_cost_microunits: 10,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .ok_or("usage: cargo run -p pap-storage --example recovery -- NEW_DB_PATH")?;
    if path.exists() {
        return Err("demo requires a new database; existing data is preserved".into());
    }
    let limits = StoreLimits::default();
    let owner = Agent::new(
        AgentId::new("demo-agent")?,
        "Synthetic preparation agent",
        SecurityDomain::Sandbox,
    )?;
    let inputs = [
        submission(&owner, "interrupted")?,
        submission(&owner, "queued-after-restart")?,
    ];
    let mut store = SqliteStore::open(&path, limits)?;
    store.register_agent(&owner)?;
    let mut policy = Policy::new(100);
    policy.register_agent(owner.clone())?;
    policy.register_capability(CapabilityDescriptor {
        id: CapabilityId::new("synthetic.report")?,
        version: 1,
        kind: CapabilityKind::SyntheticRead,
    })?;
    for input in &inputs {
        policy.grant(Grant {
            id: input.grant_id.clone(),
            agent_id: owner.id().clone(),
            domain: SecurityDomain::Sandbox,
            capability: input.request.capability.clone(),
            capability_version: 1,
            resource: input.resource.clone(),
            arguments: input.request.canonical_arguments()?,
            budget: ResourceBudget {
                max_concurrent_runs: 4,
                max_queued_runs: 256,
                max_duration_ms: 100,
                max_input_bytes: MAX_ARGUMENT_BYTES,
                max_output_bytes: 1024,
                max_cost_microunits: 1_000_000,
            },
            expires_at_ms: 1000,
        })?;
        store.submit(input.clone())?;
    }
    let claim = store
        .claim_next(&policy, 0)?
        .ok_or("expected first claim")?;
    println!(
        "{}: {:?}; execution intent committed",
        claim.ticket.task_id,
        claim.record.task.state()
    );
    // No simulator was invoked. Drop the claim and reopen the durable database.
    drop(claim);
    drop(store);
    let mut store = SqliteStore::open(&path, limits)?;
    store.recover_interrupted(200)?;
    let unknown = store.get(&inputs[0].task_id)?;
    println!(
        "{}: {:?}; waiting for explicit reconciliation",
        unknown.task.id(),
        unknown.task.state()
    );
    assert!(
        store.claim_next(&policy, 0)?.is_none(),
        "unknown run must retain agent occupancy"
    );
    let proof = Reconciliation {
        results: unknown.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("demo:simulator-never-invoked").unwrap(),
                EvidenceKind::VerifiedFailure,
                subject,
            )
        }),
        reclaimed: unknown.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("demo:no-execution-resources").unwrap(),
                EvidenceKind::ResourcesReclaimed,
                subject,
            )
        }),
    };
    let resolved = store.reconcile(&inputs[0].task_id, unknown.task.revision(), &proof)?;
    println!(
        "{}: {:?}; verified no execution resources remain",
        resolved.task.id(),
        resolved.task.state()
    );
    let completed = execute_next(&mut store, &mut policy, MockControl::default())?
        .ok_or("expected queued task")?;
    println!("{}: {:?}", completed.task.id(), completed.task.state());
    if let Some(execution) = completed.execution {
        if let RunOutcome::Succeeded { output } = execution.outcome {
            println!("{output}");
        }
    }
    let pending = store.pending_outbox(200)?;
    println!(
        "{} durable events pending; repeated reads preserve event IDs",
        pending.len()
    );
    assert_eq!(store.pending_outbox(200)?, pending);
    for event in &pending {
        store.acknowledge(event.id)?;
    }
    println!(
        "{} pending after acknowledgement",
        store.pending_outbox(200)?.len()
    );
    Ok(())
}

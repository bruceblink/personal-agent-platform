use super::*;
use pap_domain::{
    ActionId, CapabilityDescriptor, CapabilityId, CapabilityKind, Evidence, EvidenceId,
    EvidenceKind, Grant, GrantId, ResourceBudget, ResourceId, RunId, SecurityDomain,
};
use pap_runtime::{durable::execute_next, durable::MockControl, MockRequest};

fn agent(id: &str) -> Agent {
    Agent::new(
        AgentId::new(id).unwrap(),
        "synthetic",
        SecurityDomain::Sandbox,
    )
    .unwrap()
}

fn input(owner: &Agent, id: &str) -> TaskSubmission {
    TaskSubmission {
        agent_id: owner.id().clone(),
        session_id: SessionId::new(format!("session:{id}")).unwrap(),
        task_id: TaskId::new(id).unwrap(),
        run_id: RunId::new(format!("run:{id}")).unwrap(),
        action_id: ActionId::new(format!("action:{id}")).unwrap(),
        grant_id: GrantId::new(format!("grant:{id}")).unwrap(),
        capability_version: 1,
        resource: ResourceId::new("synthetic:data").unwrap(),
        request: MockRequest {
            capability: CapabilityId::new("synthetic.read").unwrap(),
            input: "synthetic input".into(),
            output: "synthetic output".into(),
            work_ms: 5,
        },
        estimated_cost_microunits: 7,
    }
}

fn policy(owners: &[Agent], inputs: &[TaskSubmission]) -> Policy {
    let mut policy = Policy::new(16);
    for owner in owners {
        policy.register_agent(owner.clone()).unwrap();
    }
    policy
        .register_capability(CapabilityDescriptor {
            id: CapabilityId::new("synthetic.read").unwrap(),
            version: 1,
            kind: CapabilityKind::SyntheticRead,
        })
        .unwrap();
    for input in inputs {
        policy
            .grant(Grant {
                id: input.grant_id.clone(),
                agent_id: input.agent_id.clone(),
                domain: SecurityDomain::Sandbox,
                capability: input.request.capability.clone(),
                capability_version: 1,
                resource: input.resource.clone(),
                arguments: input.request.canonical_arguments().unwrap(),
                budget: ResourceBudget {
                    max_concurrent_runs: 4,
                    max_queued_runs: 8,
                    max_duration_ms: 10,
                    max_input_bytes: 1024,
                    max_output_bytes: 32,
                    max_cost_microunits: 100,
                },
                expires_at_ms: 100,
            })
            .unwrap();
    }
    policy
}

fn setup() -> (SqliteStore, TaskSubmission, Policy) {
    let owner = agent("one");
    let input = input(&owner, "one");
    let mut store = SqliteStore::open(":memory:", StoreLimits::default()).unwrap();
    store.register_agent(&owner).unwrap();
    let policy = policy(&[owner], std::slice::from_ref(&input));
    (store, input, policy)
}

fn success(input: &TaskSubmission) -> MockExecution {
    MockExecution {
        outcome: RunOutcome::Succeeded {
            output: input.request.output.clone(),
        },
        elapsed_ms: input.request.work_ms,
    }
}

fn reconciliation(record: &TaskRecord) -> Reconciliation {
    Reconciliation {
        results: record.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("test:result-verified").unwrap(),
                EvidenceKind::VerifiedFailure,
                subject,
            )
        }),
        reclaimed: record.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("test:executor-stopped").unwrap(),
                EvidenceKind::ResourcesReclaimed,
                subject,
            )
        }),
    }
}

fn row_count(store: &SqliteStore, table: &str) -> i64 {
    store
        .connection
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn submit_outbox_abort_rolls_back_entities_session_queue_and_reservations() {
    let (mut store, input, _) = setup();
    store.connection.execute_batch("CREATE TRIGGER reject_outbox BEFORE INSERT ON outbox BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(store.submit(input.clone()).is_err());
    for table in [
        "tasks",
        "sessions",
        "runs",
        "actions",
        "events",
        "outbox",
        "queue",
        "reservations",
    ] {
        assert_eq!(row_count(&store, table), 0, "{table}");
    }
    assert_eq!(row_count(&store, "agents"), 1);
    store
        .connection
        .execute_batch("DROP TRIGGER reject_outbox;")
        .unwrap();
    store.submit(input).unwrap();
    assert_eq!(store.events_after(0, 200).unwrap().len(), 2);
}

#[test]
fn claim_outbox_abort_cannot_spend_action_or_reserve_a_worker() {
    let (mut store, input, policy) = setup();
    store.submit(input.clone()).unwrap();
    let before = store.events_after(0, 200).unwrap();
    store.connection.execute_batch("CREATE TRIGGER reject_outbox BEFORE INSERT ON outbox BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(store.claim_next(&policy, 0).is_err());
    assert_eq!(policy.spent_action_count(), 0);
    assert_eq!(row_count(&store, "spent_actions"), 0);
    assert_eq!(row_count(&store, "claims"), 0);
    assert_eq!(row_count(&store, "queue"), 1);
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Queued
    );
    store
        .connection
        .execute_batch("DROP TRIGGER reject_outbox;")
        .unwrap();
    assert!(store.claim_next(&policy, 0).unwrap().is_some());
}

#[test]
fn completion_outbox_abort_preserves_intent_and_all_reservations() {
    let (mut store, input, policy) = setup();
    store.submit(input.clone()).unwrap();
    let claim = store.claim_next(&policy, 0).unwrap().unwrap();
    let before = store.events_after(0, 200).unwrap();
    store.connection.execute_batch("CREATE TRIGGER reject_outbox BEFORE INSERT ON outbox BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(store.complete_mock(&claim.ticket, success(&input)).is_err());
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Running
    );
    assert_eq!(row_count(&store, "claims"), 1);
    assert_eq!(row_count(&store, "reservations"), 1);
    store
        .connection
        .execute_batch("DROP TRIGGER reject_outbox;")
        .unwrap();
    store.complete_mock(&claim.ticket, success(&input)).unwrap();
    assert_eq!(row_count(&store, "claims"), 0);
    assert_eq!(row_count(&store, "reservations"), 0);
    assert_eq!(row_count(&store, "spent_actions"), 1);
}

#[test]
fn reconciliation_failure_rolls_back_result_evidence_and_release() {
    let (mut store, input, policy) = setup();
    store.submit(input.clone()).unwrap();
    store.claim_next(&policy, 0).unwrap().unwrap();
    store.recover_interrupted(1).unwrap();
    let unknown = store.get(&input.task_id).unwrap();
    let evidence = reconciliation(&unknown);
    let before = store.events_after(0, 200).unwrap();
    store.connection.execute_batch("CREATE TRIGGER reject_reclamation BEFORE INSERT ON reclamations WHEN NEW.subject_kind=1 BEGIN SELECT RAISE(ABORT, 'injected'); END;").unwrap();
    assert!(store
        .reconcile(&input.task_id, unknown.task.revision(), &evidence)
        .is_err());
    assert_eq!(row_count(&store, "reclamations"), 0);
    assert_eq!(row_count(&store, "claims"), 1);
    assert_eq!(row_count(&store, "reservations"), 1);
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::OutcomeUnknown
    );
    store
        .connection
        .execute_batch("DROP TRIGGER reject_reclamation;")
        .unwrap();
    store
        .reconcile(&input.task_id, unknown.task.revision(), &evidence)
        .unwrap();
    assert_eq!(row_count(&store, "reclamations"), 3);
    assert_eq!(row_count(&store, "claims"), 0);
    assert_eq!(row_count(&store, "reservations"), 0);
    let references: i64 = store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM reclamations WHERE reference='test:executor-stopped'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(references, 3);
    store
        .connection
        .execute("DELETE FROM reclamations WHERE subject_kind=1", [])
        .unwrap();
    assert!(matches!(
        store.get(&input.task_id),
        Err(StoreError::CorruptData)
    ));
}

#[test]
fn corrupted_snapshot_history_arguments_or_relationship_fails_closed() {
    for mutation in [
        "UPDATE tasks SET revision=3",
        "UPDATE tasks SET state=3",
        "UPDATE events SET from_state=2 WHERE revision=1",
        "UPDATE actions SET arguments=x'00'",
        "UPDATE tasks SET request_input='different synthetic input'",
        "UPDATE runs SET domain=2",
        "UPDATE sessions SET domain=2",
        "UPDATE actions SET capability='synthetic.other'",
        "DELETE FROM events WHERE revision=1",
        "DELETE FROM reservations",
        "DELETE FROM queue",
    ] {
        let (mut store, input, _) = setup();
        store.submit(input.clone()).unwrap();
        // Simulate an externally corrupted file, including a missing event
        // still referenced by the Outbox. Production writes keep foreign keys
        // enabled; restore that setting before exercising the public reader.
        store
            .connection
            .pragma_update(None, "foreign_keys", false)
            .unwrap();
        store.connection.execute(mutation, []).unwrap();
        store
            .connection
            .pragma_update(None, "foreign_keys", true)
            .unwrap();
        assert!(
            matches!(store.get(&input.task_id), Err(StoreError::CorruptData)),
            "{mutation}"
        );
    }
}

#[test]
fn corrupt_claim_spent_generation_or_missing_intent_fails_closed() {
    for mutation in [
        "DELETE FROM spent_actions",
        "UPDATE claims SET generation=2",
        "UPDATE tasks SET generation=2",
        "UPDATE spent_actions SET generation=2",
        "DELETE FROM claims",
    ] {
        let (mut store, input, policy) = setup();
        store.submit(input.clone()).unwrap();
        store.claim_next(&policy, 0).unwrap().unwrap();
        store.connection.execute(mutation, []).unwrap();
        assert!(
            matches!(store.get(&input.task_id), Err(StoreError::CorruptData)),
            "{mutation}"
        );
    }
}

#[test]
fn invalid_mock_completion_cannot_replace_running_state_or_emit_events() {
    let (mut store, input, policy) = setup();
    store.submit(input.clone()).unwrap();
    let claim = store.claim_next(&policy, 0).unwrap().unwrap();
    let before = store.events_after(0, 200).unwrap();
    for execution in [
        MockExecution {
            outcome: RunOutcome::Succeeded {
                output: "x".repeat(33),
            },
            elapsed_ms: 5,
        },
        MockExecution {
            outcome: RunOutcome::Succeeded {
                output: input.request.output.clone(),
            },
            elapsed_ms: 10,
        },
        MockExecution {
            outcome: RunOutcome::Succeeded {
                output: input.request.output.clone(),
            },
            elapsed_ms: u64::MAX,
        },
        MockExecution {
            outcome: RunOutcome::TimedOut,
            elapsed_ms: 5,
        },
        MockExecution {
            outcome: RunOutcome::Failed,
            elapsed_ms: 0,
        },
    ] {
        assert!(store.complete_mock(&claim.ticket, execution).is_err());
        assert_eq!(
            store.get(&input.task_id).unwrap().task.state(),
            TaskState::Running
        );
        assert_eq!(store.events_after(0, 200).unwrap(), before);
    }
}

#[test]
fn queued_cancellation_releases_cost_but_never_recycles_ids_or_total_capacity() {
    let owner = agent("one");
    let first = input(&owner, "first");
    let second = input(&owner, "second");
    let mut store = SqliteStore::open(
        ":memory:",
        StoreLimits {
            max_tasks: 1,
            max_queued: 1,
            max_active: 1,
            max_reserved_cost_microunits: 7,
            ..StoreLimits::default()
        },
    )
    .unwrap();
    store.register_agent(&owner).unwrap();
    store.submit(first.clone()).unwrap();
    store.cancel(&first.task_id, 2).unwrap();
    assert_eq!(row_count(&store, "reservations"), 0);
    assert!(matches!(store.submit(second), Err(StoreError::Capacity)));
    assert_eq!(
        store.submit(first).unwrap().task.state(),
        TaskState::Cancelled
    );
}

#[test]
fn recovery_is_bounded_and_unknown_retains_global_capacity_and_cost() {
    let owners = [agent("one"), agent("two"), agent("three")];
    let inputs = [
        input(&owners[0], "one"),
        input(&owners[1], "two"),
        input(&owners[2], "three"),
    ];
    let policy = policy(&owners, &inputs);
    let mut store = SqliteStore::open(
        ":memory:",
        StoreLimits {
            max_active: 2,
            max_reserved_cost_microunits: 21,
            ..StoreLimits::default()
        },
    )
    .unwrap();
    for owner in &owners {
        store.register_agent(owner).unwrap();
    }
    for input in &inputs {
        store.submit(input.clone()).unwrap();
    }
    store.claim_next(&policy, 0).unwrap().unwrap();
    store.claim_next(&policy, 0).unwrap().unwrap();
    assert_eq!(
        store.recover_interrupted(1).unwrap(),
        vec![inputs[0].task_id.clone()]
    );
    assert!(store.claim_next(&policy, 0).unwrap().is_none());
    assert_eq!(
        store.recover_interrupted(1).unwrap(),
        vec![inputs[1].task_id.clone()]
    );
    assert!(store.recover_interrupted(1).unwrap().is_empty());
    assert_eq!(counts(&store.connection).unwrap().cost, 21);
    assert_eq!(row_count(&store, "claims"), 2);
    let fourth = input(&owners[0], "fourth");
    assert!(matches!(store.submit(fourth), Err(StoreError::Capacity)));
}

#[test]
fn persisted_success_is_revalidated_against_budget_and_result() {
    for mutation in [
        "UPDATE tasks SET execution_output='spoofed'",
        "UPDATE tasks SET execution_elapsed_ms=11",
        "UPDATE tasks SET execution_outcome=1,execution_output=NULL",
        "UPDATE tasks SET max_output_bytes=1",
    ] {
        let (mut store, input, mut policy) = setup();
        store.submit(input.clone()).unwrap();
        execute_next(&mut store, &mut policy, MockControl::default())
            .unwrap()
            .unwrap();
        store.connection.execute(mutation, []).unwrap();
        assert!(
            matches!(store.get(&input.task_id), Err(StoreError::CorruptData)),
            "{mutation}"
        );
    }
}

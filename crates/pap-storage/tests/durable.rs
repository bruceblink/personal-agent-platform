use pap_domain::*;
use pap_runtime::durable::*;
use pap_runtime::{MockCompletion, MockExecution, MockRequest, MockTimeline, RunOutcome};
use pap_storage::SqliteStore;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Barrier,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestDb(PathBuf);
impl TestDb {
    fn new() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "pap-storage-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> PathBuf {
        self.0.join("state.sqlite3")
    }
    fn open(&self) -> SqliteStore {
        SqliteStore::open(self.path(), limits()).unwrap()
    }
}
impl Drop for TestDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn limits() -> StoreLimits {
    StoreLimits {
        max_agents: 4,
        max_tasks: 32,
        max_queued: 8,
        max_active: 2,
        max_reserved_cost_microunits: 100,
    }
}
fn agent(id: &str) -> Agent {
    Agent::new(
        AgentId::new(id).unwrap(),
        "synthetic agent",
        SecurityDomain::Sandbox,
    )
    .unwrap()
}
fn submission(owner: &Agent, id: &str) -> TaskSubmission {
    TaskSubmission {
        agent_id: owner.id().clone(),
        session_id: SessionId::new(format!("session:{id}")).unwrap(),
        task_id: TaskId::new(id).unwrap(),
        run_id: RunId::new(format!("run:{id}")).unwrap(),
        action_id: ActionId::new(format!("action:{id}")).unwrap(),
        grant_id: GrantId::new(format!("grant:{id}")).unwrap(),
        capability_version: 1,
        resource: ResourceId::new("synthetic:tasks").unwrap(),
        request: MockRequest {
            capability: CapabilityId::new("synthetic.report").unwrap(),
            input: "two synthetic tasks".into(),
            work_ms: 5,
            output: "SYNTHETIC: preparation report".into(),
        },
        estimated_cost_microunits: 5,
    }
}
fn policy(owners: &[Agent], tasks: &[TaskSubmission]) -> Policy {
    let mut policy = Policy::new(128);
    for owner in owners {
        policy.register_agent(owner.clone()).unwrap();
    }
    policy
        .register_capability(CapabilityDescriptor {
            id: CapabilityId::new("synthetic.report").unwrap(),
            version: 1,
            kind: CapabilityKind::SyntheticRead,
        })
        .unwrap();
    for task in tasks {
        policy
            .grant(Grant {
                id: task.grant_id.clone(),
                agent_id: task.agent_id.clone(),
                domain: SecurityDomain::Sandbox,
                capability: task.request.capability.clone(),
                capability_version: task.capability_version,
                resource: task.resource.clone(),
                arguments: task.request.canonical_arguments().unwrap(),
                budget: ResourceBudget {
                    max_concurrent_runs: 8,
                    max_queued_runs: 8,
                    max_duration_ms: 100,
                    max_input_bytes: MAX_ARGUMENT_BYTES,
                    max_output_bytes: 64,
                    max_cost_microunits: 100,
                },
                expires_at_ms: 1000,
            })
            .unwrap();
    }
    policy
}
fn reconciliation(record: &TaskRecord) -> Reconciliation {
    Reconciliation {
        results: record.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("test:verified-failure").unwrap(),
                EvidenceKind::VerifiedFailure,
                subject,
            )
        }),
        reclaimed: record.subjects().map(|subject| {
            Evidence::new(
                EvidenceId::new("test:owner-stopped").unwrap(),
                EvidenceKind::ResourcesReclaimed,
                subject,
            )
        }),
    }
}

#[test]
fn queued_task_survives_reopen_and_executes_with_a_fresh_policy() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "restart");
    let initial_events;
    {
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        let record = store.submit(input.clone()).unwrap();
        assert_eq!(record.task.state(), TaskState::Queued);
        initial_events = store.pending_outbox(200).unwrap();
        assert_eq!(initial_events.len(), 2);
    }
    let mut store = db.open();
    assert_eq!(store.pending_outbox(200).unwrap(), initial_events);
    let mut auth = policy(&[owner], std::slice::from_ref(&input));
    let done = execute_next(&mut store, &mut auth, MockControl::default())
        .unwrap()
        .unwrap();
    assert_eq!(done.task.state(), TaskState::Succeeded);
    assert_eq!(done.run.state(), done.task.state());
    assert_eq!(done.action.state(), done.task.state());
    assert_eq!(
        done.execution.unwrap().outcome,
        RunOutcome::Succeeded {
            output: input.request.output.clone()
        }
    );
    drop(store);
    let mut store = db.open();
    let persisted = store.get(&input.task_id).unwrap();
    assert_eq!(persisted.task.state(), TaskState::Succeeded);
    assert_eq!(persisted.task.history().len(), 4);
    assert!(execute_next(&mut store, &mut auth, MockControl::default())
        .unwrap()
        .is_none());
}

#[test]
fn interrupted_claim_is_quarantined_fenced_and_reconciled_before_next_agent_task() {
    let db = TestDb::new();
    let owner = agent("one");
    let first = submission(&owner, "first");
    let second = submission(&owner, "second");
    let mut auth = policy(
        std::slice::from_ref(&owner),
        &[first.clone(), second.clone()],
    );
    let ticket;
    {
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(first.clone()).unwrap();
        store.submit(second.clone()).unwrap();
        ticket = store.claim_next(&auth, 0).unwrap().unwrap().ticket;
    }
    let mut store = db.open();
    assert_eq!(
        store.get(&first.task_id).unwrap().task.state(),
        TaskState::Running
    );
    assert_eq!(
        store.recover_interrupted(200).unwrap(),
        vec![first.task_id.clone()]
    );
    assert!(store.recover_interrupted(200).unwrap().is_empty());
    assert!(store.claim_next(&auth, 0).unwrap().is_none());
    assert!(store
        .complete_mock(
            &ticket,
            MockExecution {
                outcome: RunOutcome::Succeeded {
                    output: "late".into()
                },
                elapsed_ms: 1
            }
        )
        .is_err());
    let unknown = store.get(&first.task_id).unwrap();
    assert_eq!(unknown.task.state(), TaskState::OutcomeUnknown);
    let evidence = reconciliation(&unknown);
    let mut invalid = evidence.clone();
    invalid.reclaimed[1] = invalid.reclaimed[0].clone();
    assert!(store
        .reconcile(&first.task_id, unknown.task.revision(), &invalid)
        .is_err());
    let resolved = store
        .reconcile(&first.task_id, unknown.task.revision(), &evidence)
        .unwrap();
    assert_eq!(resolved.task.state(), TaskState::Failed);
    assert!(resolved.execution.is_none());
    let second_done = execute_next(&mut store, &mut auth, MockControl::default())
        .unwrap()
        .unwrap();
    assert_eq!(second_done.task.id(), &second.task_id);
    assert_eq!(second_done.task.state(), TaskState::Succeeded);
    drop(store);
    let mut store = db.open();
    assert_eq!(
        store.get(&first.task_id).unwrap().task.state(),
        TaskState::Failed
    );
    assert!(store.recover_interrupted(200).unwrap().is_empty());
}

#[test]
fn two_connections_cannot_claim_the_same_task() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "race");
    {
        let mut s = db.open();
        s.register_agent(&owner).unwrap();
        s.submit(input.clone()).unwrap();
    }
    let gate = Arc::new(Barrier::new(2));
    let mut threads = Vec::new();
    for _ in 0..2 {
        let path = db.path();
        let gate = gate.clone();
        let owner = owner.clone();
        let input = input.clone();
        threads.push(std::thread::spawn(move || {
            let mut store = SqliteStore::open(path, limits()).unwrap();
            let auth = policy(&[owner], &[input]);
            gate.wait();
            store.claim_next(&auth, 0).unwrap().is_some()
        }));
    }
    assert_eq!(
        threads
            .into_iter()
            .map(|t| usize::from(t.join().unwrap()))
            .sum::<usize>(),
        1
    );
    let mut store = db.open();
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Running
    );
}

#[test]
fn independent_connections_share_agent_and_global_reservations() {
    let db = TestDb::new();
    let owners = [agent("one"), agent("two"), agent("three")];
    let inputs = [
        submission(&owners[0], "a"),
        submission(&owners[0], "b"),
        submission(&owners[1], "c"),
        submission(&owners[2], "d"),
    ];
    let auth = policy(&owners, &inputs);
    let mut first = db.open();
    for owner in &owners {
        first.register_agent(owner).unwrap();
    }
    for input in &inputs {
        first.submit(input.clone()).unwrap();
    }
    let a = first.claim_next(&auth, 0).unwrap().unwrap();
    assert_eq!(a.ticket.task_id, inputs[0].task_id);
    let mut second = db.open();
    let c = second.claim_next(&auth, 0).unwrap().unwrap();
    assert_eq!(c.ticket.task_id, inputs[2].task_id);
    assert!(first.claim_next(&auth, 0).unwrap().is_none());
    first
        .complete_mock(
            &a.ticket,
            MockExecution {
                outcome: RunOutcome::Failed,
                elapsed_ms: 5,
            },
        )
        .unwrap();
    assert_eq!(
        second.claim_next(&auth, 0).unwrap().unwrap().ticket.task_id,
        inputs[1].task_id
    );
}

#[test]
fn queued_cancellation_and_claim_compete_atomically() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "cancel-race");
    {
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(input.clone()).unwrap();
    }
    let gate = Arc::new(Barrier::new(2));
    let g = gate.clone();
    let path = db.path();
    let id = input.task_id.clone();
    let cancelling = std::thread::spawn(move || {
        let mut s = SqliteStore::open(path, limits()).unwrap();
        g.wait();
        s.cancel(&id, 2).is_ok()
    });
    let mut store = db.open();
    let auth = policy(&[owner], std::slice::from_ref(&input));
    gate.wait();
    let claimed = store.claim_next(&auth, 0).unwrap().is_some();
    let cancelled = cancelling.join().unwrap();
    assert_ne!(claimed, cancelled);
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        if cancelled {
            TaskState::Cancelled
        } else {
            TaskState::Running
        }
    );
}

#[test]
fn running_cancel_requires_evidence_and_late_success_does_not_override_it() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "running-cancel");
    let auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let claimed = store.claim_next(&auth, 0).unwrap().unwrap();
    let waiting = store
        .cancel(&input.task_id, claimed.record.task.revision())
        .unwrap();
    assert_eq!(waiting.task.state(), TaskState::Cancelling);
    let done = store
        .complete_mock(
            &claimed.ticket,
            MockExecution {
                outcome: RunOutcome::Succeeded {
                    output: input.request.output.clone(),
                },
                elapsed_ms: 5,
            },
        )
        .unwrap();
    assert_eq!(done.task.state(), TaskState::Cancelled);
    assert_eq!(done.execution.unwrap().outcome, RunOutcome::Cancelled);
    assert_eq!(
        done.task
            .history()
            .last()
            .unwrap()
            .evidence
            .as_ref()
            .unwrap()
            .kind(),
        EvidenceKind::ResourcesReclaimed
    );
    drop(store);
    let mut store = db.open();
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Cancelled
    );
}

#[test]
fn revoked_queued_work_does_not_claim_consume_or_append_events() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "revoked");
    let mut auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let before = store.events_after(0, 200).unwrap();
    auth.revoke(&input.grant_id).unwrap();
    assert!(matches!(
        execute_next(&mut store, &mut auth, MockControl::default()),
        Err(StoreError::Authorization(_))
    ));
    assert_eq!(auth.spent_action_count(), 0);
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Queued
    );
}

#[test]
fn denied_queue_head_does_not_starve_an_independent_authorized_agent() {
    for cause in ["revoked", "disabled", "closed"] {
        let db = TestDb::new();
        let owners = [agent("blocked"), agent("allowed")];
        let inputs = [
            submission(&owners[0], "head"),
            submission(&owners[1], "tail"),
        ];
        let mut auth = policy(&owners, &inputs);
        let mut store = db.open();
        for owner in &owners {
            store.register_agent(owner).unwrap();
        }
        for input in &inputs {
            store.submit(input.clone()).unwrap();
        }
        match cause {
            "revoked" => auth.revoke(&inputs[0].grant_id).unwrap(),
            "disabled" => store.set_agent_enabled(owners[0].id(), false).unwrap(),
            _ => store.close_session(&inputs[0].session_id).unwrap(),
        }
        let done = execute_next(&mut store, &mut auth, MockControl::default())
            .unwrap()
            .unwrap();
        assert_eq!(done.task.id(), &inputs[1].task_id);
        assert_eq!(done.task.state(), TaskState::Succeeded);
        let blocked = store.get(&inputs[0].task_id).unwrap();
        assert_eq!(blocked.task.state(), TaskState::Queued);
        assert_eq!(blocked.task.revision(), 2);
        assert_eq!(auth.spent_action_count(), 1);
        assert!(execute_next(&mut store, &mut auth, MockControl::default()).is_err());
    }
}

#[test]
fn authorization_revoked_after_claim_closes_known_unstarted_work_and_releases_slot() {
    let db = TestDb::new();
    let owner = agent("one");
    let inputs = [
        submission(&owner, "revoked-claim"),
        submission(&owner, "after-revoke"),
    ];
    let mut auth = policy(std::slice::from_ref(&owner), &inputs);
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    for task in &inputs {
        store.submit(task.clone()).unwrap();
    }
    let claimed = store.claim_next(&auth, 0).unwrap().unwrap();
    auth.revoke(&inputs[0].grant_id).unwrap();
    assert!(matches!(
        execute_claim(&mut store, &mut auth, claimed, MockControl::default()),
        Err(StoreError::Authorization(_))
    ));
    let failed = store.get(&inputs[0].task_id).unwrap();
    assert_eq!(failed.task.state(), TaskState::Failed);
    assert_eq!(
        failed.execution.unwrap().outcome,
        RunOutcome::RejectedUnauthorized
    );
    assert_eq!(auth.spent_action_count(), 0);
    assert_eq!(
        execute_next(&mut store, &mut auth, MockControl::default())
            .unwrap()
            .unwrap()
            .task
            .id(),
        &inputs[1].task_id
    );
}

#[test]
fn mixed_claim_tickets_cannot_execute_or_complete_another_task() {
    let db = TestDb::new();
    let owners = [agent("one"), agent("two")];
    let inputs = [
        submission(&owners[0], "mixed-a"),
        submission(&owners[1], "mixed-b"),
    ];
    let mut auth = policy(&owners, &inputs);
    let mut store = db.open();
    for owner in &owners {
        store.register_agent(owner).unwrap();
    }
    for input in &inputs {
        store.submit(input.clone()).unwrap();
    }
    let mut a = store.claim_next(&auth, 0).unwrap().unwrap();
    let b = store.claim_next(&auth, 0).unwrap().unwrap();
    a.ticket = b.ticket;
    assert!(matches!(
        execute_claim(&mut store, &mut auth, a, MockControl::default()),
        Err(StoreError::CorruptData)
    ));
    assert_eq!(auth.spent_action_count(), 0);
    for input in &inputs {
        assert_eq!(
            store.get(&input.task_id).unwrap().task.state(),
            TaskState::Running
        );
    }
}

#[test]
fn durable_disable_and_session_close_after_claim_prevent_execution_and_release_resources() {
    for close in [false, true] {
        let db = TestDb::new();
        let owner = agent("one");
        let input = submission(&owner, "late-control");
        let mut auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(input.clone()).unwrap();
        let claim = store.claim_next(&auth, 0).unwrap().unwrap();
        if close {
            store.close_session(&input.session_id).unwrap();
        } else {
            store.set_agent_enabled(owner.id(), false).unwrap();
        }
        assert!(execute_claim(&mut store, &mut auth, claim, MockControl::default()).is_err());
        let record = store.get(&input.task_id).unwrap();
        assert_eq!(record.task.state(), TaskState::Failed);
        assert_eq!(
            record.execution.unwrap().outcome,
            RunOutcome::RejectedUnauthorized
        );
        assert_eq!(auth.spent_action_count(), 0);
    }
}

#[test]
fn persisted_disable_closed_session_and_expiry_prevent_dispatch() {
    for cause in ["disabled", "closed", "expired"] {
        let db = TestDb::new();
        let owner = agent("one");
        let input = submission(&owner, cause);
        let mut auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(input.clone()).unwrap();
        match cause {
            "disabled" => store.set_agent_enabled(owner.id(), false).unwrap(),
            "closed" => store.close_session(&input.session_id).unwrap(),
            _ => {}
        }
        drop(store);
        let mut store = db.open();
        assert!(execute_next(
            &mut store,
            &mut auth,
            MockControl {
                now_ms: if cause == "expired" { 1000 } else { 0 },
                ..Default::default()
            }
        )
        .is_err());
        assert_eq!(auth.spent_action_count(), 0);
        assert_eq!(
            store.get(&input.task_id).unwrap().task.state(),
            TaskState::Queued
        );
    }
}

#[test]
fn success_failure_timeout_output_limit_and_virtual_cancel_persist_distinct_results() {
    for case in 0..5 {
        let db = TestDb::new();
        let owner = agent("one");
        let mut input = submission(&owner, "outcome");
        if case == 2 {
            input.request.work_ms = 100;
        }
        if case == 3 {
            input.request.output = "x".repeat(65);
        }
        let mut auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(input.clone()).unwrap();
        let control = MockControl {
            completion: if case == 1 {
                MockCompletion::Failure
            } else {
                MockCompletion::Success
            },
            timeline: MockTimeline {
                cancel_at_ms: (case == 4).then_some(1),
            },
            ..Default::default()
        };
        let result = execute_next(&mut store, &mut auth, control)
            .unwrap()
            .unwrap();
        let expected = [
            TaskState::Succeeded,
            TaskState::Failed,
            TaskState::TimedOut,
            TaskState::Failed,
            TaskState::Cancelled,
        ][case];
        assert_eq!(result.task.state(), expected);
        drop(store);
        let mut store = db.open();
        let restored = store.get(&input.task_id).unwrap();
        assert_eq!(restored.task.state(), expected);
        assert_eq!(restored.execution, result.execution);
    }
}

#[test]
fn idempotent_submission_preserves_identity_and_conflicting_payload_is_rejected() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "duplicate");
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let before = store.events_after(0, 200).unwrap();
    store.submit(input.clone()).unwrap();
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    let mut changed = input.clone();
    changed.request.input.push('x');
    assert!(matches!(store.submit(changed), Err(StoreError::Conflict)));
    for change_run in [false, true] {
        let mut other = submission(
            &owner,
            if change_run {
                "reuse-run"
            } else {
                "reuse-action"
            },
        );
        if change_run {
            other.run_id = input.run_id.clone();
        } else {
            other.action_id = input.action_id.clone();
        }
        assert!(store.submit(other).is_err());
    }
    assert_eq!(store.events_after(0, 200).unwrap(), before);
}

#[test]
fn queue_and_cost_capacity_fail_atomically_but_exact_retries_still_succeed() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "capacity");
    let mut caps = limits();
    caps.max_queued = 1;
    caps.max_reserved_cost_microunits = 5;
    let mut store = SqliteStore::open(db.path(), caps).unwrap();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let before = store.events_after(0, 200).unwrap();
    store.submit(input).unwrap();
    assert!(matches!(
        store.submit(submission(&owner, "excess")),
        Err(StoreError::Capacity)
    ));
    assert_eq!(store.events_after(0, 200).unwrap(), before);
    assert!(matches!(
        store.get(&TaskId::new("excess").unwrap()),
        Err(StoreError::NotFound)
    ));
}

#[test]
fn outbox_is_replayable_acknowledged_per_event_and_pages_have_stable_cursors() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "outbox");
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input).unwrap();
    let all = store.pending_outbox(200).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(store.pending_outbox(200).unwrap(), all);
    let first = store.events_after(0, 1).unwrap();
    assert_eq!(first, all[..1]);
    assert_eq!(store.events_after(first[0].id, 1).unwrap(), all[1..]);
    store.acknowledge(all[0].id).unwrap();
    store.acknowledge(all[0].id).unwrap();
    drop(store);
    let mut store = db.open();
    assert_eq!(store.pending_outbox(200).unwrap(), all[1..]);
    assert_eq!(store.events_after(0, 200).unwrap(), all);
    for limit in [0, 201] {
        assert!(store.events_after(0, limit).is_err());
        assert!(store.pending_outbox(limit).is_err());
    }
    assert!(store.acknowledge(u64::MAX).is_err());
}

#[test]
fn reopening_rejects_inconsistent_limits_and_unknown_schema() {
    let db = TestDb::new();
    drop(db.open());
    let mut changed = limits();
    changed.max_active += 1;
    assert!(matches!(
        SqliteStore::open(db.path(), changed),
        Err(StoreError::ConfigurationMismatch)
    ));
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.pragma_update(None, "user_version", 999).unwrap();
    drop(raw);
    assert!(matches!(
        SqliteStore::open(db.path(), limits()),
        Err(StoreError::UnsupportedSchema)
    ));
}

#[test]
fn invalid_integer_and_argument_bounds_do_not_insert_work() {
    let db = TestDb::new();
    let owner = agent("one");
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    for case in 0..3 {
        let mut task = submission(&owner, "invalid");
        match case {
            0 => task.estimated_cost_microunits = u64::MAX,
            1 => task.request.work_ms = u64::MAX,
            _ => task.request.input = "x".repeat(MAX_ARGUMENT_BYTES),
        }
        assert!(store.submit(task).is_err());
    }
    assert!(store.events_after(0, 200).unwrap().is_empty());
}

#[test]
fn existing_unversioned_user_tables_are_not_mistaken_for_sqlite_system_tables() {
    let db = TestDb::new();
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.execute_batch("CREATE TABLE sqliteX(value TEXT); INSERT INTO sqliteX VALUES('preserve');")
        .unwrap();
    drop(raw);
    assert!(matches!(
        SqliteStore::open(db.path(), limits()),
        Err(StoreError::UnsupportedSchema)
    ));
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    assert_eq!(
        raw.query_row("SELECT value FROM sqliteX", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "preserve"
    );
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn abrupt_process_exit_after_claim_preserves_intent_without_drop_handlers() {
    let db = TestDb::new();
    let owner = agent("child-agent");
    let input = submission(&owner, "child-task");
    {
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(input.clone()).unwrap();
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crash_child_commits_claim_and_exits",
            "--nocapture",
        ])
        .env("PAP_TEST_CRASH_DB", db.path())
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(71),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut store = db.open();
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Running
    );
    assert_eq!(
        store.recover_interrupted(200).unwrap(),
        vec![input.task_id.clone()]
    );
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::OutcomeUnknown
    );
}

#[test]
fn crash_child_commits_claim_and_exits() {
    let Some(path) = std::env::var_os("PAP_TEST_CRASH_DB") else {
        return;
    };
    let owner = agent("child-agent");
    let input = submission(&owner, "child-task");
    let auth = policy(&[owner], &[input]);
    let mut store = SqliteStore::open(PathBuf::from(path), limits()).unwrap();
    assert!(store.claim_next(&auth, 0).unwrap().is_some());
    std::process::exit(71);
}

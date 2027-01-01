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

// Only these synthetic, pre-execution transaction races may retry Busy.
// Every attempt uses the existing 250 ms storage timeout. Exhaustion and
// non-Busy errors fail the test; Busy is never interpreted as an empty queue.
fn retry_busy<T>(mut operation: impl FnMut() -> Result<T, StoreError>) -> Result<T, StoreError> {
    for _ in 0..7 {
        match operation() {
            Err(StoreError::Busy) => std::thread::sleep(std::time::Duration::from_millis(10)),
            result => return result,
        }
    }
    operation()
}

// Inspect the isolated test fixture directly, independently of task loading.
// queue, claims, spent actions, reservations, reserved cost, task generation.
fn claim_ledger(db: &TestDb) -> (i64, i64, i64, i64, i64, i64) {
    let connection = rusqlite::Connection::open(db.path()).unwrap();
    connection
        .query_row(
            "SELECT (SELECT COUNT(*) FROM queue),
                    (SELECT COUNT(*) FROM claims),
                    (SELECT COUNT(*) FROM spent_actions),
                    (SELECT COUNT(*) FROM reservations),
                    (SELECT COALESCE(SUM(cost),0) FROM reservations),
                    (SELECT generation FROM tasks)",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap()
}

#[test]
fn held_writer_lock_returns_busy_without_partial_claim() {
    let db = TestDb::new();
    let owner = agent("one");
    let input = submission(&owner, "held-lock");
    let auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let before = store.get(&input.task_id).unwrap();
    let events = store.events_after(0, 200).unwrap();
    let pending = store.pending_outbox(200).unwrap();
    assert_eq!(claim_ledger(&db), (1, 0, 0, 1, 5, 0));

    let mut blocker = rusqlite::Connection::open(db.path()).unwrap();
    let lock = blocker
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .unwrap();
    assert!(matches!(store.claim_next(&auth, 0), Err(StoreError::Busy)));
    lock.rollback().unwrap();
    drop(blocker);

    let unchanged = store.get(&input.task_id).unwrap();
    assert_eq!(unchanged.task.state(), TaskState::Queued);
    assert_eq!(unchanged.task.revision(), before.task.revision());
    assert_eq!(claim_ledger(&db), (1, 0, 0, 1, 5, 0));
    assert_eq!(store.events_after(0, 200).unwrap(), events);
    assert_eq!(store.pending_outbox(200).unwrap(), pending);

    let claim = store.claim_next(&auth, 0).unwrap().unwrap();
    assert_eq!(claim.ticket.task_id, input.task_id);
    assert_eq!(claim.ticket.generation, 1);
    assert!(store.claim_next(&auth, 0).unwrap().is_none());
    assert_eq!(claim_ledger(&db), (0, 1, 1, 1, 5, 1));
}

#[test]
fn recovery_write_failure_rolls_back_unknown_state_and_retains_claim() {
    let db = TestDb::new();
    let owner = agent("recover-owner");
    let input = submission(&owner, "recover-write-failure");
    let auth = policy(std::slice::from_ref(&owner), std::slice::from_ref(&input));
    let mut store = db.open();
    store.register_agent(&owner).unwrap();
    store.submit(input.clone()).unwrap();
    let claimed = store.claim_next(&auth, 0).unwrap().unwrap();
    let before = store
        .cancel(&input.task_id, claimed.record.task.revision())
        .unwrap();
    assert_eq!(before.task.state(), TaskState::Cancelling);
    let events = store.events_after(0, 200).unwrap();
    let outbox = store.pending_outbox(200).unwrap();
    let ledger = claim_ledger(&db);

    // Only this disposable test database. Inject a transaction failure
    // after recovery has written the new task state and task generation.
    // The production schema and runtime are not modified.
    let injection = rusqlite::Connection::open(db.path()).unwrap();
    injection
        .execute_batch(
            "CREATE TRIGGER test_recovery_abort BEFORE UPDATE OF generation ON claims
         BEGIN SELECT RAISE(ABORT, 'injected recovery write failure'); END;",
        )
        .unwrap();
    assert!(matches!(
        store.recover_interrupted(200),
        Err(StoreError::Conflict)
    ));
    injection
        .execute_batch("DROP TRIGGER test_recovery_abort;")
        .unwrap();
    drop(injection);

    // Reopen after removing the test-only trigger to validate real durable
    // records, not merely an in-memory state snapshot.
    drop(store);
    let mut store = db.open();
    let unchanged = store.get(&input.task_id).unwrap();
    assert_eq!(unchanged.task.state(), TaskState::Cancelling);
    assert_eq!(unchanged.task.revision(), before.task.revision());
    assert_eq!(store.events_after(0, 200).unwrap(), events);
    assert_eq!(store.pending_outbox(200).unwrap(), outbox);
    assert_eq!(claim_ledger(&db), ledger);
    assert!(store.claim_next(&auth, 0).unwrap().is_none());

    assert_eq!(
        store.recover_interrupted(200).unwrap(),
        vec![input.task_id.clone()]
    );
    let recovered = store.get(&input.task_id).unwrap();
    assert_eq!(recovered.task.state(), TaskState::OutcomeUnknown);
    assert_eq!(
        claim_ledger(&db),
        (
            ledger.0,
            ledger.1,
            ledger.2,
            ledger.3,
            ledger.4,
            ledger.5 + 1
        )
    );
    let recovered_events = store.events_after(0, 200).unwrap();
    assert!(recovered_events.len() > events.len());
    assert!(store.recover_interrupted(200).unwrap().is_empty());
    assert_eq!(store.events_after(0, 200).unwrap(), recovered_events);
}

#[test]
fn two_connections_cannot_claim_the_same_task() {
    // Repeat on independent databases without masking errors or weakening
    // the exactly-one-claim assertion. Open both connections before spawning
    // to avoid coupling the test barrier to an opening failure.
    for _ in 0..4 {
        let db = TestDb::new();
        let owner = agent("one");
        let input = submission(&owner, "race");
        let events = {
            let mut store = db.open();
            store.register_agent(&owner).unwrap();
            store.submit(input.clone()).unwrap();
            store.events_after(0, 200).unwrap()
        };
        let connections = [db.open(), db.open()];
        let gate = Arc::new(Barrier::new(2));
        let mut threads = Vec::new();
        for mut store in connections {
            let gate = gate.clone();
            let owner = owner.clone();
            let input = input.clone();
            threads.push(std::thread::spawn(move || {
                let auth = policy(&[owner], &[input]);
                gate.wait();
                retry_busy(|| store.claim_next(&auth, 0))
                    .unwrap()
                    .map(|claim| claim.ticket)
            }));
        }
        let claims: Vec<_> = threads
            .into_iter()
            .filter_map(|thread| thread.join().unwrap())
            .collect();
        assert_eq!(claims.len(), 1);
        assert_eq!(claims[0].task_id, input.task_id);
        assert_eq!(claims[0].generation, 1);

        let mut store = db.open();
        assert_eq!(
            store.get(&input.task_id).unwrap().task.state(),
            TaskState::Running
        );
        assert_eq!(claim_ledger(&db), (0, 1, 1, 1, 5, 1));
        let committed = store.events_after(0, 200).unwrap();
        assert!(committed.starts_with(&events));
        // Task and Run each start once; Action admits, queues and starts.
        assert_eq!(committed.len(), events.len() + 5);
        assert_eq!(store.pending_outbox(200).unwrap(), committed);
    }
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
    let mut cancelling_store = db.open();
    let mut store = db.open();
    let gate = Arc::new(Barrier::new(2));
    let g = gate.clone();
    let id = input.task_id.clone();
    let cancelling = std::thread::spawn(move || {
        g.wait();
        match retry_busy(|| cancelling_store.cancel(&id, 2)) {
            Ok(record) => {
                assert_eq!(record.task.state(), TaskState::Cancelled);
                true
            }
            Err(StoreError::Domain(DomainError::StaleRevision)) => false,
            Err(error) => panic!("unexpected cancellation error: {error:?}"),
        }
    });
    let auth = policy(&[owner], std::slice::from_ref(&input));
    gate.wait();
    let claimed = retry_busy(|| store.claim_next(&auth, 0)).unwrap().is_some();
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
    assert_eq!(
        claim_ledger(&db),
        if cancelled {
            (0, 0, 0, 0, 0, 0)
        } else {
            (0, 1, 1, 1, 5, 1)
        }
    );
    assert_eq!(
        store.pending_outbox(200).unwrap(),
        store.events_after(0, 200).unwrap()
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

// Real SQLite restart boundary, but no real Harness execution or OS-tree
// reclamation. The isolated child below only records cancellation.
#[test]
fn interrupted_cancellation_remains_unknown_after_abrupt_exit() {
    let db = TestDb::new();
    let owner = agent("cancel-owner");
    let first = submission(&owner, "cancel-task");
    let second = submission(&owner, "next-task");
    let auth = policy(
        std::slice::from_ref(&owner),
        &[first.clone(), second.clone()],
    );
    let ticket = {
        let mut store = db.open();
        store.register_agent(&owner).unwrap();
        store.submit(first.clone()).unwrap();
        store.submit(second.clone()).unwrap();
        store.claim_next(&auth, 0).unwrap().unwrap().ticket
    };
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "crash_child_records_cancellation", "--nocapture"])
        .env("PAP_TEST_CANCEL_DB", db.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(72));
    {
        let mut store = db.open();
        assert_eq!(
            store.get(&first.task_id).unwrap().task.state(),
            TaskState::Cancelling
        );
        assert_eq!(
            store.recover_interrupted(200).unwrap(),
            vec![first.task_id.clone()]
        );
        assert!(store.recover_interrupted(200).unwrap().is_empty());
    }
    let mut store = db.open();
    let unknown = store.get(&first.task_id).unwrap();
    assert_eq!(unknown.task.state(), TaskState::OutcomeUnknown);
    let before = store.events_after(0, 128).unwrap().len();
    assert!(store.claim_next(&auth, 0).unwrap().is_none());
    assert!(store
        .complete_mock(
            &ticket,
            MockExecution {
                outcome: RunOutcome::Succeeded {
                    output: "late result".into()
                },
                elapsed_ms: 1,
            }
        )
        .is_err());
    let mut incomplete = reconciliation(&unknown);
    incomplete.reclaimed[1] = incomplete.reclaimed[0].clone();
    assert!(store
        .reconcile(&first.task_id, unknown.task.revision(), &incomplete)
        .is_err());
    assert_eq!(store.events_after(0, 128).unwrap().len(), before);
    drop(store);
    let mut store = db.open();
    let recovered = store.get(&first.task_id).unwrap();
    assert_eq!(recovered.task.revision(), unknown.task.revision());
    assert_eq!(recovered.task.state(), TaskState::OutcomeUnknown);
    assert!(recovered.execution.is_none());
    assert!(store.claim_next(&auth, 0).unwrap().is_none());
}

#[test]
fn crash_child_records_cancellation() {
    let Some(path) = std::env::var_os("PAP_TEST_CANCEL_DB") else {
        return;
    };
    let mut store = SqliteStore::open(PathBuf::from(path), limits()).unwrap();
    let task = TaskId::new("cancel-task").unwrap();
    let record = store.get(&task).unwrap();
    assert_eq!(record.task.state(), TaskState::Running);
    let cancelling = store.cancel(&task, record.task.revision()).unwrap();
    assert_eq!(cancelling.task.state(), TaskState::Cancelling);
    std::process::exit(72);
}

// Opening regression vectors use only private temporary directories. The
// read-only snapshot fixture is an explicit, completed SQLite VACUUM INTO
// image, not a raw copy of an active WAL database.
fn files_in(db: &TestDb) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    std::fs::read_dir(&db.0)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), std::fs::read(entry.path()).unwrap())
        })
        .collect()
}

#[test]
fn explicit_open_modes_and_legacy_defaults_preserve_limits() {
    let db = TestDb::new();
    let path = db.path();
    assert!(SqliteStore::open_existing(&path).is_err());
    assert!(files_in(&db).is_empty());
    drop(rusqlite::Connection::open(&path).unwrap());
    let blank = files_in(&db);
    assert!(matches!(
        SqliteStore::open_existing(&path),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), blank);
    let store = SqliteStore::initialize(&path, limits()).unwrap();
    assert_eq!(store.limits(), limits());
    drop(store);
    assert!(matches!(
        SqliteStore::initialize(&path, limits()),
        Err(StoreError::Conflict)
    ));
    assert_eq!(
        SqliteStore::open_existing(&path).unwrap().limits(),
        limits()
    );
    assert_eq!(
        SqliteStore::open_persisted(&path).unwrap().limits(),
        limits()
    );

    let new_db = TestDb::new();
    let store = SqliteStore::open_persisted(new_db.path()).unwrap();
    assert_eq!(store.limits(), StoreLimits::default());
    drop(store);
    assert_eq!(
        SqliteStore::open_existing(new_db.path()).unwrap().limits(),
        StoreLimits::default()
    );
}

#[test]
fn rejected_unversioned_foreign_database_preserves_bytes_and_journal() {
    let db = TestDb::new();
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.execute_batch(
        "CREATE TABLE foreign_data(value TEXT); INSERT INTO foreign_data VALUES('preserve');",
    )
    .unwrap();
    assert_eq!(
        raw.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
            .unwrap(),
        "delete"
    );
    drop(raw);
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_persisted(db.path()),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
    assert!(matches!(
        SqliteStore::open(db.path(), limits()),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
}

#[test]
fn version_one_with_only_limits_is_not_a_valid_store() {
    let db = TestDb::new();
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.execute_batch(
        "CREATE TABLE store_limits (
            singleton INTEGER PRIMARY KEY, max_agents INTEGER, max_tasks INTEGER,
            max_queued INTEGER, max_active INTEGER, max_reserved_cost INTEGER
        );
        INSERT INTO store_limits VALUES(1,4,32,8,2,100);
        PRAGMA user_version=1;",
    )
    .unwrap();
    drop(raw);
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_existing(db.path()),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
}

#[test]
fn missing_limits_row_and_extra_schema_objects_are_rejected() {
    let db = TestDb::new();
    drop(db.open());
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0))
        .unwrap();
    raw.execute("DELETE FROM store_limits", []).unwrap();
    drop(raw);
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_persisted(db.path()),
        Err(StoreError::CorruptData)
    ));
    assert_eq!(files_in(&db), before);

    let db = TestDb::new();
    drop(db.open());
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0))
        .unwrap();
    raw.execute("CREATE TABLE unexpected_table(id INTEGER)", [])
        .unwrap();
    drop(raw);
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_existing(db.path()),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
}

#[test]
fn concurrent_explicit_initialization_leaves_one_consistent_schema() {
    let db = TestDb::new();
    let gate = Arc::new(Barrier::new(2));
    let mut threads = Vec::new();
    for _ in 0..2 {
        let path = db.path();
        let gate = Arc::clone(&gate);
        threads.push(std::thread::spawn(move || {
            gate.wait();
            SqliteStore::initialize(path, limits()).map(|store| store.limits())
        }));
    }
    let mut successes = 0;
    for thread in threads {
        match thread.join().unwrap() {
            Ok(actual) => {
                assert_eq!(actual, limits());
                successes += 1;
            }
            Err(StoreError::Busy | StoreError::Conflict) => {}
            Err(error) => panic!("unexpected initialization error: {error:?}"),
        }
    }
    // WAL transition can contend after the schema transaction commits. Even
    // if a caller must retry, the single committed schema is authoritative.
    assert!(successes <= 1);
    let store = SqliteStore::open_existing(db.path()).unwrap();
    assert_eq!(store.limits(), limits());
    drop(store);
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    assert_eq!(
        raw.query_row("SELECT COUNT(*) FROM store_limits", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn bounded_read_only_snapshot_preserves_source_and_replays_records() {
    let db = TestDb::new();
    let mut store = db.open();
    let owner = agent("snapshot-agent");
    store.register_agent(&owner).unwrap();
    let input = submission(&owner, "snapshot-task");
    store.submit(input.clone()).unwrap();
    let events = store.events_after(0, 200).unwrap();
    let pending = store.pending_outbox(200).unwrap();
    drop(store);
    let snapshot = db.0.join("snapshot.sqlite3");
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.execute("VACUUM INTO ?1", [snapshot.to_str().unwrap()])
        .unwrap();
    drop(raw);

    let before = files_in(&db);
    let mut reader = SqliteStore::open_read_only(&snapshot, 1024 * 1024).unwrap();
    assert_eq!(reader.limits(), limits());
    assert_eq!(
        reader.get(&input.task_id).unwrap().task.state(),
        TaskState::Queued
    );
    assert_eq!(reader.events_after(0, 200).unwrap(), events);
    assert_eq!(reader.pending_outbox(200).unwrap(), pending);
    drop(reader);
    assert_eq!(files_in(&db), before);
    assert!(matches!(
        SqliteStore::open_read_only(&snapshot, 100),
        Err(StoreError::Capacity)
    ));
    assert!(matches!(
        SqliteStore::open_read_only(db.0.join("missing.sqlite3"), 1024 * 1024),
        Err(StoreError::NotFound)
    ));
    assert_eq!(files_in(&db), before);
}

#[test]
fn strict_read_only_rejects_live_wal_and_snapshot_sidecars_without_writes() {
    let db = TestDb::new();
    let mut store = db.open();
    store.register_agent(&agent("wal-agent")).unwrap();
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_read_only(db.path(), 1024 * 1024),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
    drop(store);

    // A cleanly closed WAL-format file is still not a standalone rollback
    // snapshot. Reject it even when SQLite has removed its WAL/SHM files.
    let before = files_in(&db);
    assert!(matches!(
        SqliteStore::open_read_only(db.path(), 1024 * 1024),
        Err(StoreError::UnsupportedSchema)
    ));
    assert_eq!(files_in(&db), before);
    let snapshot = db.0.join("snapshot.sqlite3");
    let raw = rusqlite::Connection::open(db.path()).unwrap();
    raw.execute("VACUUM INTO ?1", [snapshot.to_str().unwrap()])
        .unwrap();
    drop(raw);
    for suffix in ["-journal", "-wal", "-shm"] {
        let sidecar = db.0.join(format!("snapshot.sqlite3{suffix}"));
        std::fs::write(&sidecar, b"synthetic sidecar").unwrap();
        let before = files_in(&db);
        assert!(matches!(
            SqliteStore::open_read_only(&snapshot, 1024 * 1024),
            Err(StoreError::UnsupportedSchema)
        ));
        assert_eq!(files_in(&db), before);
        std::fs::remove_file(sidecar).unwrap();
    }
}

use pap_domain::*;
use pap_runtime::{
    durable::{TaskStore, TaskSubmission},
    MockRequest,
};
use pap_storage::{SqliteStore, StoreLimits};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestDb(PathBuf);

impl TestDb {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "pap-cli-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.join("state.sqlite3")
    }

    fn snapshot(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        let connection = rusqlite::Connection::open(self.path()).unwrap();
        connection
            .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
            .unwrap();
        path
    }

    fn files(&self) -> BTreeMap<OsString, Vec<u8>> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), fs::read(entry.path()).unwrap())
            })
            .collect()
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn error(output: Output, code: i32, prefix: &str) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with(prefix), "{stderr}");
    assert!(output.stdout.is_empty());
}

fn agent(id: &str, domain: SecurityDomain) -> Agent {
    Agent::new(AgentId::new(id).unwrap(), "Synthetic CLI agent", domain).unwrap()
}

fn initialize(db: &TestDb, owner: &Agent, limits: StoreLimits) {
    let mut store = SqliteStore::initialize(db.path(), limits).unwrap();
    store.register_agent(owner).unwrap();
}

fn submit_args(owner: &str, task: &str) -> [String; 13] {
    [
        owner.into(),
        task.into(),
        format!("session:{task}"),
        format!("run:{task}"),
        format!("action:{task}"),
        format!("grant:{task}"),
        "synthetic.report".into(),
        "1".into(),
        "synthetic:tasks".into(),
        "two synthetic tasks".into(),
        "5".into(),
        "SYNTHETIC REPORT".into(),
        "5".into(),
    ]
}

fn submit(path: &Path, args: &[String; 13]) -> Output {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    invoke("submit", path, &args)
}

#[test]
fn usage_and_help_do_not_open_any_database() {
    let output = Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .output()
        .unwrap();
    error(output, 2, "usage_error:");
    let help = ok(Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .arg("--help")
        .output()
        .unwrap());
    for command in ["events", "get", "ack", "cancel", "submit"] {
        assert!(help.contains(&format!("pap-storage {command} ")));
    }
}

#[test]
fn all_five_commands_preserve_durable_control_plane_contract() {
    let db = TestDb::new();
    let path = db.path();
    let owner = agent("cli-agent", SecurityDomain::Sandbox);
    initialize(&db, &owner, StoreLimits::default());
    let args = submit_args("cli-agent", "cli-task");
    let task = TaskId::new("cli-task").unwrap();
    assert!(ok(submit(&path, &args)).contains("Queued"));
    assert!(ok(submit(&path, &args)).contains("Queued"));

    let mut store = SqliteStore::open_existing(&path).unwrap();
    let queued = store.get(&task).unwrap();
    assert_eq!(queued.task.state(), TaskState::Queued);
    let revision = queued.task.revision().to_string();
    let events = store.events_after(0, 200).unwrap();
    let first_id = events.first().unwrap().id;
    assert!(store
        .pending_outbox(200)
        .unwrap()
        .iter()
        .any(|e| e.id == first_id));
    drop(store);

    let snapshot = db.snapshot("queued.sqlite3");
    let before = db.files();
    assert!(ok(invoke("get", &snapshot, &["cli-task"])).contains("Queued"));
    let default_page = ok(invoke("events", &snapshot, &[]));
    assert_eq!(default_page.lines().count(), events.len());
    let first_page = ok(invoke("events", &snapshot, &["0", "1"]));
    assert_eq!(first_page.lines().count(), 1);
    assert!(first_page.starts_with(&format!("id={first_id} ")));
    let next_page = ok(invoke("events", &snapshot, &[&first_id.to_string(), "200"]));
    assert_eq!(next_page.lines().count(), events.len() - 1);
    assert_eq!(db.files(), before);

    ok(invoke("ack", &path, &[&first_id.to_string()]));
    ok(invoke("ack", &path, &[&first_id.to_string()]));
    error(
        invoke("ack", &path, &["9223372036854775807"]),
        1,
        "ack failed: not_found",
    );
    let mut store = SqliteStore::open_existing(&path).unwrap();
    assert_eq!(store.events_after(0, 200).unwrap(), events);
    assert!(store
        .pending_outbox(200)
        .unwrap()
        .iter()
        .all(|event| event.id != first_id));
    drop(store);

    error(
        invoke("cancel", &path, &["cli-task", "0"]),
        1,
        "cancel failed: stale_revision",
    );
    assert!(ok(invoke("cancel", &path, &["cli-task", &revision])).contains("Cancelled"));
    let mut store = SqliteStore::open_existing(&path).unwrap();
    assert_eq!(store.get(&task).unwrap().task.state(), TaskState::Cancelled);
    drop(store);
    // Historical snapshots are explicitly not live status.
    assert!(ok(invoke("get", &snapshot, &["cli-task"])).contains("Queued"));
    let latest = db.snapshot("cancelled.sqlite3");
    assert!(ok(invoke("get", &latest, &["cli-task"])).contains("Cancelled"));
    error(
        invoke("get", &latest, &["absent-task"]),
        1,
        "get failed: not_found",
    );
}

#[test]
fn valid_commands_never_create_a_missing_database() {
    let db = TestDb::new();
    let path = db.path();
    for (command, args) in [
        ("events", &[][..]),
        ("get", &["task"][..]),
        ("ack", &["1"][..]),
        ("cancel", &["task", "2"][..]),
    ] {
        error(
            invoke(command, &path, args),
            1,
            &format!("{command} failed: not_found"),
        );
        assert!(db.files().is_empty());
    }
    error(
        submit(&path, &submit_args("agent", "task")),
        1,
        "submit failed: not_found",
    );
    assert!(db.files().is_empty());
}

#[test]
fn malformed_commands_are_rejected_before_any_database_access() {
    let db = TestDb::new();
    initialize(
        &db,
        &agent("agent", SecurityDomain::Sandbox),
        StoreLimits::default(),
    );
    // A rollback-mode image exposes accidental read-write opening as a WAL
    // transition, even if the invalid command never performs its mutation.
    let snapshot = db.snapshot("preflight.sqlite3");
    let missing = db.0.join("missing.sqlite3");
    let before = db.files();
    let invalid: &[(&str, &[&str])] = &[
        ("unknown", &[]),
        ("events", &["x"]),
        ("events", &["-1"]),
        ("events", &["9223372036854775808"]),
        ("events", &["0", "0"]),
        ("events", &["0", "201"]),
        ("events", &["0", "1", "extra"]),
        ("get", &[]),
        ("get", &[" invalid"]),
        ("get", &["task", "extra"]),
        ("ack", &[]),
        ("ack", &["0"]),
        ("ack", &["+1"]),
        ("ack", &["9223372036854775808"]),
        ("ack", &["1", "extra"]),
        ("cancel", &["task"]),
        ("cancel", &["task", "65"]),
        ("cancel", &["task", "-1"]),
        ("cancel", &["task", "2", "extra"]),
        ("submit", &["agent"]),
    ];
    for (command, args) in invalid {
        for path in [&snapshot, &missing] {
            error(invoke(command, path, args), 2, "usage_error:");
            assert_eq!(db.files(), before);
        }
    }
    let too_long = "x".repeat(MAX_ARGUMENT_BYTES);
    for (index, value) in [
        (0, " invalid"),
        (7, "0"),
        (7, "4294967296"),
        (8, "personal:files"),
        (9, too_long.as_str()),
        (10, "9223372036854775808"),
        (12, "9223372036854775808"),
    ] {
        let mut args = submit_args("agent", "task");
        args[index] = value.into();
        for path in [&snapshot, &missing] {
            error(submit(path, &args), 2, "usage_error:");
            assert_eq!(db.files(), before);
        }
    }
    let args = submit_args("agent", "task");
    let mut extra: Vec<&str> = args.iter().map(String::as_str).collect();
    extra.push("extra");
    error(invoke("submit", &snapshot, &extra), 2, "usage_error:");
    assert_eq!(db.files(), before);
}

#[test]
fn snapshot_queries_reject_wal_and_sidecars_without_modification() {
    let db = TestDb::new();
    let owner = agent("agent", SecurityDomain::Sandbox);
    let mut store = SqliteStore::initialize(db.path(), StoreLimits::default()).unwrap();
    store.register_agent(&owner).unwrap();
    let before = db.files();
    for (command, args) in [("events", &[][..]), ("get", &["task"][..])] {
        error(
            invoke(command, &db.path(), args),
            1,
            &format!("{command} failed: unsupported_schema"),
        );
        assert_eq!(db.files(), before);
    }
    drop(store);

    let before = db.files();
    error(
        invoke("events", &db.path(), &[]),
        1,
        "events failed: unsupported_schema",
    );
    assert_eq!(db.files(), before);
    let snapshot = db.snapshot("snapshot.sqlite3");
    for suffix in ["-journal", "-wal", "-shm"] {
        let sidecar = db.0.join(format!("snapshot.sqlite3{suffix}"));
        fs::write(&sidecar, b"synthetic sidecar").unwrap();
        let before = db.files();
        error(
            invoke("events", &snapshot, &[]),
            1,
            "events failed: unsupported_schema",
        );
        error(
            invoke("get", &snapshot, &["task"]),
            1,
            "get failed: unsupported_schema",
        );
        assert_eq!(db.files(), before);
        fs::remove_file(sidecar).unwrap();
    }
}

#[test]
fn query_snapshot_budget_is_enforced_before_reading_image() {
    let db = TestDb::new();
    let path = db.path();
    let size = 64 * 1024 * 1024 + 1;
    fs::File::create(&path).unwrap().set_len(size).unwrap();
    error(invoke("events", &path, &[]), 1, "events failed: capacity");
    error(invoke("get", &path, &["task"]), 1, "get failed: capacity");
    assert_eq!(fs::metadata(&path).unwrap().len(), size);
    assert_eq!(fs::read_dir(&db.0).unwrap().count(), 1);
}

#[test]
fn submission_rejects_unregistered_disabled_and_non_sandbox_agents() {
    let db = TestDb::new();
    let path = db.path();
    let mut store = SqliteStore::initialize(&path, StoreLimits::default()).unwrap();
    let disabled = agent("disabled", SecurityDomain::Sandbox);
    store.register_agent(&disabled).unwrap();
    store.set_agent_enabled(disabled.id(), false).unwrap();
    store
        .register_agent(&agent("personal", SecurityDomain::Personal))
        .unwrap();
    drop(store);
    error(
        submit(&path, &submit_args("missing", "one")),
        1,
        "submit failed: not_found",
    );
    error(
        submit(&path, &submit_args("disabled", "two")),
        1,
        "submit failed: authorization_denied",
    );
    error(
        submit(&path, &submit_args("personal", "three")),
        1,
        "submit failed: invalid_input",
    );
    let mut store = SqliteStore::open_existing(&path).unwrap();
    assert!(store.events_after(0, 200).unwrap().is_empty());
    assert!(store.pending_outbox(200).unwrap().is_empty());
}

#[test]
fn queue_and_cost_budgets_reject_new_work_but_preserve_idempotency() {
    let cases = [(1, 100), (2, 5)];
    for (max_queued, max_cost) in cases {
        let db = TestDb::new();
        let path = db.path();
        let owner = agent("agent", SecurityDomain::Sandbox);
        let limits = StoreLimits {
            max_agents: 2,
            max_tasks: 4,
            max_queued,
            max_active: 1,
            max_reserved_cost_microunits: max_cost,
        };
        initialize(&db, &owner, limits);
        let args = submit_args("agent", "first");
        ok(submit(&path, &args));
        let mut store = SqliteStore::open_existing(&path).unwrap();
        let events = store.events_after(0, 200).unwrap();
        let pending = store.pending_outbox(200).unwrap();
        drop(store);
        ok(submit(&path, &args));
        let mut conflict = args.clone();
        conflict[9] = "different request".into();
        error(submit(&path, &conflict), 1, "submit failed: conflict");
        error(
            submit(&path, &submit_args("agent", "second")),
            1,
            "submit failed: capacity",
        );
        let mut store = SqliteStore::open_existing(&path).unwrap();
        assert_eq!(store.events_after(0, 200).unwrap(), events);
        assert_eq!(store.pending_outbox(200).unwrap(), pending);
        assert!(store.get(&TaskId::new("second").unwrap()).is_err());
    }
}

#[test]
fn running_cancellation_is_only_intent_after_restart() {
    let db = TestDb::new();
    let path = db.path();
    let owner = agent("agent", SecurityDomain::Sandbox);
    initialize(&db, &owner, StoreLimits::default());
    let input = TaskSubmission {
        agent_id: owner.id().clone(),
        task_id: TaskId::new("task").unwrap(),
        session_id: SessionId::new("session:task").unwrap(),
        run_id: RunId::new("run:task").unwrap(),
        action_id: ActionId::new("action:task").unwrap(),
        grant_id: GrantId::new("grant:task").unwrap(),
        capability_version: 1,
        resource: ResourceId::new("synthetic:tasks").unwrap(),
        request: MockRequest {
            capability: CapabilityId::new("synthetic.report").unwrap(),
            input: "two synthetic tasks".into(),
            work_ms: 5,
            output: "SYNTHETIC REPORT".into(),
        },
        estimated_cost_microunits: 5,
    };
    ok(submit(&path, &submit_args("agent", "task")));
    let mut policy = Policy::new(16);
    policy.register_agent(owner).unwrap();
    policy
        .register_capability(CapabilityDescriptor {
            id: input.request.capability.clone(),
            version: 1,
            kind: CapabilityKind::SyntheticRead,
        })
        .unwrap();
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
                max_duration_ms: 100,
                max_input_bytes: MAX_ARGUMENT_BYTES,
                max_output_bytes: 1024,
                max_cost_microunits: 100,
            },
            expires_at_ms: 1000,
        })
        .unwrap();
    let mut store = SqliteStore::open_existing(&path).unwrap();
    let claim = store.claim_next(&policy, 0).unwrap().unwrap();
    assert_eq!(claim.record.task.state(), TaskState::Running);
    let revision = claim.record.task.revision().to_string();
    drop(store);
    assert!(ok(invoke("cancel", &path, &["task", &revision])).contains("Cancelling"));
    let mut store = SqliteStore::open_existing(&path).unwrap();
    assert_eq!(
        store.get(&input.task_id).unwrap().task.state(),
        TaskState::Cancelling
    );
    assert!(store.claim_next(&policy, 0).unwrap().is_none());
}

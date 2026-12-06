use pap_domain::{Agent, AgentId, SecurityDomain, TaskId, TaskState};
use pap_storage::{SqliteStore, StoreLimits};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct TestDb(PathBuf);

impl TestDb {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("pap-cli-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.join("state.sqlite3")
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(command: &str, path: &Path, args: &[&str]) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn missing_arguments_preserve_usage_and_exit_code() {
    let output = Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: pap-storage "));
}

#[test]
fn migrated_binary_preserves_synthetic_task_and_event_commands() {
    let db = TestDb::new();
    let path = db.path();
    let limits = StoreLimits::default();
    let owner = Agent::new(
        AgentId::new("cli-agent").unwrap(),
        "Synthetic CLI agent",
        SecurityDomain::Sandbox,
    )
    .unwrap();
    let task = TaskId::new("cli-task").unwrap();
    let mut store = SqliteStore::open(&path, limits).unwrap();
    store.register_agent(&owner).unwrap();
    drop(store);

    run(
        "submit",
        &path,
        &[
            "cli-agent",
            "cli-task",
            "session:cli-task",
            "run:cli-task",
            "action:cli-task",
            "grant:cli-task",
            "synthetic.report",
            "1",
            "synthetic:tasks",
            "two synthetic tasks",
            "5",
            "SYNTHETIC REPORT",
            "5",
        ],
    );
    run("get", &path, &["cli-task"]);

    let mut store = SqliteStore::open(&path, limits).unwrap();
    let queued = store.get(&task).unwrap();
    assert_eq!(queued.task.state(), TaskState::Queued);
    let revision = queued.task.revision().to_string();
    let events = store.events_after(0, 100).unwrap();
    let first_id = events.first().unwrap().id;
    drop(store);

    let output = run("events", &path, &["0", "100"]);
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!("id={first_id} ")));
    run("ack", &path, &[&first_id.to_string()]);

    let mut store = SqliteStore::open(&path, limits).unwrap();
    assert_eq!(store.events_after(0, 100).unwrap(), events);
    assert!(store
        .pending_outbox(100)
        .unwrap()
        .iter()
        .all(|event| event.id != first_id));
    drop(store);

    run("cancel", &path, &["cli-task", &revision]);
    let mut store = SqliteStore::open(&path, limits).unwrap();
    assert_eq!(store.get(&task).unwrap().task.state(), TaskState::Cancelled);
}

#[test]
fn command_does_not_implicitly_initialize_a_missing_store() {
    let db = TestDb::new();
    let path = db.path();
    let output = Command::new(env!("CARGO_BIN_EXE_pap-storage"))
        .arg("events")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!path.exists());
    assert_eq!(fs::read_dir(&db.0).unwrap().count(), 0);
}

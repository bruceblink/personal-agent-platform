//! Test-only data generator. Creates a new directory; never opens an existing
//! target directory or writes user data. The desktop application has no writer.
use pap_domain::{
    ActionId, Agent, AgentId, CapabilityId, GrantId, ResourceId, RunId, SecurityDomain, SessionId,
    TaskId,
};
use pap_runtime::{MockRequest, durable::TaskSubmission};
use pap_storage::{SqliteStore, StoreLimits};
use std::{env, fs, path::PathBuf, process::ExitCode};

fn build(dir: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir(&dir)?;
    let live = dir.join("live.sqlite3");
    let mut store = SqliteStore::initialize(&live, StoreLimits::default())?;
    let owner = Agent::new(
        AgentId::new("history-agent")?,
        "Historical fixture only",
        SecurityDomain::Sandbox,
    )?;
    store.register_agent(&owner)?;
    for n in 1..=3 {
        store.submit(TaskSubmission {
            agent_id: owner.id().clone(),
            session_id: SessionId::new(format!("session-{n}"))?,
            task_id: TaskId::new(format!("task-{n}"))?,
            run_id: RunId::new(format!("run-{n}"))?,
            action_id: ActionId::new(format!("action-{n}"))?,
            grant_id: GrantId::new(format!("grant-{n}"))?,
            capability_version: 1,
            resource: ResourceId::new("synthetic:tasks")?,
            request: MockRequest {
                capability: CapabilityId::new("synthetic.report")?,
                input: "fixture input".into(),
                work_ms: 5,
                output: "fixture output".into(),
            },
            estimated_cost_microunits: 5,
        })?;
    }
    store.cancel(&TaskId::new("task-2")?, 2)?;
    drop(store);
    let image = dir.join("image.sqlite3");
    let c = rusqlite::Connection::open(&live)?;
    c.execute(
        "VACUUM INTO ?1",
        [image.to_str().ok_or("non-UTF8 fixture path")?],
    )?;
    drop(c);
    let empty = dir.join("empty-live.sqlite3");
    drop(SqliteStore::initialize(&empty, StoreLimits::default())?);
    let c = rusqlite::Connection::open(&empty)?;
    c.execute(
        "VACUUM INTO ?1",
        [dir.join("empty.sqlite3")
            .to_str()
            .ok_or("non-UTF8 fixture path")?],
    )?;
    drop(c);
    // Fixture corpus includes a malformed local file; no real database used.
    fs::write(dir.join("corrupt.sqlite3"), b"not a sqlite snapshot")?;
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: history_fixture <new-test-directory>");
        return ExitCode::from(2);
    };
    match build(PathBuf::from(path)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

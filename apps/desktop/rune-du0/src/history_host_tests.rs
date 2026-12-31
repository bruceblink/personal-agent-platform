use super::*;
use pap_domain::{
    ActionId, Agent, AgentId, CapabilityId, GrantId, ResourceId, RunId, SecurityDomain, SessionId,
    TaskId,
};
use pap_runtime::{MockRequest, durable::TaskSubmission};
use pap_storage::{SqliteStore, StoreLimits};
use rune::{CloseResponse, Env, QuitReason, Runtime, Shell};
use std::{
    fs,
    time::{Duration, Instant},
};

fn runtime(args: &[&str]) -> Runtime<State> {
    let state = launch(args.iter().map(std::ffi::OsString::from)).unwrap();
    let mut rt = crate::app()
        .args([])
        .with_state(state)
        .headless_runtime((1000.0, 720.0), Env::default());
    rt.frame(0.0);
    rt
}

fn wait(rt: &mut Runtime<State>) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        rt.frame(0.016);
        let h = rt.state.history.as_ref().unwrap();
        if if rt.state.closing.is_some() {
            h.closed()
        } else {
            !h.pending
        } {
            break;
        }
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    rt.frame(0.016);
}

#[test]
fn unconfigured_history_requires_an_explicit_demo_switch() {
    let mut rt = runtime(&["--history"]);
    assert!(rt.find("overview-counts").is_none());
    rt.click("history-refresh");
    assert!(matches!(
        rt.state.history.as_ref().unwrap().load,
        Load::Unconfigured
    ));
    rt.click("switch-source");
    assert!(rt.find("overview-counts").is_some());
    rt.click("switch-source");
    assert!(rt.find("history-status").is_some());
    assert!(rt.find("overview-counts").is_none());
    assert_eq!(rt.request_close(), CloseResponse::Close);
}

#[test]
fn real_snapshot_pages_selection_recovery_and_close() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pap-rune-window-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("source.db");
    let image = dir.join("image.db");
    let mut store = SqliteStore::initialize(&source, StoreLimits::default()).unwrap();
    let owner = Agent::new(
        AgentId::new("agent").unwrap(),
        "Historical fixture",
        SecurityDomain::Sandbox,
    )
    .unwrap();
    store.register_agent(&owner).unwrap();
    for n in 1..=2 {
        store
            .submit(TaskSubmission {
                agent_id: owner.id().clone(),
                session_id: SessionId::new(format!("session-{n}")).unwrap(),
                task_id: TaskId::new(format!("task-{n}")).unwrap(),
                run_id: RunId::new(format!("run-{n}")).unwrap(),
                action_id: ActionId::new(format!("action-{n}")).unwrap(),
                grant_id: GrantId::new(format!("grant-{n}")).unwrap(),
                capability_version: 1,
                resource: ResourceId::new("synthetic:tasks").unwrap(),
                request: MockRequest {
                    capability: CapabilityId::new("synthetic.report").unwrap(),
                    input: "fixture input".into(),
                    work_ms: 5,
                    output: "fixture output".into(),
                },
                estimated_cost_microunits: 5,
            })
            .unwrap();
    }

    drop(store);
    rusqlite::Connection::open(source)
        .unwrap()
        .execute("VACUUM INTO ?1", [image.to_str().unwrap()])
        .unwrap();
    let before = fs::read(&image).unwrap();
    let mut rt = runtime(&[
        "--snapshot",
        image.to_str().unwrap(),
        "--task",
        "missing",
        "--limit",
        "1",
    ]);
    rt.click("history-refresh");
    wait(&mut rt);
    assert!(matches!(
        rt.state.history.as_ref().unwrap().load,
        Load::Failed(HistoryError::TaskMissing)
    ));
    assert!(rt.find("overview-counts").is_none());
    rt.click("history-reset");
    wait(&mut rt);
    assert!(rt.find("event-1").is_some());
    rt.click("event-1");
    wait(&mut rt);
    assert!(rt.find("history-task").is_some());
    rt.click("history-next");
    wait(&mut rt);
    assert!(rt.find("event-2").is_some());
    assert!(rt.find("event-1").is_none());
    assert!(rt.find("history-task").is_some());
    rt.click("switch-source");
    rt.click("switch-source");
    assert!(rt.find("event-2").is_none());
    assert!(rt.find("history-task").is_none());
    rt.click("history-refresh");
    wait(&mut rt);
    assert!(rt.find("event-2").is_some());
    rt.click("history-refresh");
    let result = rt.request_close();
    if result == CloseResponse::Defer {
        wait(&mut rt);
        assert_eq!(rt.take_shell_request(), Some(Shell::Close));
        assert_eq!(rt.request_close(), CloseResponse::Close);
    }
    assert!(rt.state.closed());
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn switching_away_drops_an_outstanding_reply_and_quit_drains() {
    let missing = std::env::temp_dir().join(format!("pap-du2-no-file-{}", std::process::id()));
    assert!(!missing.exists());
    let mut rt = runtime(&["--snapshot", missing.to_str().unwrap()]);
    let h = rt.state.history.as_mut().unwrap();
    h.request(Request::Refresh);
    h.request(Request::Next);
    assert!(h.pending && !h.enabled());
    h.leave();
    h.visible = true;
    wait(&mut rt);
    assert!(matches!(
        rt.state.history.as_ref().unwrap().load,
        Load::Idle
    ));
    rt.click("history-refresh");
    wait(&mut rt);
    assert!(matches!(
        rt.state.history.as_ref().unwrap().load,
        Load::Failed(HistoryError::SnapshotMissing)
    ));
    if rt.request_quit(QuitReason::User) == rune::QuitResponse::Defer {
        wait(&mut rt);
        assert_eq!(rt.take_shell_request(), Some(Shell::Quit));
    }
    assert!(rt.state.closed());
}

#[test]
fn coordinator_is_joined_before_close_and_failure_is_recorded() {
    for panic in [false, true] {
        let mut history = History::new(None).unwrap();
        let (send, _commands) = mpsc::sync_channel(1);
        let (_results, recv) = mpsc::sync_channel(1);
        let (release, blocked) = mpsc::sync_channel(0);
        history.owner = Some(Owner {
            commands: Some(send),
            results: recv,
            handle: thread::spawn(move || {
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                if panic {
                    panic!("synthetic coordinator failure");
                }
                Ok(())
            }),
        });
        let mut tx = Tx::default();
        history.load = Load::Idle;
        history.close();
        assert!(!history.closed());
        assert!(!history.poll(1.0, &mut tx));
        assert!(!tx.wakes.is_empty());
        release.send(()).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while !history.owner.as_ref().unwrap().handle.is_finished() {
            assert!(Instant::now() < end);
            thread::yield_now();
        }
        // is_finished alone must not count as the acknowledged shutdown.
        assert!(!history.closed());
        assert!(history.poll(2.0, &mut Tx::default()));
        assert!(history.closed());
        assert!(history.owner.is_none());
        assert_eq!(
            history.load,
            if panic {
                Load::Failed(HistoryError::SnapshotUnavailable)
            } else {
                Load::Idle
            }
        );
    }
}

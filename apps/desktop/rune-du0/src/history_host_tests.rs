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

fn fixture_dir() -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    fixture_dir_at(stamp)
}

#[test]
fn identical_clock_readings_do_not_share_snapshot_directories() {
    let first = fixture_dir_at(42);
    let second = fixture_dir_at(42);
    assert_ne!(first, second);
    fs::remove_dir(first).unwrap();
    fs::remove_dir(second).unwrap();
}

fn fixture_dir_at(stamp: u128) -> std::path::PathBuf {
    // A timestamp alone can collide across parallel tests on macOS.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pap-rune-window-{}-{stamp}-{seq}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}

fn check_no_rows(rt: &Runtime<State>) {
    assert!(rt.find("history-status").is_some());
    for key in [
        "overview-counts",
        "history-task",
        "event-1",
        "global-events-0",
    ] {
        assert!(rt.find(key).is_none(), "unexpected {key}");
    }
}

fn check_status(rt: &Runtime<State>, expected: &str) {
    use rune::rune_a11y::{Live, Role};
    let tree = rt.accessibility_tree();
    let mut statuses = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::Status && node.label().is_some());
    let (_, notice) = statuses.next().expect("missing history status");
    assert_eq!(notice.label(), Some(expected));
    assert_eq!(notice.live(), Some(Live::Polite));
    assert!(statuses.next().is_none(), "stale history status");
}

#[test]
fn rejected_snapshots_recover_to_an_explicit_empty_page() {
    use pap_rune_du0::historical::MAX_SNAPSHOT_BYTES;
    let dir = fixture_dir();
    let image = dir.join("image.db");
    let mut rt = runtime(&["--snapshot", image.to_str().unwrap()]);
    // Replace only this synthetic input, between completed reads.
    fs::write(&image, b"not sqlite").unwrap();
    rt.click("history-refresh");
    wait(&mut rt);
    assert_eq!(
        rt.state.history.as_ref().unwrap().load,
        Load::Failed(HistoryError::SnapshotCorrupt)
    );
    check_no_rows(&rt);
    check_status(&rt, "The supplied snapshot failed integrity validation.");
    assert_eq!(fs::read(&image).unwrap(), b"not sqlite");

    let size = MAX_SNAPSHOT_BYTES as u64 + 1;
    fs::File::create(&image).unwrap().set_len(size).unwrap();
    rt.click("history-refresh");
    wait(&mut rt);
    assert_eq!(
        rt.state.history.as_ref().unwrap().load,
        Load::Failed(HistoryError::SnapshotTooLarge)
    );
    check_no_rows(&rt);
    check_status(&rt, "The supplied snapshot exceeds the 64 MiB limit.");
    assert_eq!(fs::metadata(&image).unwrap().len(), size);
    {
        use std::io::Read;
        let mut input = fs::File::open(&image).unwrap();
        let mut block = [0_u8; 8192];
        loop {
            let n = input.read(&mut block).unwrap();
            if n == 0 {
                break;
            }
            assert!(block[..n].iter().all(|&byte| byte == 0));
        }
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

    fs::remove_file(&image).unwrap();
    let source = dir.join("empty.db");
    drop(SqliteStore::initialize(&source, StoreLimits::default()).unwrap());
    rusqlite::Connection::open(source)
        .unwrap()
        .execute("VACUUM INTO ?1", [image.to_str().unwrap()])
        .unwrap();
    let before = fs::read(&image).unwrap();
    rt.click("history-reset");
    wait(&mut rt);
    assert!(matches!(&rt.state.history.as_ref().unwrap().load,
        Load::Ready(page) if page.events.is_empty() && page.next_cursor.is_none()));
    check_no_rows(&rt);
    check_status(&rt, "No global events.");
    rt.click("history-next");
    assert!(!rt.state.history.as_ref().unwrap().pending);
    check_no_rows(&rt);
    check_status(&rt, "No global events.");
    close(&mut rt);
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

fn populated_snapshot(tasks: usize) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = fixture_dir();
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
    for n in 1..=tasks {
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
    (dir, image)
}

#[test]
fn full_history_page_preserves_the_boundary_event() {
    let (dir, image) = populated_snapshot(65);
    let total: i64 =
        rusqlite::Connection::open_with_flags(&image, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row("SELECT count(*) FROM events", [], |row| row.get(0))
            .unwrap();
    assert_eq!(total, 130);
    let before = fs::read(&image).unwrap();
    let mut rt = runtime(&["--snapshot", image.to_str().unwrap(), "--limit", "128"]);
    rt.click("history-refresh");
    wait(&mut rt);
    check_status(&rt, "Global events · after 0 · 128 records");
    for id in 1..=128 {
        assert!(
            rt.find(&format!("event-{id}")).is_some(),
            "missing event {id}"
        );
    }
    assert!(rt.find("event-129").is_none());
    rt.click("history-next");
    wait(&mut rt);
    check_status(&rt, "Global events · after 128 · 2 records");
    assert!(rt.find("event-128").is_none());
    assert!(rt.find("event-129").is_some());
    assert!(rt.find("event-130").is_some());
    check_missing_page_recovery(&mut rt, &image, &before, &["event-129", "event-130"]);
    check_status(&rt, "Global events · after 128 · 2 records");
    assert!(rt.find("event-128").is_none());
    rt.click("history-next");
    assert!(!rt.state.history.as_ref().unwrap().pending);
    close(&mut rt);
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn real_snapshot_pages_selection_recovery_and_close() {
    let (dir, image) = populated_snapshot(2);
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
    check_status(&rt, "Global events · after 0 · 1 record");
    // A sidecar appearing between reads invalidates the displayed page.
    // Use only the isolated VACUUM INTO copy, never the source database.
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = dir.join(format!("image.db{suffix}"));
        fs::write(&sidecar, b"synthetic").unwrap();
        rt.click("history-refresh");
        wait(&mut rt);
        assert_eq!(
            rt.state.history.as_ref().unwrap().load,
            Load::Failed(HistoryError::SnapshotUnsupported)
        );
        check_no_rows(&rt);
        check_status(&rt, HistoryError::SnapshotUnsupported.label());
        rt.click("history-next");
        assert!(!rt.state.history.as_ref().unwrap().pending);
        assert_eq!(fs::read(&sidecar).unwrap(), b"synthetic");
        assert_eq!(fs::read(&image).unwrap(), before);
        fs::remove_file(sidecar).unwrap();
        rt.click("history-refresh");
        wait(&mut rt);
        assert!(rt.find("event-1").is_some());
        check_status(&rt, "Global events · after 0 · 1 record");
    }
    rt.click("event-1");
    wait(&mut rt);
    assert!(rt.find("history-task").is_some());
    rt.click("history-next");
    wait(&mut rt);
    assert!(rt.find("event-2").is_some());
    check_status(&rt, "Global events · after 1 · 1 record");
    assert!(rt.find("event-1").is_none());
    assert!(rt.find("history-task").is_some());
    check_missing_page_recovery(&mut rt, &image, &before, &["event-2"]);
    check_status(&rt, "Global events · after 1 · 1 record");
    assert!(rt.find("event-1").is_none());
    assert!(rt.find("history-task").is_some());
    rt.click("switch-source");
    rt.click("switch-source");
    assert!(rt.find("event-2").is_none());
    assert!(rt.find("history-task").is_none());
    rt.click("history-refresh");
    wait(&mut rt);
    assert!(rt.find("event-2").is_some());
    check_status(&rt, "Global events · after 1 · 1 record");
    rt.click("history-refresh");
    close(&mut rt);
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

fn check_missing_page_recovery(
    rt: &mut Runtime<State>,
    image: &std::path::Path,
    before: &[u8],
    rows: &[&str],
) {
    // Temporarily move the same synthetic file, not a replacement database.
    let parked = image.with_extension("parked");
    fs::rename(image, &parked).unwrap();
    rt.click("history-refresh");
    wait(rt);
    check_no_rows(rt);
    for row in rows {
        assert!(rt.find(row).is_none(), "stale {row}");
    }
    check_status(rt, "The supplied snapshot does not exist.");
    rt.click("history-next");
    assert!(!rt.state.history.as_ref().unwrap().pending);
    assert!(!image.exists());
    assert_eq!(fs::read(&parked).unwrap(), before);

    fs::rename(&parked, image).unwrap();
    rt.click("history-refresh");
    wait(rt);
    for row in rows {
        assert!(rt.find(row).is_some(), "missing {row}");
    }
    assert_eq!(fs::read(image).unwrap(), before);
}

fn close(rt: &mut Runtime<State>) {
    let result = rt.request_close();
    if result == CloseResponse::Defer {
        wait(rt);
        assert_eq!(rt.take_shell_request(), Some(Shell::Close));
        assert_eq!(rt.request_close(), CloseResponse::Close);
    }
    assert!(rt.state.closed());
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

// Diagnostic only: simulated frames are not native display latency.
// Reject a no-op click or a stale page instead of timing an empty frame.
#[test]
#[ignore = "explicit DU2 synthetic headless timing probe"]
fn full_page_refresh_timings() {
    let (dir, image) = populated_snapshot(65);
    let before = fs::read(&image).unwrap();
    for round in 1..=3 {
        let mut rt = runtime(&["--snapshot", image.to_str().unwrap(), "--limit", "128"]);
        // Warm the page before measuring repeated refreshes.
        rt.click("history-refresh");
        wait(&mut rt);
        let mut samples = Vec::with_capacity(100);
        for _ in 0..100 {
            let started = Instant::now();
            rt.click("history-refresh");
            assert!(rt.state.history.as_ref().unwrap().pending);
            while rt.state.history.as_ref().unwrap().pending {
                assert!(started.elapsed() < Duration::from_secs(5));
                thread::sleep(REFRESH_POLL);
                rt.frame(REFRESH_POLL.as_secs_f64());
            }
            rt.frame(0.0);
            let elapsed = started.elapsed().as_micros();
            check_status(&rt, "Global events · after 0 · 128 records");
            assert!(rt.find("event-128").is_some());
            samples.push(elapsed);
        }
        // The burst deliberately drives frames. Once input stops, the last
        // pending poll must drain without leaving a recurring timer.
        assert_history_quiet(&mut rt);
        let closing = Instant::now();
        close(&mut rt);
        let close_us = closing.elapsed().as_micros();
        assert_eq!(fs::read(&image).unwrap(), before);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        for (index, elapsed) in samples.iter().enumerate() {
            println!("DU2_SAMPLE round={round} i={} us={elapsed}", index + 1);
        }
        samples.sort_unstable();
        println!(
            "DU2_HEADLESS round={round} n=100 p50_us={} p95_us={} p99_us={} close_us={close_us}",
            samples[49], samples[94], samples[98]
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn history_poll_wakes_end_after_success_and_failure() {
    let (dir, image) = populated_snapshot(1);
    let mut rt = runtime(&["--snapshot", image.to_str().unwrap()]);
    for missing in [false, true] {
        if missing {
            fs::remove_file(&image).unwrap();
        }
        rt.click("history-refresh");
        rt.frame(0.0);
        assert!(rt.state.history.as_ref().unwrap().pending);
        assert!(rt.wake_deadline().is_some(), "a pending read needs a wake");
        wait(&mut rt);
        if missing {
            assert!(matches!(
                rt.state.history.as_ref().unwrap().load,
                Load::Failed(HistoryError::SnapshotMissing)
            ));
        } else {
            assert!(rt.find("event-1").is_some());
        }
        assert_history_quiet(&mut rt);
    }
    close(&mut rt);
    fs::remove_dir_all(dir).unwrap();
}

fn assert_history_quiet(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        rt.frame(REFRESH_POLL.as_secs_f64());
    }
    assert_eq!(
        rt.wake_deadline(),
        None,
        "idle history kept scheduling polls"
    );
}

#[test]
fn switching_during_task_lookup_requires_a_fresh_read_before_display() {
    let (dir, image) = populated_snapshot(1);
    let before = fs::read(&image).unwrap();
    let mut rt = runtime(&["--snapshot", image.to_str().unwrap(), "--limit", "1"]);
    rt.click("history-refresh");
    wait(&mut rt);
    assert!(rt.find("event-1").is_some());

    // Switch before the host polls, regardless of when the worker completes.
    // Refresh retains the query, not the old result. Reset clears the task.
    let history = rt.state.history.as_mut().unwrap();
    history.request(Request::Task(TaskId::new("task-1").unwrap()));
    assert!(history.pending);
    history.leave();
    history.visible = true;
    wait(&mut rt);
    check_no_rows(&rt);
    assert!(matches!(
        rt.state.history.as_ref().unwrap().load,
        Load::Idle
    ));

    // With the file absent, a refresh must not redisplay the discarded task.
    check_missing_page_recovery(&mut rt, &image, &before, &["event-1", "history-task"]);
    check_status(&rt, "Global events · after 0 · 1 record");
    assert!(rt.find("history-task").is_some());
    rt.click("history-reset");
    wait(&mut rt);
    check_status(&rt, "Global events · after 0 · 1 record");
    assert!(rt.find("event-1").is_some());
    assert!(rt.find("history-task").is_none());
    rt.click("event-1");
    wait(&mut rt);
    assert!(rt.find("history-task").is_some());
    close(&mut rt);
    assert_eq!(fs::read(&image).unwrap(), before);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}

use super::*;
use pap_domain::{ActionId, Agent, CapabilityId, GrantId, ResourceId, SecurityDomain, SessionId};
use pap_runtime::{MockRequest, durable::TaskSubmission};
use pap_storage::{SqliteStore, StoreLimits};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("pap-d3-{}-{stamp}-{n}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn live(&self) -> PathBuf {
        self.0.join("live.sqlite3")
    }
    fn image(&self) -> PathBuf {
        self.0.join("image.sqlite3")
    }
    fn populate(&self) {
        let mut store = SqliteStore::initialize(self.live(), StoreLimits::default()).unwrap();
        let owner = Agent::new(
            AgentId::new("agent").unwrap(),
            "Historical fixture",
            SecurityDomain::Sandbox,
        )
        .unwrap();
        store.register_agent(&owner).unwrap();
        for n in 1..=3 {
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
        let c = rusqlite::Connection::open(self.live()).unwrap();
        c.execute("VACUUM INTO ?1", [self.image().to_str().unwrap()])
            .unwrap();
    }
    fn query(&self, task: Option<&str>, cursor: u64, limit: usize) -> HistoryQuery {
        HistoryQuery::new(
            self.image(),
            task.map(|x| TaskId::new(x).unwrap()),
            cursor,
            limit,
        )
        .unwrap()
    }
    fn files(&self) -> BTreeMap<OsString, Vec<u8>> {
        fs::read_dir(&self.0)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (e.file_name(), fs::read(e.path()).unwrap())
            })
            .collect()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn historical_task_and_events_are_read_only_and_not_live() {
    let f = Fixture::new();
    f.populate();
    let before = f.files();
    let page = HistoricalBackend::new(f.query(Some("task-1"), 0, 128))
        .load()
        .unwrap();
    assert_eq!(page.version, HISTORY_VIEW_VERSION);
    assert_eq!(page.source, HistoricalSource::StandaloneSnapshot);
    let task = page.task.unwrap();
    assert_eq!(task.id, TaskId::new("task-1").unwrap());
    assert_eq!(task.agent_name, "Historical fixture");
    assert_eq!(task.state, TaskState::Queued);
    assert_eq!(task.revision, 2);
    assert!(!page.events.is_empty());
    assert!(page.next_cursor.is_none());
    assert_eq!(f.files(), before);
    let mut live = SqliteStore::open_existing(f.live()).unwrap();
    live.cancel(&TaskId::new("task-1").unwrap(), 2).unwrap();
    drop(live);
    assert_eq!(
        HistoricalBackend::new(f.query(Some("task-1"), 0, 128))
            .load()
            .unwrap()
            .task
            .unwrap()
            .state,
        TaskState::Queued
    );
}

#[test]
fn pagination_lookahead_is_exact_and_no_agent_directory_is_inferred() {
    let f = Fixture::new();
    f.populate();
    let all = HistoricalBackend::new(f.query(None, 0, 128))
        .load()
        .unwrap();
    let mut cursor = 0;
    let mut combined = Vec::new();
    loop {
        let page = HistoricalBackend::new(f.query(None, cursor, 2))
            .load()
            .unwrap();
        assert_eq!(page.source, HistoricalSource::StandaloneSnapshot);
        assert!(page.task.is_none());
        assert!(page.events.len() <= 2);
        combined.extend(page.events);
        match page.next_cursor {
            Some(next) => {
                assert!(next > cursor);
                cursor = next;
            }
            None => break,
        }
    }
    assert_eq!(combined, all.events);
    let last = combined.last().unwrap().id;
    let empty = HistoricalBackend::new(f.query(None, last, 2))
        .load()
        .unwrap();
    assert!(empty.events.is_empty() && empty.next_cursor.is_none());
}

#[test]
fn invalid_queries_are_rejected_before_open() {
    for path in ["", ":memory:", "file:foo"] {
        assert_eq!(
            HistoryQuery::new(path.into(), None, 0, 1),
            Err(HistoryError::InvalidQuery)
        );
    }
    for (cursor, limit) in [(i64::MAX as u64 + 1, 1), (0, 0), (0, MAX_HISTORY_PAGE + 1)] {
        assert_eq!(
            HistoryQuery::new("missing".into(), None, cursor, limit),
            Err(HistoryError::InvalidQuery)
        );
    }
}

#[test]
fn missing_file_and_missing_task_are_distinct_without_creating_file() {
    let f = Fixture::new();
    assert_eq!(
        HistoricalBackend::new(f.query(None, 0, 10)).load(),
        Err(HistoryError::SnapshotMissing)
    );
    assert!(f.files().is_empty());
    f.populate();
    let before = f.files();
    assert_eq!(
        HistoricalBackend::new(f.query(Some("missing"), 0, 10)).load(),
        Err(HistoryError::TaskMissing)
    );
    assert_eq!(f.files(), before);
}

#[test]
fn corrupt_and_oversized_snapshots_rejected_without_mutation() {
    let f = Fixture::new();
    fs::write(f.image(), b"not sqlite").unwrap();
    assert_eq!(
        HistoricalBackend::new(f.query(None, 0, 10)).load(),
        Err(HistoryError::SnapshotCorrupt)
    );
    assert_eq!(fs::read(f.image()).unwrap(), b"not sqlite");
    File::create(f.image())
        .unwrap()
        .set_len(MAX_SNAPSHOT_BYTES as u64 + 1)
        .unwrap();
    assert_eq!(
        HistoricalBackend::new(f.query(None, 0, 10)).load(),
        Err(HistoryError::SnapshotTooLarge)
    );
    assert_eq!(
        fs::metadata(f.image()).unwrap().len(),
        MAX_SNAPSHOT_BYTES as u64 + 1
    );
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
}

#[test]
fn rejects_wal_database_and_all_sidecars() {
    let f = Fixture::new();
    f.populate();
    // Independently exercise WAL header rejection, without relying on a
    // sidecar that SQLite may remove when its final connection closes.
    let wal_header = f.0.join("wal-header.sqlite3");
    let producer = rusqlite::Connection::open(f.live()).unwrap();
    let journal: String = producer
        .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal, "wal");
    producer
        .pragma_update(None, "wal_autocheckpoint", 0)
        .unwrap();
    producer
        .execute("UPDATE store_limits SET max_agents=max_agents+1", [])
        .unwrap();
    assert!(fs::metadata(f.0.join("live.sqlite3-wal")).unwrap().len() > 32);
    fs::copy(f.live(), &wal_header).unwrap();
    drop(producer);
    assert_eq!(&fs::read(&wal_header).unwrap()[18..20], &[2, 2]);
    assert_eq!(&fs::read(f.image()).unwrap()[18..20], &[1, 1]);
    for suffix in ["-wal", "-shm", "-journal"] {
        assert!(!f.0.join(format!("wal-header.sqlite3{suffix}")).exists());
    }
    let q = HistoryQuery::new(wal_header, None, 0, 10).unwrap();
    let before = f.files();
    assert_eq!(
        HistoricalBackend::new(q).load(),
        Err(HistoryError::SnapshotUnsupported)
    );
    assert_eq!(f.files(), before);
    for suffix in ["-wal", "-shm", "-journal"] {
        let path = f.0.join(format!("image.sqlite3{suffix}"));
        fs::write(&path, b"sidecar").unwrap();
        let before = f.files();
        assert_eq!(
            HistoricalBackend::new(f.query(None, 0, 10)).load(),
            Err(HistoryError::SnapshotUnsupported)
        );
        assert_eq!(f.files(), before);
        fs::remove_file(path).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlink_to_snapshot() {
    let f = Fixture::new();
    f.populate();
    let path = f.0.join("alias");
    std::os::unix::fs::symlink(f.image(), &path).unwrap();
    let q = HistoryQuery::new(path, None, 0, 10).unwrap();
    let before = fs::read(f.image()).unwrap();
    assert_eq!(
        HistoricalBackend::new(q).load(),
        Err(HistoryError::SnapshotUnsupported)
    );
    assert_eq!(fs::read(f.image()).unwrap(), before);
}

#[test]
fn session_reserves_only_one_worker_and_clears_old_data() {
    let f = Fixture::new();
    f.populate();
    let mut absent = HistorySession::new(None);
    assert_eq!(absent.state(), &HistoryLoadState::Unconfigured);
    assert!(absent.begin_refresh().is_none());
    let mut session = HistorySession::new(Some(f.query(None, 0, 2)));
    assert_eq!(session.state(), &HistoryLoadState::Idle);
    let first = session.begin_refresh().unwrap();
    assert_eq!(session.state(), &HistoryLoadState::Loading);
    assert!(session.begin_refresh().is_none());
    assert!(session.begin_task(TaskId::new("task-1").unwrap()).is_none());
    assert!(session.begin_next().is_none());
    let page = HistoricalBackend::new(first.query().clone())
        .load()
        .unwrap();
    let next = page.next_cursor.unwrap();
    assert!(session.complete(&first, Ok(page.clone())));
    assert!(matches!(session.state(), HistoryLoadState::Ready(_)));
    let second = session.begin_next().unwrap();
    assert_eq!(second.query().cursor(), next);
    assert_eq!(session.state(), &HistoryLoadState::Loading);
    assert!(!session.complete(&first, Ok(page)));
    assert!(session.complete(&second, Err(HistoryError::SnapshotMissing)));
    assert_eq!(
        session.state(),
        &HistoryLoadState::Failed(HistoryError::SnapshotMissing)
    );
    assert!(session.begin_refresh().is_some());
}

#[test]
fn mismatched_page_and_generation_are_rejected() {
    let f = Fixture::new();
    f.populate();
    let mut session = HistorySession::new(Some(f.query(None, 0, 2)));
    let ticket = session.begin_task(TaskId::new("task-1").unwrap()).unwrap();
    let wrong = HistoricalBackend::new(f.query(None, 0, 2)).load().unwrap();
    assert!(session.complete(&ticket, Ok(wrong)));
    assert_eq!(
        session.state(),
        &HistoryLoadState::Failed(HistoryError::InvalidPage)
    );
    assert!(!session.complete(&ticket, Err(HistoryError::SnapshotMissing)));
    let next = session.begin_refresh().unwrap();
    let mut page = HistoricalBackend::new(next.query().clone()).load().unwrap();
    page.next_cursor = Some(9999);
    assert!(session.complete(&next, Ok(page)));
    assert_eq!(
        session.state(),
        &HistoryLoadState::Failed(HistoryError::InvalidPage)
    );
    session.generation = u64::MAX;
    assert!(session.begin_refresh().is_none());
    assert_eq!(
        session.state(),
        &HistoryLoadState::Failed(HistoryError::GenerationExhausted)
    );
}

#[test]
fn reset_recovers_missing_task_and_resets_cursor_without_changing_source() {
    let f = Fixture::new();
    f.populate();
    let mut session = HistorySession::new(Some(f.query(Some("missing"), 3, 2)));
    let first = session.begin_refresh().unwrap();
    assert!(session.begin_reset().is_none());
    assert!(session.complete(&first, HistoricalBackend::new(first.query().clone()).load()));
    assert_eq!(
        session.state(),
        &HistoryLoadState::Failed(HistoryError::TaskMissing)
    );
    let next = session.begin_reset().unwrap();
    assert_eq!(next.query().path(), f.image());
    assert_eq!(next.query().cursor(), 0);
    assert_eq!(next.query().task_id(), None);
    assert!(session.complete(&next, HistoricalBackend::new(next.query().clone()).load()));
    assert!(
        matches!(session.state(), HistoryLoadState::Ready(page) if page.task.is_none() && !page.events.is_empty())
    );
}

#[test]
fn launch_query_drives_session_and_backend_without_changing_snapshot() {
    use crate::launch::{Launch, parse_launch};

    let fixture = Fixture::new();
    fixture.populate();
    let before = fixture.files();
    let args = [
        OsString::from("--snapshot"),
        fixture.image().into_os_string(),
        OsString::from("--task"),
        OsString::from("task-1"),
        OsString::from("--limit"),
        OsString::from("2"),
    ];
    let Launch::History(Some(query)) = parse_launch(args.into_iter()).unwrap() else {
        panic!("expected an explicit historical query");
    };
    let mut session = HistorySession::new(Some(query));
    assert_eq!(session.state(), &HistoryLoadState::Idle);
    let first = session.begin_refresh().unwrap();
    assert!(session.begin_refresh().is_none());
    let page = HistoricalBackend::new(first.query().clone())
        .load()
        .unwrap();
    assert_eq!(page.task.as_ref().unwrap().id.as_str(), "task-1");
    assert_eq!(page.events.len(), 2);
    let cursor = page.next_cursor.unwrap();
    assert_eq!(page.events.last().unwrap().id, cursor);
    assert!(session.complete(&first, Ok(page.clone())));
    let next = session.begin_next().unwrap();
    assert_eq!(next.query().cursor(), cursor);
    let next_page = HistoricalBackend::new(next.query().clone()).load().unwrap();
    let complete = HistoricalBackend::new(fixture.query(Some("task-1"), 0, 128))
        .load()
        .unwrap();
    assert!(complete.events.len() >= 4);
    assert_eq!(next_page.task, page.task);
    assert_eq!(next_page.events, complete.events[2..4]);
    assert!(next_page.events[0].id > cursor);
    assert!(session.complete(&next, Ok(next_page)));
    assert!(!session.complete(&first, Ok(page)));
    assert_eq!(fixture.files(), before);
}

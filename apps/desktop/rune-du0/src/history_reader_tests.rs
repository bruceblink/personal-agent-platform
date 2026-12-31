use super::*;
use crate::historical::HistoricalSource;
use pap_storage::{SqliteStore, StoreLimits};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);

fn configured() -> HistoryReader {
    HistoryReader::new(Some(
        HistoryQuery::new("unused".into(), None, 0, 2).unwrap(),
    ))
}

fn settle(reader: &mut HistoryReader) -> Completion {
    let deadline = Instant::now() + LIMIT;
    loop {
        let result = reader.poll();
        if result != Completion::Pending {
            return result;
        }
        assert!(Instant::now() < deadline, "worker was not reaped");
        thread::yield_now();
    }
}

fn held(reader: &mut HistoryReader) -> mpsc::Sender<()> {
    let (release, wait) = mpsc::channel();
    let (started, ready) = mpsc::channel();
    let owner = thread::current().id();
    assert!(
        reader
            .start(Request::Refresh, move |_| {
                assert_ne!(owner, thread::current().id());
                started.send(()).unwrap();
                wait.recv_timeout(LIMIT).unwrap();
                Err(HistoryError::SnapshotCorrupt)
            })
            .unwrap()
    );
    ready.recv_timeout(LIMIT).unwrap();
    release
}

#[test]
fn invalidation_does_not_free_the_slot_or_publish_a_late_failure() {
    let mut reader = configured();
    let release = held(&mut reader);
    assert_eq!(reader.state(), &HistoryLoadState::Loading);
    assert!(!reader.request(Request::Refresh).unwrap());
    reader.invalidate();
    assert_eq!(reader.poll(), Completion::Pending);
    assert!(!reader.request(Request::Reset).unwrap());
    release.send(()).unwrap();
    assert_eq!(settle(&mut reader), Completion::Discarded);
    assert_eq!(reader.state(), &HistoryLoadState::Idle);
    assert!(
        reader
            .start(Request::Refresh, |_| Err(HistoryError::SnapshotMissing))
            .unwrap()
    );
    assert_eq!(settle(&mut reader), Completion::Published);
    assert_eq!(
        reader.state(),
        &HistoryLoadState::Failed(HistoryError::SnapshotMissing)
    );
}

#[test]
fn close_is_idempotent_and_only_finishes_after_join() {
    let mut reader = configured();
    let release = held(&mut reader);
    reader.begin_close();
    reader.begin_close();
    assert!(!reader.is_closed());
    assert_eq!(reader.poll(), Completion::Pending);
    release.send(()).unwrap();
    assert_eq!(settle(&mut reader), Completion::Discarded);
    assert!(reader.is_closed());
    assert!(!reader.request(Request::Refresh).unwrap());
    assert_eq!(reader.poll(), Completion::Idle);
}

#[test]
fn finished_but_unjoined_success_cannot_cross_a_source_switch() {
    let mut reader = configured();
    assert!(
        reader
            .start(Request::Refresh, |_| Ok(HistoricalPage {
                version: crate::historical::HISTORY_VIEW_VERSION,
                source: HistoricalSource::StandaloneSnapshot,
                loaded_at: None,
                task: None,
                events: vec![],
                cursor: 0,
                next_cursor: None,
            }))
            .unwrap()
    );
    let deadline = Instant::now() + LIMIT;
    while !reader.active.as_ref().unwrap().handle.is_finished() {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    reader.invalidate();
    assert!(!reader.request(Request::Refresh).unwrap());
    assert_eq!(reader.poll(), Completion::Discarded);
    assert_eq!(reader.state(), &HistoryLoadState::Idle);
}

#[test]
fn panic_is_reaped_and_no_query_does_not_start_a_thread() {
    let mut empty = HistoryReader::new(None);
    assert!(!empty.request(Request::Refresh).unwrap());
    assert_eq!(empty.state(), &HistoryLoadState::Unconfigured);
    let mut reader = configured();
    assert!(
        reader
            .start(Request::Refresh, |_| panic!("synthetic"))
            .unwrap()
    );
    assert_eq!(settle(&mut reader), Completion::WorkerFailed);
    assert_eq!(
        reader.state(),
        &HistoryLoadState::Failed(HistoryError::SnapshotUnavailable)
    );
    assert!(
        reader
            .start(Request::Reset, |_| Err(HistoryError::SnapshotCorrupt))
            .unwrap()
    );
    assert_eq!(settle(&mut reader), Completion::Published);
}

#[test]
fn real_read_only_empty_snapshot_recovers_from_missing_task() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pap-du2-reader-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("input.sqlite");
    let image = dir.join("snapshot.sqlite");
    drop(SqliteStore::initialize(&source, StoreLimits::default()).unwrap());
    rusqlite::Connection::open(source)
        .unwrap()
        .execute("VACUUM INTO ?1", [image.to_str().unwrap()])
        .unwrap();
    let before = std::fs::read(&image).unwrap();
    let query = HistoryQuery::new(image.clone(), None, 0, 128).unwrap();
    let mut reader = HistoryReader::new(Some(query));
    assert!(
        reader
            .request(Request::Task(TaskId::new("missing").unwrap()))
            .unwrap()
    );
    assert_eq!(settle(&mut reader), Completion::Published);
    assert_eq!(
        reader.state(),
        &HistoryLoadState::Failed(HistoryError::TaskMissing)
    );
    assert!(reader.request(Request::Reset).unwrap());
    assert_eq!(settle(&mut reader), Completion::Published);
    assert!(matches!(reader.state(), HistoryLoadState::Ready(page) if page.events.is_empty()));
    assert!(!reader.request(Request::Next).unwrap());
    assert_eq!(std::fs::read(&image).unwrap(), before);
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = dir.join(format!("snapshot.sqlite{suffix}"));
        assert!(!sidecar.exists());
        std::fs::write(&sidecar, b"synthetic").unwrap();
        assert!(reader.request(Request::Refresh).unwrap());
        assert_eq!(settle(&mut reader), Completion::Published);
        assert_eq!(
            reader.state(),
            &HistoryLoadState::Failed(HistoryError::SnapshotUnsupported)
        );
        assert_eq!(std::fs::read(&image).unwrap(), before);
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"synthetic");
        std::fs::remove_file(sidecar).unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

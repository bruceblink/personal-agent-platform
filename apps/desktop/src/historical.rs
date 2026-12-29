//! D3 read-only adapter for one explicitly supplied stable historical image.
//!
//! This is intentionally separate from the synthetic D2 Snapshot. It is not
//! a live connection or a complete task/agent list, and it never falls back
//! to demo data. The GUI must call load on a bounded background I/O worker,
//! not on its UI thread. The host must supply a stable standalone rollback
//! image and keep it stable for cursor pagination. No automatic snapshot
//! creation or authoritative database access is offered.
use crate::client::local_load_time;
use pap_domain::{ActionId, AgentId, EvidenceSubject, RunId, TaskId, TaskState};
use pap_storage::{ReadOnlySqliteStore, StoreError};
use std::path::{Path, PathBuf};

pub const HISTORY_VIEW_VERSION: u16 = 1;
pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
/// The existing store permits 200 rows; use at most 129 (one lookahead).
pub const MAX_HISTORY_PAGE: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoryError {
    InvalidQuery,
    SnapshotMissing,
    TaskMissing,
    SnapshotUnsupported,
    SnapshotCorrupt,
    SnapshotTooLarge,
    SnapshotBusy,
    SnapshotUnavailable,
    InvalidPage,
    GenerationExhausted,
}

impl HistoryError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::InvalidQuery => "Invalid historical query.",
            Self::SnapshotMissing => "The supplied snapshot does not exist.",
            Self::TaskMissing => "The requested task is absent from this snapshot.",
            Self::SnapshotUnsupported => {
                "A stable standalone rollback-mode PAP snapshot is required."
            }
            Self::SnapshotCorrupt => "The supplied snapshot failed integrity validation.",
            Self::SnapshotTooLarge => "The supplied snapshot exceeds the 64 MiB limit.",
            Self::SnapshotBusy => "The snapshot changed during reading.",
            Self::SnapshotUnavailable => "The supplied snapshot could not be read.",
            Self::InvalidPage => "The event page failed cursor validation.",
            Self::GenerationExhausted => "Historical refresh generation exhausted.",
        }
    }
}

#[derive(Clone, Copy)]
enum ReadStage {
    Open,
    Task,
    Events,
}

fn map_error(error: StoreError, stage: ReadStage) -> HistoryError {
    match error {
        StoreError::NotFound => match stage {
            ReadStage::Open => HistoryError::SnapshotMissing,
            ReadStage::Task => HistoryError::TaskMissing,
            ReadStage::Events => HistoryError::SnapshotCorrupt,
        },
        StoreError::InvalidInput | StoreError::UnsupportedSchema => match stage {
            ReadStage::Open => HistoryError::SnapshotUnsupported,
            _ => HistoryError::SnapshotCorrupt,
        },
        StoreError::Capacity => match stage {
            ReadStage::Open => HistoryError::SnapshotTooLarge,
            _ => HistoryError::SnapshotCorrupt,
        },
        StoreError::CorruptData | StoreError::Domain(_) | StoreError::ConfigurationMismatch => {
            HistoryError::SnapshotCorrupt
        }
        StoreError::Busy => HistoryError::SnapshotBusy,
        _ => HistoryError::SnapshotUnavailable,
    }
}

/// Immutable, host-supplied query. Validate all parameters before touching
/// the filesystem; no implicit current directory or special SQLite URI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryQuery {
    path: PathBuf,
    task: Option<TaskId>,
    cursor: u64,
    limit: usize,
}

impl HistoryQuery {
    pub fn new(
        path: PathBuf,
        task: Option<TaskId>,
        cursor: u64,
        limit: usize,
    ) -> Result<Self, HistoryError> {
        let raw = path.as_os_str().as_encoded_bytes();
        if raw.is_empty()
            || raw == b":memory:"
            || raw.starts_with(b"file:")
            || cursor > i64::MAX as u64
            || !(1..=MAX_HISTORY_PAGE).contains(&limit)
        {
            return Err(HistoryError::InvalidQuery);
        }
        Ok(Self {
            path,
            task,
            cursor,
            limit,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn task_id(&self) -> Option<&TaskId> {
        self.task.as_ref()
    }
    pub fn cursor(&self) -> u64 {
        self.cursor
    }
    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn at_cursor(&self, cursor: u64) -> Result<Self, HistoryError> {
        Self::new(self.path.clone(), self.task.clone(), cursor, self.limit)
    }

    pub fn with_task(&self, task: TaskId) -> Self {
        let mut next = self.clone();
        next.task = Some(task);
        next
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoricalSource {
    /// Always historical, never a claim of current connection or freshness.
    StandaloneSnapshot,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoricalTask {
    pub id: TaskId,
    pub agent_id: AgentId,
    /// Agent associated with this particular task; not a directory or status.
    pub agent_name: String,
    pub state: TaskState,
    pub revision: u64,
    pub run_id: RunId,
    pub run_state: TaskState,
    pub action_id: ActionId,
    pub action_state: TaskState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoricalEvent {
    pub id: u64,
    pub task_id: TaskId,
    pub subject: EvidenceSubject,
    pub revision: u64,
    pub from: TaskState,
    pub to: TaskState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoricalPage {
    pub version: u16,
    pub source: HistoricalSource,
    /// Local observation only. The source's creation/freshness is unknown.
    pub loaded_at: Option<u64>,
    pub task: Option<HistoricalTask>,
    pub events: Vec<HistoricalEvent>,
    pub cursor: u64,
    pub next_cursor: Option<u64>,
}

pub struct HistoricalBackend {
    query: HistoryQuery,
}

impl HistoricalBackend {
    pub fn new(query: HistoryQuery) -> Self {
        Self { query }
    }

    /// Blocking, bounded input and event page. Each invocation uses a single
    /// in-memory ReadOnlySqliteStore image for both task and events. This is
    /// not an OS read deadline; use only trusted stable local regular files.
    pub fn load(&self) -> Result<HistoricalPage, HistoryError> {
        let mut store = ReadOnlySqliteStore::open_snapshot(self.query.path(), MAX_SNAPSHOT_BYTES)
            .map_err(|e| map_error(e, ReadStage::Open))?;
        let task = match self.query.task_id() {
            Some(id) => {
                let r = store.get(id).map_err(|e| map_error(e, ReadStage::Task))?;
                Some(HistoricalTask {
                    id: r.task.id().clone(),
                    agent_id: r.agent.id().clone(),
                    agent_name: r.agent.name().to_owned(),
                    state: r.task.state(),
                    revision: r.task.revision(),
                    run_id: r.run.id().clone(),
                    run_state: r.run.state(),
                    action_id: r.action.id().clone(),
                    action_state: r.action.state(),
                })
            }
            None => None,
        };
        let raw = store
            .events_after(self.query.cursor(), self.query.limit() + 1)
            .map_err(|e| map_error(e, ReadStage::Events))?;
        if raw.len() > self.query.limit() + 1 {
            return Err(HistoryError::InvalidPage);
        }
        let mut previous = self.query.cursor();
        for e in &raw {
            if e.id <= previous || e.id > i64::MAX as u64 {
                return Err(HistoryError::InvalidPage);
            }
            previous = e.id;
        }
        let more = raw.len() > self.query.limit();
        let events: Vec<_> = raw
            .into_iter()
            .take(self.query.limit())
            .map(|e| HistoricalEvent {
                id: e.id,
                task_id: e.task_id,
                subject: e.subject,
                revision: e.transition.revision,
                from: e.transition.from,
                to: e.transition.to,
            })
            .collect();
        let next_cursor = if more {
            events.last().map(|e| e.id)
        } else {
            None
        };
        Ok(HistoricalPage {
            version: HISTORY_VIEW_VERSION,
            source: HistoricalSource::StandaloneSnapshot,
            loaded_at: local_load_time(),
            task,
            events,
            cursor: self.query.cursor(),
            next_cursor,
        })
    }
}

/// A single in-flight blocking read is reserved before the GUI spawns it.
/// A ticket carries only the explicitly supplied immutable read query.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryTicket {
    generation: u64,
    query: HistoryQuery,
}

impl HistoryTicket {
    pub fn query(&self) -> &HistoryQuery {
        &self.query
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HistoryLoadState {
    Unconfigured,
    Idle,
    Loading,
    Ready(Box<HistoricalPage>),
    Failed(HistoryError),
}

/// Separate from the synthetic client state. The GUI owns exactly one worker
/// for the issued ticket and must report its completion (including failure).
/// Switching to another UI source does not cancel a blocking OS read or permit
/// a second worker. This state never implicitly loads a file or demo data.
pub struct HistorySession {
    query: Option<HistoryQuery>,
    generation: u64,
    state: HistoryLoadState,
}

impl HistorySession {
    pub fn new(query: Option<HistoryQuery>) -> Self {
        let state = if query.is_some() {
            HistoryLoadState::Idle
        } else {
            HistoryLoadState::Unconfigured
        };
        Self {
            query,
            generation: 0,
            state,
        }
    }

    pub fn state(&self) -> &HistoryLoadState {
        &self.state
    }

    pub fn query(&self) -> Option<&HistoryQuery> {
        self.query.as_ref()
    }

    pub fn begin_refresh(&mut self) -> Option<HistoryTicket> {
        self.begin(self.query.clone()?)
    }

    pub fn begin_next(&mut self) -> Option<HistoryTicket> {
        let HistoryLoadState::Ready(page) = &self.state else {
            return None;
        };
        let query = self.query.as_ref()?.at_cursor(page.next_cursor?).ok()?;
        self.begin(query)
    }

    /// Recover from a missing selected task or a later event cursor without
    /// opening a different source. Retain the explicitly authorized path.
    pub fn begin_reset(&mut self) -> Option<HistoryTicket> {
        let current = self.query.as_ref()?;
        let query = HistoryQuery::new(current.path.clone(), None, 0, current.limit).ok()?;
        self.begin(query)
    }

    pub fn begin_task(&mut self, task: TaskId) -> Option<HistoryTicket> {
        let query = self.query.as_ref()?.with_task(task);
        self.begin(query)
    }

    fn begin(&mut self, query: HistoryQuery) -> Option<HistoryTicket> {
        if matches!(self.state, HistoryLoadState::Loading) {
            return None;
        }
        let Some(generation) = self.generation.checked_add(1) else {
            self.state = HistoryLoadState::Failed(HistoryError::GenerationExhausted);
            return None;
        };
        self.generation = generation;
        self.query = Some(query.clone());
        self.state = HistoryLoadState::Loading;
        Some(HistoryTicket { generation, query })
    }

    pub fn complete(
        &mut self,
        ticket: &HistoryTicket,
        result: Result<HistoricalPage, HistoryError>,
    ) -> bool {
        if !matches!(self.state, HistoryLoadState::Loading)
            || ticket.generation != self.generation
            || self.query.as_ref() != Some(&ticket.query)
        {
            return false;
        }
        self.state = match result.and_then(|page| {
            page.validate_for(&ticket.query)?;
            Ok(page)
        }) {
            Ok(page) => HistoryLoadState::Ready(Box::new(page)),
            Err(error) => HistoryLoadState::Failed(error),
        };
        true
    }
}

impl HistoricalPage {
    fn validate_for(&self, query: &HistoryQuery) -> Result<(), HistoryError> {
        if self.version != HISTORY_VIEW_VERSION
            || self.source != HistoricalSource::StandaloneSnapshot
            || self.cursor != query.cursor()
            || self.events.len() > query.limit()
            || self.task.as_ref().map(|t| &t.id) != query.task_id()
        {
            return Err(HistoryError::InvalidPage);
        }
        let mut previous = self.cursor;
        for event in &self.events {
            if event.id <= previous || event.id > i64::MAX as u64 {
                return Err(HistoryError::InvalidPage);
            }
            previous = event.id;
        }
        if let Some(next) = self.next_cursor
            && (self.events.len() != query.limit()
                || self.events.last().map(|e| e.id) != Some(next))
        {
            return Err(HistoryError::InvalidPage);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "historical/tests.rs"]
mod tests;

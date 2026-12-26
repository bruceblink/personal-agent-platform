//! Versioned, read-only client view contract for the D2 synthetic workbench.
//! No storage, credentials, task execution, or real service connections.
use pap_domain::{AgentId, TaskId, TaskState};
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const VIEW_VERSION: u16 = 1;
pub const MAX_AGENTS: usize = 32;
pub const MAX_TASKS: usize = 64;
pub const MAX_EVENTS: usize = 128;
const MAX_TEXT_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DemoScenario {
    #[default]
    Normal,
    Empty,
    Unavailable,
}

impl DemoScenario {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Empty, Self::Unavailable];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Normal => "demo-refresh",
            Self::Empty => "demo-empty",
            Self::Unavailable => "demo-error",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "Refresh demo",
            Self::Empty => "Empty demo",
            Self::Unavailable => "Error demo",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataSource {
    SyntheticDemo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Connection {
    Disconnected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientError {
    DemoUnavailable,
    DemoWorkerFailed,
    InvalidSnapshot,
    GenerationExhausted,
}

impl ClientError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::DemoUnavailable => "Synthetic backend is unavailable.",
            Self::DemoWorkerFailed => "Synthetic refresh worker failed.",
            Self::InvalidSnapshot => "Snapshot rejected by the client contract.",
            Self::GenerationExhausted => "Refresh generation exhausted; restart the demo.",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentView {
    pub id: AgentId,
    pub name: String,
    pub role: String,
    pub availability: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskView {
    pub id: TaskId,
    pub agent_id: AgentId,
    pub title: String,
    pub summary: String,
    pub state: TaskState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventView {
    pub sequence: u64,
    pub task_id: TaskId,
    pub description: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MetricView {
    pub name: String,
    pub percent: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub version: u16,
    pub source: DataSource,
    pub connection: Connection,
    /// The fixture's declared timestamp, never a real system observation.
    pub source_updated_at: String,
    pub agents: Vec<AgentView>,
    pub tasks: Vec<TaskView>,
    pub events: Vec<EventView>,
    pub metrics: Vec<MetricView>,
}

fn valid_text(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TEXT_BYTES && !value.chars().any(char::is_control)
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), ClientError> {
        if self.version != VIEW_VERSION
            || self.agents.len() > MAX_AGENTS
            || self.tasks.len() > MAX_TASKS
            || self.events.len() > MAX_EVENTS
            || self.metrics.len() > 3
            || !valid_text(&self.source_updated_at)
        {
            return Err(ClientError::InvalidSnapshot);
        }
        let mut agents = BTreeSet::new();
        for agent in &self.agents {
            if !agents.insert(&agent.id)
                || !valid_text(&agent.name)
                || !valid_text(&agent.role)
                || !valid_text(&agent.availability)
            {
                return Err(ClientError::InvalidSnapshot);
            }
        }
        let mut tasks = BTreeSet::new();
        for task in &self.tasks {
            if !tasks.insert(&task.id)
                || !agents.contains(&task.agent_id)
                || !valid_text(&task.title)
                || !valid_text(&task.summary)
            {
                return Err(ClientError::InvalidSnapshot);
            }
        }
        let mut previous = 0;
        for event in &self.events {
            if event.sequence <= previous
                || !tasks.contains(&event.task_id)
                || !valid_text(&event.description)
            {
                return Err(ClientError::InvalidSnapshot);
            }
            previous = event.sequence;
        }
        let mut metrics = BTreeSet::new();
        for metric in &self.metrics {
            if metric.percent > 100 || !valid_text(&metric.name) || !metrics.insert(&metric.name) {
                return Err(ClientError::InvalidSnapshot);
            }
        }
        Ok(())
    }

    pub fn agent(&self, id: &AgentId) -> Option<&AgentView> {
        self.agents.iter().find(|agent| &agent.id == id)
    }

    pub fn task(&self, id: &TaskId) -> Option<&TaskView> {
        self.tasks.iter().find(|task| &task.id == id)
    }

    pub fn count(&self, state: TaskState) -> usize {
        self.tasks.iter().filter(|task| task.state == state).count()
    }
}

pub const fn state_label(state: TaskState) -> &'static str {
    match state {
        TaskState::Created => "Created",
        TaskState::Admitted => "Admitted",
        TaskState::Queued => "Queued",
        TaskState::Running => "Running",
        TaskState::WaitingApproval => "Waiting approval",
        TaskState::Suspended => "Suspended",
        TaskState::Cancelling => "Cancelling",
        TaskState::Succeeded => "Succeeded",
        TaskState::Failed => "Failed",
        TaskState::Rejected => "Rejected",
        TaskState::Cancelled => "Cancelled",
        TaskState::TimedOut => "Timed out",
        TaskState::OutcomeUnknown => "Outcome unknown",
    }
}

/// A minimal synchronous read contract. The GPUI caller owns asynchronous
/// scheduling; future I/O adapters must use a bounded blocking boundary.
pub trait ClientBackend {
    fn load(&self) -> Result<Snapshot, ClientError>;
}

pub struct MockBackend {
    scenario: DemoScenario,
}

impl MockBackend {
    pub const fn new(scenario: DemoScenario) -> Self {
        Self { scenario }
    }
}

fn agent_id(id: &str) -> AgentId {
    AgentId::new(id).expect("fixed valid synthetic agent identifier")
}

fn task_id(id: &str) -> TaskId {
    TaskId::new(id).expect("fixed valid synthetic task identifier")
}

impl ClientBackend for MockBackend {
    fn load(&self) -> Result<Snapshot, ClientError> {
        if self.scenario == DemoScenario::Unavailable {
            return Err(ClientError::DemoUnavailable);
        }
        let mut snapshot = Snapshot {
            version: VIEW_VERSION,
            source: DataSource::SyntheticDemo,
            connection: Connection::Disconnected,
            source_updated_at: "2026-12-09 08:00 UTC (fixture)".into(),
            agents: Vec::new(),
            tasks: Vec::new(),
            events: Vec::new(),
            metrics: Vec::new(),
        };
        if self.scenario == DemoScenario::Normal {
            for (id, name, role, availability) in [
                ("demo-brief", "Daily Brief", "Work preparation", "Ready"),
                ("demo-assistant", "Task Assistant", "Task summary", "Ready"),
                ("demo-system", "System Observer", "System overview", "Idle"),
            ] {
                snapshot.agents.push(AgentView {
                    id: agent_id(id),
                    name: name.into(),
                    role: role.into(),
                    availability: availability.into(),
                });
            }
            for (id, agent, title, summary, state) in [
                (
                    "demo-report",
                    "demo-brief",
                    "Morning preparation report",
                    "Illustrative summary; no report was generated.",
                    TaskState::Succeeded,
                ),
                (
                    "demo-backlog",
                    "demo-assistant",
                    "Summarize the task backlog",
                    "Synthetic running state; no executor is running.",
                    TaskState::Running,
                ),
                (
                    "demo-system-overview",
                    "demo-system",
                    "Check system overview",
                    "Example queued request; no system collection scheduled.",
                    TaskState::Queued,
                ),
                (
                    "demo-priorities",
                    "demo-brief",
                    "Review today's priorities",
                    "Example queued task; no private account is connected.",
                    TaskState::Queued,
                ),
                (
                    "demo-notes",
                    "demo-assistant",
                    "Collect example notes",
                    "Illustrative completion; no files were read.",
                    TaskState::Succeeded,
                ),
            ] {
                snapshot.tasks.push(TaskView {
                    id: task_id(id),
                    agent_id: agent_id(agent),
                    title: title.into(),
                    summary: summary.into(),
                    state,
                });
            }
            for (sequence, task, description) in [
                (1, "demo-system-overview", "Example task queued"),
                (2, "demo-backlog", "Example task running"),
                (3, "demo-report", "Example task succeeded"),
            ] {
                snapshot.events.push(EventView {
                    sequence,
                    task_id: task_id(task),
                    description: description.into(),
                });
            }
            for (name, percent) in [("CPU", 24), ("Memory", 58), ("Disk", 37)] {
                snapshot.metrics.push(MetricView {
                    name: name.into(),
                    percent,
                });
            }
        }
        snapshot.validate()?;
        Ok(snapshot)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TaskFilter {
    #[default]
    All,
    State(TaskState),
}

impl TaskFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::State(TaskState::Queued),
        Self::State(TaskState::Running),
        Self::State(TaskState::Succeeded),
        Self::State(TaskState::OutcomeUnknown),
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::State(state) => state_label(state),
        }
    }

    pub fn matches(self, state: TaskState) -> bool {
        match self {
            Self::All => true,
            Self::State(expected) => expected == state,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RefreshTicket {
    generation: u64,
    scenario: DemoScenario,
}

impl RefreshTicket {
    pub const fn scenario(self) -> DemoScenario {
        self.scenario
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoadState {
    Loading(RefreshTicket),
    Ready(Box<Snapshot>),
    Failed(ClientError),
}

#[derive(Debug)]
pub struct ClientState {
    generation: u64,
    state: LoadState,
    filter: TaskFilter,
    selected_task: Option<TaskId>,
    selected_agent: Option<AgentId>,
    loaded_at: Option<u64>,
}

pub fn local_load_time() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

impl ClientState {
    pub fn new(loaded_at: Option<u64>) -> Self {
        let state = match MockBackend::new(DemoScenario::Normal).load() {
            Ok(snapshot) => LoadState::Ready(Box::new(snapshot)),
            Err(error) => LoadState::Failed(error),
        };
        let loaded_at = matches!(state, LoadState::Ready(_))
            .then_some(loaded_at)
            .flatten();
        Self {
            generation: 0,
            state,
            filter: TaskFilter::All,
            selected_task: None,
            selected_agent: None,
            loaded_at,
        }
    }

    pub fn state(&self) -> &LoadState {
        &self.state
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        match &self.state {
            LoadState::Ready(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    pub fn loaded_at(&self) -> Option<u64> {
        self.loaded_at
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A refresh invalidates the old data and selections immediately. A later
    /// ticket supersedes earlier results without an unbounded queue.
    pub fn begin_refresh(&mut self, scenario: DemoScenario) -> Option<RefreshTicket> {
        self.selected_agent = None;
        self.selected_task = None;
        self.loaded_at = None;
        self.filter = TaskFilter::All;
        let Some(generation) = self.generation.checked_add(1) else {
            self.state = LoadState::Failed(ClientError::GenerationExhausted);
            return None;
        };
        self.generation = generation;
        let ticket = RefreshTicket {
            generation,
            scenario,
        };
        self.state = LoadState::Loading(ticket);
        Some(ticket)
    }

    pub fn complete_refresh(
        &mut self,
        ticket: RefreshTicket,
        result: Result<Snapshot, ClientError>,
        loaded_at: Option<u64>,
    ) -> bool {
        if !matches!(&self.state, LoadState::Loading(expected) if *expected == ticket) {
            return false;
        }
        self.state = match result.and_then(|snapshot| {
            snapshot.validate()?;
            Ok(snapshot)
        }) {
            Ok(snapshot) => {
                self.loaded_at = loaded_at;
                LoadState::Ready(Box::new(snapshot))
            }
            Err(error) => {
                self.loaded_at = None;
                LoadState::Failed(error)
            }
        };
        true
    }

    pub fn filter(&self) -> TaskFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: TaskFilter) {
        self.filter = filter;
        if self.task_detail().is_none() {
            self.selected_task = None;
        }
    }

    pub fn visible_tasks(&self) -> impl Iterator<Item = &TaskView> {
        self.snapshot()
            .into_iter()
            .flat_map(|snapshot| &snapshot.tasks)
            .filter(|task| self.filter.matches(task.state))
    }

    pub fn select_task(&mut self, id: &TaskId) -> bool {
        if self.visible_tasks().any(|task| &task.id == id) {
            self.selected_task = Some(id.clone());
            true
        } else {
            false
        }
    }

    pub fn task_detail(&self) -> Option<&TaskView> {
        let id = self.selected_task.as_ref()?;
        self.visible_tasks().find(|task| &task.id == id)
    }

    pub fn select_agent(&mut self, id: &AgentId) -> bool {
        if self
            .snapshot()
            .and_then(|snapshot| snapshot.agent(id))
            .is_some()
        {
            self.selected_agent = Some(id.clone());
            true
        } else {
            false
        }
    }

    pub fn agent_detail(&self) -> Option<&AgentView> {
        self.snapshot()?.agent(self.selected_agent.as_ref()?)
    }
}

#[cfg(test)]
#[path = "client/tests.rs"]
mod tests;

//! Presentation-only fixtures for the D1 workbench.
//! No filesystem, network, credential or task execution access.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Page {
    #[default]
    Overview,
    Agents,
    Tasks,
    System,
    Events,
    Settings,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Agents,
        Self::Tasks,
        Self::System,
        Self::Events,
        Self::Settings,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Agents => "agents",
            Self::Tasks => "tasks",
            Self::System => "system",
            Self::Events => "events",
            Self::Settings => "settings",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Agents => "Agents",
            Self::Tasks => "Tasks",
            Self::System => "System",
            Self::Events => "Events",
            Self::Settings => "Settings",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Overview => "A local preview of your personal agent workspace.",
            Self::Agents => "Example agent identities and their displayed availability.",
            Self::Tasks => "Example tasks and lifecycle states.",
            Self::System => "Illustrative resource values, not measurements of this device.",
            Self::Events => "Illustrative history, not a persistent audit log.",
            Self::Settings => "Connection and capability availability in the preview.",
        }
    }
}

pub const DATA_SOURCE: &str = "SYNTHETIC DEMO";
pub const CONNECTION: &str = "Manager not connected";
pub const REAL_OPERATIONS: &str = "Real operations unavailable";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AgentExample {
    pub name: &'static str,
    pub role: &'static str,
    pub status: &'static str,
}

pub const AGENTS: [AgentExample; 3] = [
    AgentExample {
        name: "Daily Brief",
        role: "Work preparation",
        status: "Ready",
    },
    AgentExample {
        name: "Task Assistant",
        role: "Task summary",
        status: "Ready",
    },
    AgentExample {
        name: "System Observer",
        role: "System overview",
        status: "Idle",
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExampleState {
    Queued,
    Running,
    Succeeded,
}

impl ExampleState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Running => "Running",
            Self::Succeeded => "Succeeded",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskExample {
    pub title: &'static str,
    pub agent: &'static str,
    pub state: ExampleState,
}

pub const TASKS: [TaskExample; 5] = [
    TaskExample {
        title: "Morning preparation report",
        agent: "Daily Brief",
        state: ExampleState::Succeeded,
    },
    TaskExample {
        title: "Summarize the task backlog",
        agent: "Task Assistant",
        state: ExampleState::Running,
    },
    TaskExample {
        title: "Check system overview",
        agent: "System Observer",
        state: ExampleState::Queued,
    },
    TaskExample {
        title: "Review today's priorities",
        agent: "Daily Brief",
        state: ExampleState::Queued,
    },
    TaskExample {
        title: "Collect example notes",
        agent: "Task Assistant",
        state: ExampleState::Succeeded,
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MetricExample {
    pub name: &'static str,
    pub percent: u8,
}

pub const METRICS: [MetricExample; 3] = [
    MetricExample {
        name: "CPU",
        percent: 24,
    },
    MetricExample {
        name: "Memory",
        percent: 58,
    },
    MetricExample {
        name: "Disk",
        percent: 37,
    },
];

pub const EVENTS: [(&str, &str); 3] = [
    ("001", "Example task queued"),
    ("002", "Example task running"),
    ("003", "Example task succeeded"),
];

pub fn task_count(state: ExampleState) -> usize {
    TASKS.iter().filter(|task| task.state == state).count()
}

#[derive(Debug, Default)]
pub struct Workbench {
    page: Page,
}

impl Workbench {
    pub fn page(&self) -> Page {
        self.page
    }

    pub fn navigate(&mut self, page: Page) {
        self.page = page;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn navigation_has_unique_keys_and_round_trips() {
        let mut workbench = Workbench::default();
        assert_eq!(workbench.page(), Page::Overview);
        let mut keys = HashSet::new();
        for page in Page::ALL {
            assert!(keys.insert(page.key()));
            workbench.navigate(page);
            assert_eq!(workbench.page(), page);
            assert!(!page.description().is_empty());
        }
    }

    #[test]
    fn task_counts_are_derived_from_the_fixture() {
        assert_eq!(task_count(ExampleState::Queued), 2);
        assert_eq!(task_count(ExampleState::Running), 1);
        assert_eq!(task_count(ExampleState::Succeeded), 2);
        assert!(
            TASKS
                .iter()
                .all(|task| AGENTS.iter().any(|agent| agent.name == task.agent))
        );
    }

    #[test]
    fn synthetic_resources_are_bounded() {
        assert!(METRICS.iter().all(|metric| metric.percent <= 100));
        assert_eq!(DATA_SOURCE, "SYNTHETIC DEMO");
        assert_eq!(CONNECTION, "Manager not connected");
        assert_eq!(REAL_OPERATIONS, "Real operations unavailable");
    }
}

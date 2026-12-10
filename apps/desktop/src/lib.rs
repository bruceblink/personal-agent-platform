//! Read-only workbench: separate synthetic and historical data sources.
pub mod client;
pub mod historical;
pub mod launch;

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
            Self::Tasks => "Filter example tasks and inspect lifecycle details.",
            Self::System => "Illustrative resource values, not measurements of this device.",
            Self::Events => "Illustrative history, not a persistent audit log.",
            Self::Settings => "Connection and capability availability in the preview.",
        }
    }
}

pub const DATA_SOURCE: &str = "SYNTHETIC DEMO";
pub const CONNECTION: &str = "Manager not connected";
pub const REAL_OPERATIONS: &str = "Real operations unavailable";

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
    use super::{client::*, *};
    use pap_domain::TaskState;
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
        let data = MockBackend::new(DemoScenario::Normal).load().unwrap();
        assert_eq!(data.count(TaskState::Queued), 2);
        assert_eq!(data.count(TaskState::Running), 1);
        assert_eq!(data.count(TaskState::Succeeded), 2);
        assert!(
            data.tasks
                .iter()
                .all(|task| data.agent(&task.agent_id).is_some())
        );
    }

    #[test]
    fn synthetic_resources_are_bounded() {
        let data = MockBackend::new(DemoScenario::Normal).load().unwrap();
        assert!(data.metrics.iter().all(|metric| metric.percent <= 100));
        assert_eq!(data.source, DataSource::SyntheticDemo);
        assert_eq!(data.connection, Connection::Disconnected);
        assert_eq!(DATA_SOURCE, "SYNTHETIC DEMO");
        assert_eq!(CONNECTION, "Manager not connected");
        assert_eq!(REAL_OPERATIONS, "Real operations unavailable");
    }
}

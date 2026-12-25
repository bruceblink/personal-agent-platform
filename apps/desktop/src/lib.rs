//! Read-only workbench: separate synthetic and historical data sources.
pub mod client;
pub mod historical;
pub mod launch;

pub mod navigation;
pub use navigation::*;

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

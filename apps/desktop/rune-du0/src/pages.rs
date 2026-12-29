//! Synthetic D2 page content. All values come from the shared client snapshot.
use super::{State, selection};
use pap_domain::TaskState;
use pap_rune_du0::{client::Snapshot, navigation::Page};
use rune::{El, text};

fn label(key: impl Into<String>, value: impl Into<String>) -> El {
    text(value.into())
        .key(key.into())
        .color(rune::tok::theme(true).text)
}

fn overview(mut content: El, state: &State, snapshot: &Snapshot) -> El {
    content = content
        .child(label(
            "fixture-time",
            format!("Fixture timestamp: {}", snapshot.source_updated_at),
        ))
        .child(label(
            "local-load-time",
            format!(
                "Local load: {}",
                state.client.loaded_at().map_or_else(
                    || "unavailable".to_string(),
                    |t| format!("{t} UTC epoch seconds")
                )
            ),
        ))
        .child(label(
            "overview-counts",
            format!(
                "Agents: {} | Tasks: {} | Events: {}",
                snapshot.agents.len(),
                snapshot.tasks.len(),
                snapshot.events.len()
            ),
        ))
        .child(label(
            "overview-states",
            format!(
                "Queued: {} | Running: {} | Succeeded: {}",
                snapshot.count(TaskState::Queued),
                snapshot.count(TaskState::Running),
                snapshot.count(TaskState::Succeeded)
            ),
        ));
    let resources = if snapshot.metrics.is_empty() {
        "No example resource data.".to_owned()
    } else {
        let metrics = snapshot
            .metrics
            .iter()
            .map(|metric| format!("{} {}%", metric.name, metric.percent))
            .collect::<Vec<_>>()
            .join(" | ");
        format!("Example resources: {metrics}")
    };
    content = content.child(label("overview-resources", resources));
    if snapshot.tasks.is_empty() {
        content = content.child(label("overview-tasks-empty", "No example tasks."));
    }
    for task in &snapshot.tasks {
        let agent = snapshot
            .agent(&task.agent_id)
            .map_or("Unknown example agent", |agent| agent.name.as_str());
        content = content.child(label(
            format!("overview-task-{}", task.id),
            format!(
                "Example task: {} | {} | {}",
                task.title,
                pap_rune_du0::client::state_label(task.state),
                agent
            ),
        ));
    }
    content
}

fn system(mut content: El, snapshot: &Snapshot) -> El {
    if snapshot.metrics.is_empty() {
        content = content.child(label("metric-empty", "No example resource data."));
    }
    for metric in &snapshot.metrics {
        content = content.child(label(
            format!("metric-{}", metric.name),
            format!("{}: {}% (synthetic)", metric.name, metric.percent),
        ));
    }
    content
}

fn events(mut content: El, snapshot: &Snapshot) -> El {
    if snapshot.events.is_empty() {
        content = content.child(label("event-empty", "No example events."));
    }
    for event in &snapshot.events {
        content = content.child(label(
            format!("event-{}", event.sequence),
            format!(
                "{} | {} | {}",
                event.sequence,
                event.task_id.as_str(),
                event.description
            ),
        ));
    }
    content
}

pub(super) fn ready(content: El, state: &State, snapshot: &Snapshot, page: Page) -> El {
    match page {
        Page::Overview => overview(content, state, snapshot),
        Page::Agents => content.child(selection::agents(state, snapshot)),
        Page::Tasks => content.child(selection::tasks(state, snapshot)),
        Page::System => system(content, snapshot),
        Page::Events => events(content, snapshot),
        Page::Settings => content.child(label(
            "settings-unavailable",
            "No real connection or execution controls in DU0",
        )),
    }
}

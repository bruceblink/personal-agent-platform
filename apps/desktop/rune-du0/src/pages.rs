//! Read-only pages over the shared synthetic snapshot.
use super::{State, selection, style};
use pap_domain::TaskState;
use pap_rune_du0::{client::Snapshot, navigation::Page};
use rune::{El, Tx, col, el, row};

fn section(title: &str) -> El {
    style::label(title, style::bright(), 18.0)
}

fn load_time(seconds: u64) -> String {
    let day = seconds % 86_400;
    format!("{:02}:{:02}:{:02} UTC", day / 3600, day / 60 % 60, day % 60)
}

fn counts(snapshot: &Snapshot) -> El {
    let mut counts = row().gap(20.0).center_y().key("overview-counts");
    for (name, count, color) in [
        ("Tasks", snapshot.tasks.len(), style::bright()),
        ("Agents", snapshot.agents.len(), style::bright()),
        ("Events", snapshot.events.len(), style::bright()),
        (
            "Queued",
            snapshot.count(TaskState::Queued),
            style::state_color(TaskState::Queued),
        ),
        (
            "Running",
            snapshot.count(TaskState::Running),
            style::state_color(TaskState::Running),
        ),
        (
            "Succeeded",
            snapshot.count(TaskState::Succeeded),
            style::state_color(TaskState::Succeeded),
        ),
    ] {
        counts = counts.child(
            row()
                .gap(6.0)
                .center_y()
                .child(style::label(count.to_string(), color, 18.0))
                .child(style::label(name, style::muted(), 13.0)),
        );
    }
    counts
}

fn overview_tasks(snapshot: &Snapshot) -> El {
    let header = row()
        .w_full()
        .px(10.0)
        .gap(8.0)
        .child(
            el().grow(1.0)
                .child(style::label("Name", style::faint(), 12.0)),
        )
        .child(
            el().w(145.0)
                .child(style::label("Agent", style::faint(), 12.0)),
        )
        .child(
            el().w(100.0)
                .child(style::label("Status", style::faint(), 12.0)),
        );
    let mut list = col().w_full().gap(2.0).child(header);
    if snapshot.tasks.is_empty() {
        list = list.child(
            style::label("No example tasks.", style::muted(), 14.0).key("overview-tasks-empty"),
        );
    }
    for task in &snapshot.tasks {
        let id = task.id.clone();
        let agent = snapshot
            .agent(&task.agent_id)
            .map_or("Unknown example agent", |a| a.name.as_str());
        list = list.child(
            style::action_row(
                format!("overview-task-{}", id),
                &format!(
                    "{}, {}, {}",
                    task.title,
                    agent,
                    pap_rune_du0::client::state_label(task.state)
                ),
                false,
                move |state: &mut State, tx: &mut Tx| state.open_task(&id, tx),
            )
            .h(40.0)
            .gap(8.0)
            .child(
                el().grow(1.0)
                    .child(style::label(&task.title, style::bright(), 14.0).key("task-name")),
            )
            .child(
                el().w(145.0)
                    .child(style::label(agent, style::muted(), 13.0).key("task-agent")),
            )
            .child(
                el().w(100.0)
                    .child(style::status(task.state).key("task-status")),
            ),
        );
    }
    list
}

fn overview(mut content: El, state: &State, snapshot: &Snapshot) -> El {
    content = content
        .child(counts(snapshot))
        .child(style::divider())
        .child(section("Tasks"))
        .child(overview_tasks(snapshot))
        .child(style::divider())
        .child(section("Resources"));
    content = content.child(metrics(snapshot, "overview-resources"));
    content.child(
        col()
            .gap(4.0)
            .child(
                style::label(
                    format!(
                        "Source updated: {}",
                        snapshot
                            .source_updated_at
                            .strip_suffix(" (fixture)")
                            .unwrap_or(&snapshot.source_updated_at)
                    ),
                    style::faint(),
                    12.0,
                )
                .key("fixture-time"),
            )
            .child(
                style::label(
                    state.client.loaded_at().map_or_else(
                        || "Local load: unavailable".to_owned(),
                        |t| format!("Local load: {}", load_time(t)),
                    ),
                    style::faint(),
                    12.0,
                )
                .key("local-load-time"),
            ),
    )
}

fn metrics(snapshot: &Snapshot, key: &str) -> El {
    let mut content = row().key(key).w_full().gap(20.0);
    if snapshot.metrics.is_empty() {
        return content.child(
            style::label("No example resource data.", style::muted(), 14.0).key("metric-empty"),
        );
    }
    for metric in &snapshot.metrics {
        let track = row()
            .w_full()
            .h(4.0)
            .radius(2.0)
            .fill(style::line())
            .child(
                el().w(0.0)
                    .grow(f32::from(metric.percent))
                    .h(4.0)
                    .radius(2.0)
                    .fill(style::accent()),
            )
            .child(el().w(0.0).grow(f32::from(100 - metric.percent)).h(4.0));
        content = content.child(
            col()
                .w(0.0)
                .grow(1.0)
                .gap(8.0)
                .key(format!("metric-{}", metric.name))
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(style::label(&metric.name, style::muted(), 13.0).key("metric-name"))
                        .child(
                            style::label(format!("{}%", metric.percent), style::bright(), 14.0)
                                .key("metric-value"),
                        ),
                )
                .child(track),
        );
    }
    content
}

fn events(mut content: El, snapshot: &Snapshot) -> El {
    content = content.child(section("Synthetic event stream"));
    if snapshot.events.is_empty() {
        content = content
            .child(style::label("No example events.", style::muted(), 14.0).key("event-empty"));
    }
    for event in &snapshot.events {
        let id = event.task_id.clone();
        let title = snapshot
            .task(&id)
            .map_or("Unknown example task", |task| task.title.as_str());
        content = content.child(
            style::action_row(
                format!("event-{}", event.sequence),
                &format!(
                    "Event #{}, {}, {}",
                    event.sequence, title, event.description
                ),
                false,
                move |state: &mut State, tx: &mut Tx| state.open_task(&id, tx),
            )
            .h(44.0)
            .child(
                style::label(format!("#{}", event.sequence), style::faint(), 13.0)
                    .key("event-sequence"),
            )
            .child(el().grow(1.0).child(
                style::label(&event.description, style::bright(), 14.0).key("event-description"),
            ))
            .child(style::label(title, style::muted(), 13.0).key("event-task")),
        );
    }
    content
}

pub(super) fn ready(content: El, state: &State, snapshot: &Snapshot, page: Page) -> El {
    match page {
        Page::Overview => overview(content, state, snapshot),
        Page::Agents => content.child(selection::agents(state, snapshot)),
        Page::Tasks => content.child(selection::tasks(state, snapshot)),
        Page::System => content
            .child(section("Synthetic resources"))
            .child(style::label(
                "Illustrative values · not device measurements",
                style::muted(),
                13.0,
            ))
            .child(metrics(snapshot, "system-metrics")),
        Page::Events => events(content, snapshot),
        Page::Settings => content
            .child(section("Connection"))
            .child(style::divider())
            .child(
                style::label("Manager not connected", style::muted(), 14.0)
                    .key("settings-connection"),
            )
            .child(
                style::label(
                    "Real connection and execution controls are unavailable.",
                    style::muted(),
                    14.0,
                )
                .key("settings-unavailable"),
            ),
    }
}

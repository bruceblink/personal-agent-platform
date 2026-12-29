//! Selection and filtering use the shared client as the sole state owner.
use super::{State, style};
use pap_rune_du0::client::{Snapshot, TaskFilter};
use rune::{El, Tx, col, el, row};

fn detail_heading(name: &str) -> El {
    col()
        .gap(12.0)
        .w(250.0)
        .px(16.0)
        .py(16.0)
        .radius(8.0)
        .fill(style::sidebar())
        .border(1.0, style::line())
        .child(style::label(name, style::bright(), 17.0).key("detail-heading"))
        .child(style::divider())
}

fn detail(key: &str, value: impl Into<String>) -> El {
    style::label(value, style::muted(), 13.0).wrap().key(key)
}

pub(super) fn agents(state: &State, snapshot: &Snapshot) -> El {
    let selected = state.client.agent_detail();
    let mut list = col().grow(1.0).gap(4.0).key("directory-list");
    if snapshot.agents.is_empty() {
        list = list.child(detail("directory-empty", "No example agents."));
    }
    for agent in &snapshot.agents {
        let id = agent.id.clone();
        let active = selected.is_some_and(|current| current.id == id);
        list = list.child(
            style::action_row(
                format!("agent-{id}"),
                &format!("{}, {}, {}", agent.name, agent.role, agent.availability),
                active,
                move |state: &mut State, _: &mut Tx| {
                    state.client.select_agent(&id);
                },
            )
            .h(52.0)
            .a11y_selected(active)
            .child(
                col()
                    .grow(1.0)
                    .gap(2.0)
                    .child(style::label(&agent.name, style::bright(), 14.0).key("agent-name"))
                    .child(style::label(&agent.role, style::muted(), 12.0).key("agent-role")),
            )
            .child(
                style::label(&agent.availability, style::accent(), 12.0).key("agent-availability"),
            ),
        );
    }
    let mut details = detail_heading("Agent details")
        .key(selected.map_or_else(
            || "details-agent-none".to_owned(),
            |a| format!("details-agent-{}", a.id),
        ))
        .transition(rune::Transition::none())
        .mount_whole();
    if let Some(agent) = selected {
        details = details
            .child(detail("detail-name", &agent.name))
            .child(detail("detail-id", format!("Agent ID: {}", agent.id)))
            .child(detail("detail-role", &agent.role))
            .child(detail(
                "detail-availability",
                format!("Example availability: {}", agent.availability),
            ))
            .child(detail(
                "detail-count",
                format!(
                    "Example tasks: {}",
                    snapshot
                        .tasks
                        .iter()
                        .filter(|task| task.agent_id == agent.id)
                        .count()
                ),
            ));
    } else {
        details = details.child(detail(
            "detail-placeholder",
            "Select an example agent to inspect its details.",
        ));
    }
    row().gap(16.0).child(list).child(details)
}

fn filter_key(filter: TaskFilter) -> String {
    format!(
        "filter-{}",
        filter.label().to_ascii_lowercase().replace(' ', "-")
    )
}

fn filters(state: &State) -> El {
    let mut controls = row().key("filter-controls").gap(4.0);
    for filter in TaskFilter::ALL {
        let active = state.client.filter() == filter;
        controls = controls.child(
            style::action_row(
                filter_key(filter),
                filter.label(),
                active,
                move |state: &mut State, _: &mut Tx| state.client.set_filter(filter),
            )
            .w(match filter {
                TaskFilter::All => 42.0,
                TaskFilter::State(pap_domain::TaskState::OutcomeUnknown) => 132.0,
                _ => 88.0,
            })
            .h(30.0)
            .a11y_selected(active)
            .child(style::label(
                filter.label(),
                if active {
                    style::bright()
                } else {
                    style::muted()
                },
                12.0,
            )),
        );
    }
    controls
}

pub(super) fn tasks(state: &State, snapshot: &Snapshot) -> El {
    let selected = state.client.task_detail();
    let visible = state.client.visible_tasks().collect::<Vec<_>>();
    let mut list = col()
        .grow(1.0)
        .gap(4.0)
        .key(format!("results-{}", filter_key(state.client.filter())))
        .transition(rune::Transition::none())
        .mount_whole()
        .child(detail(
            "results-count",
            format!("{} shown / {} total", visible.len(), snapshot.tasks.len()),
        ));
    if visible.is_empty() {
        list = list.child(detail(
            "results-empty",
            "No example tasks match this filter.",
        ));
    }
    for task in visible {
        let id = task.id.clone();
        let active = selected.is_some_and(|current| current.id == id);
        list = list.child(
            style::action_row(
                format!("task-{id}"),
                &format!(
                    "{}, {}, {}",
                    task.title,
                    snapshot
                        .agent(&task.agent_id)
                        .map_or("Unknown example agent", |a| a.name.as_str()),
                    pap_rune_du0::client::state_label(task.state)
                ),
                active,
                move |state: &mut State, _: &mut Tx| {
                    state.client.select_task(&id);
                },
            )
            .h(44.0)
            .a11y_selected(active)
            .child(
                el().grow(1.0)
                    .child(style::label(&task.title, style::bright(), 14.0).key("task-name")),
            )
            .child(style::status(task.state).key("task-status")),
        );
    }
    let mut details = detail_heading("Task details")
        .key(selected.map_or_else(
            || "details-task-none".to_owned(),
            |t| format!("details-task-{}", t.id),
        ))
        .transition(rune::Transition::none())
        .mount_whole();
    if let Some(task) = selected {
        details = details
            .child(
                style::label(&task.title, style::bright(), 15.0)
                    .wrap()
                    .key("detail-name"),
            )
            .child(detail("detail-id", format!("Task ID: {}", task.id)))
            .child(detail(
                "detail-agent",
                format!("Agent ID: {}", task.agent_id),
            ))
            .child(
                style::label(
                    pap_rune_du0::client::state_label(task.state),
                    style::state_color(task.state),
                    13.0,
                )
                .key("detail-state"),
            )
            .child(detail("detail-summary", &task.summary))
            .child(detail(
                "detail-source",
                "Synthetic fixture only; no task was executed.",
            ))
            .child(style::divider())
            .child(style::label("Related events", style::bright(), 14.0).key("related-heading"));
        let mut found = false;
        for event in snapshot
            .events
            .iter()
            .filter(|event| event.task_id == task.id)
        {
            found = true;
            details = details.child(detail(
                &format!("related-event-{}", event.sequence),
                format!("#{} · {}", event.sequence, event.description),
            ));
        }
        if !found {
            details = details.child(detail("related-events-empty", "No related example events."));
        }
    } else {
        details = details.child(detail(
            "detail-placeholder",
            "Select an example task to inspect its details.",
        ));
    }
    col()
        .gap(14.0)
        .child(filters(state))
        .child(row().gap(16.0).child(list).child(details))
}

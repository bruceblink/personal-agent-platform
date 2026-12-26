//! First DU1 slice: expose D2's existing synthetic selection and filter contract.
//! The shared ClientState remains the only source of visible rows and selection.
use super::{State, theme_spec};
use pap_rune_du0::client::{Snapshot, TaskFilter, state_label};
use rune::{El, col, row, text};
use rune_components::{ButtonState, Intent};

fn selection_intent(selected: bool) -> Intent {
    if selected {
        Intent::Primary
    } else {
        Intent::Secondary
    }
}

fn filter_key(filter: TaskFilter) -> String {
    format!(
        "filter-{}",
        filter.label().to_ascii_lowercase().replace(' ', "-")
    )
}

fn detail_text(key: &str, label: impl Into<String>) -> El {
    text(label.into())
        .wrap()
        .key(key)
        .color(rune::tok::theme(true).text)
}

pub(super) fn agents(state: &State, snapshot: &Snapshot) -> El {
    let kit = rune_components::kit(theme_spec());
    let selected = state.client.agent_detail();
    let mut list = col().grow(1.0).gap(6.0).key("directory-list");
    if snapshot.agents.is_empty() {
        list = list.child(detail_text("directory-empty", "No example agents."));
    }
    for agent in &snapshot.agents {
        let id = agent.id.clone();
        let active = selected.is_some_and(|current| current.id == id);
        list = list.child(
            rune_components::button_with_intent(
                &format!("agent-{}", id.as_str()),
                &format!("{} | {} | {}", agent.name, agent.role, agent.availability),
                selection_intent(active),
                ButtonState::new(true).with_toggle(Some(active)),
                &kit,
                move |state: &mut State| {
                    state.client.select_agent(&id);
                },
            )
            .w_full(),
        );
    }
    let mut details = col()
        .w(265.0)
        .gap(8.0)
        .key(selected.map_or_else(
            || "details-agent-none".to_owned(),
            |agent| format!("details-agent-{}", agent.id),
        ))
        .transition(rune::Transition::none())
        .mount_whole()
        .child(detail_text("detail-heading", "Agent details"));
    if let Some(agent) = selected {
        details = details
            .child(detail_text("detail-name", agent.name.clone()))
            .child(detail_text("detail-id", format!("Agent ID: {}", agent.id)))
            .child(detail_text("detail-role", agent.role.clone()))
            .child(detail_text(
                "detail-availability",
                format!("Example availability: {}", agent.availability),
            ))
            .child(detail_text(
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
        details = details.child(detail_text(
            "detail-placeholder",
            "Select an example agent to inspect its details.",
        ));
    }
    row().gap(12.0).child(list).child(details)
}

pub(super) fn tasks(state: &State, snapshot: &Snapshot) -> El {
    let kit = rune_components::kit(theme_spec());
    let selected = state.client.task_detail();
    let mut filters = row().key("filter-controls").gap(6.0);
    for filter in TaskFilter::ALL {
        let active = state.client.filter() == filter;
        filters = filters.child(rune_components::button_with_intent(
            &filter_key(filter),
            filter.label(),
            selection_intent(active),
            ButtonState::new(true).with_toggle(Some(active)),
            &kit,
            move |state: &mut State| state.client.set_filter(filter),
        ));
    }
    // Replace the entire list on filter changes. Removed rows cannot linger as
    // inert animation ghosts or retain an obsolete selection in the tree.
    let visible = state.client.visible_tasks().collect::<Vec<_>>();
    let mut list = col()
        .grow(1.0)
        .gap(6.0)
        .key(format!("results-{}", filter_key(state.client.filter())))
        .transition(rune::Transition::none())
        .mount_whole()
        .child(detail_text(
            "results-count",
            format!("{} shown / {} total", visible.len(), snapshot.tasks.len()),
        ));
    if visible.is_empty() {
        list = list.child(detail_text(
            "results-empty",
            "No example tasks match this filter.",
        ));
    }
    for task in visible {
        let id = task.id.clone();
        let active = selected.is_some_and(|current| current.id == id);
        list = list.child(
            rune_components::button_with_intent(
                &format!("task-{}", id.as_str()),
                &format!("{} | {}", task.title, state_label(task.state)),
                selection_intent(active),
                ButtonState::new(true).with_toggle(Some(active)),
                &kit,
                move |state: &mut State| {
                    state.client.select_task(&id);
                },
            )
            .w_full(),
        );
    }
    let mut details = col()
        .w(265.0)
        .gap(8.0)
        .key(selected.map_or_else(
            || "details-task-none".to_owned(),
            |task| format!("details-task-{}", task.id),
        ))
        .transition(rune::Transition::none())
        .mount_whole()
        .child(detail_text("detail-heading", "Task details"));
    if let Some(task) = selected {
        details = details
            .child(detail_text("detail-name", task.title.clone()))
            .child(detail_text("detail-id", format!("Task ID: {}", task.id)))
            .child(detail_text(
                "detail-agent",
                format!("Agent ID: {}", task.agent_id),
            ))
            .child(detail_text("detail-state", state_label(task.state)))
            .child(detail_text("detail-summary", task.summary.clone()))
            .child(detail_text(
                "detail-source",
                "Synthetic fixture only; no task was executed.",
            ));
    } else {
        details = details.child(detail_text(
            "detail-placeholder",
            "Select an example task to inspect its details.",
        ));
    }
    col()
        .gap(12.0)
        .child(filters)
        .child(row().gap(12.0).child(list).child(details))
}

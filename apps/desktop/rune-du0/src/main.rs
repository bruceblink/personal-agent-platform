#![forbid(unsafe_code)]
//! DU0 synthetic-only native workbench. No real account, database, network or Manager.
use pap_domain::TaskState;
use pap_rune_du0::{
    client::{ClientState, LoadState, local_load_time, state_label},
    navigation::{CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench},
};
use rune::{App, AppSpec, Cx, El, col, row, text};
use rune_components::{
    ButtonState, Intent, NoticeAnnouncement, NoticeState, NoticeTone, ThemeSpec,
};

struct State {
    workbench: Workbench,
    client: ClientState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            workbench: Workbench::default(),
            client: ClientState::new(local_load_time()),
        }
    }
}

fn page_key(page: Page) -> String {
    format!("page-{}", page.key())
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    let theme = rune::tok::theme(true);
    // Product-owned canvas and accent from the existing GPUI desktop; this is
    // a contract probe, not a new approved visual baseline.
    let kit = rune_components::kit(ThemeSpec {
        dark: true,
        canvas: [16, 20, 29],
        accent: [145, 181, 255],
        button_height: 44.0,
        control_radius: 8.0,
    });
    let page = state.workbench.page();
    let mut nav = col().key("navigation").w(190.0).gap(8.0).padding(12.0);
    for candidate in Page::ALL {
        let intent = if candidate == page {
            Intent::Primary
        } else {
            Intent::Secondary
        };
        nav = nav.child(
            rune_components::button_with_intent(
                &format!("nav-{}", candidate.key()),
                candidate.title(),
                intent,
                ButtonState::new(true),
                &kit,
                move |state: &mut State| state.workbench.navigate(candidate),
            )
            .w_full(),
        );
    }

    let mut content = col()
        .key(page_key(page))
        // A route is a single live page, not an animated stack of stale data.
        // Keep normal in-page and navigation-button motion; switch only the page root whole.
        .transition(rune::Transition::none())
        .mount_whole()
        .grow(1.0)
        .gap(12.0)
        .padding(18.0)
        .child(
            text(page.title())
                .font(rune::tok::type_::TITLE)
                .color(theme.text),
        )
        .child(text(page.description()).color(theme.text))
        .child(
            rune_components::notice(
                "source-notice",
                DATA_SOURCE,
                NoticeState::new(NoticeTone::Info, NoticeAnnouncement::Polite),
                &kit,
            )
            .expect("fixed nonblank notice"),
        )
        .child(
            text(CONNECTION)
                .key("connection-disconnected")
                .color(theme.text),
        )
        .child(
            text(REAL_OPERATIONS)
                .key("real-operations-disabled")
                .color(theme.text),
        );

    match state.client.state() {
        LoadState::Loading(_) => content = content.child(text("Loading synthetic data")),
        LoadState::Failed(error) => content = content.child(text(error.label())),
        LoadState::Ready(snapshot) => match page {
            Page::Overview => {
                content = content
                    .child(
                        text(format!("Fixture timestamp: {}", snapshot.source_updated_at))
                            .key("fixture-time")
                            .color(theme.text),
                    )
                    .child(
                        text(format!(
                            "Local load: {}",
                            state.client.loaded_at().map_or_else(
                                || "unavailable".to_string(),
                                |t| format!("{t} UTC epoch seconds")
                            )
                        ))
                        .key("local-load-time")
                        .color(theme.text),
                    )
                    .child(
                        text(format!(
                            "Agents: {} | Tasks: {} | Events: {}",
                            snapshot.agents.len(),
                            snapshot.tasks.len(),
                            snapshot.events.len(),
                        ))
                        .key("overview-counts")
                        .color(theme.text),
                    )
                    .child(
                        text(format!(
                            "Queued: {} | Running: {} | Succeeded: {}",
                            snapshot.count(TaskState::Queued),
                            snapshot.count(TaskState::Running),
                            snapshot.count(TaskState::Succeeded),
                        ))
                        .key("overview-states")
                        .color(theme.text),
                    );
            }
            Page::Agents => {
                for agent in &snapshot.agents {
                    content = content.child(
                        text(format!(
                            "{} | {} | {}",
                            agent.name, agent.role, agent.availability,
                        ))
                        .key(format!("agent-{}", agent.id.as_str()))
                        .color(theme.text),
                    );
                }
            }
            Page::Tasks => {
                for task in state.client.visible_tasks() {
                    content = content.child(
                        text(format!("{} | {}", task.title, state_label(task.state),))
                            .key(format!("task-{}", task.id.as_str()))
                            .color(theme.text),
                    );
                }
            }
            Page::System => {
                for metric in &snapshot.metrics {
                    content = content.child(
                        text(format!("{}: {}% (synthetic)", metric.name, metric.percent,))
                            .key(format!("metric-{}", metric.name))
                            .color(theme.text),
                    );
                }
            }
            Page::Events => {
                for event in &snapshot.events {
                    content = content.child(
                        text(format!(
                            "{} | {} | {}",
                            event.sequence,
                            event.task_id.as_str(),
                            event.description,
                        ))
                        .key(format!("event-{}", event.sequence))
                        .color(theme.text),
                    );
                }
            }
            Page::Settings => {
                content = content.child(
                    text("No real connection or execution controls in DU0")
                        .key("settings-unavailable")
                        .color(theme.text),
                );
            }
        },
    }
    row()
        .w_full()
        .h_full()
        .fill(theme.bg)
        .child(nav)
        .child(content)
}

fn main() {
    rune::orderly_exit();
    if let Err(error) = App::new(AppSpec::new(
        "PAP Rune DU0 — SYNTHETIC DEMO",
        (1000.0, 720.0),
        State::default,
        view,
    ))
    .try_run()
    {
        eprintln!("DU0 host failed: {error}");
        std::process::exit(1);
    }
}

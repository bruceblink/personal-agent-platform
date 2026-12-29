#![forbid(unsafe_code)]
//! DU0 synthetic-only native workbench. No real account, database, network or Manager.
#[cfg(test)]
mod host_tests;
mod selection;

use std::time::Duration;

use pap_domain::TaskState;
use pap_rune_du0::{
    client::{ClientState, DemoScenario, LoadState, local_load_time},
    navigation::{CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench},
    refresh::RefreshOwner,
};
use rune::{App, AppSpec, CloseResponse, Cx, El, QuitResponse, Tx, col, row, text};
use rune_components::{
    ButtonState, Intent, NoticeAnnouncement, NoticeState, NoticeTone, ThemeSpec,
};

#[derive(Clone, Copy)]
enum Closing {
    Window,
    App,
}

struct State {
    workbench: Workbench,
    client: ClientState,
    refresh: RefreshOwner,
    closing: Option<Closing>,
    loading_visible_after: Option<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            workbench: Workbench::default(),
            client: ClientState::new(local_load_time()),
            refresh: RefreshOwner::default(),
            closing: None,
            loading_visible_after: None,
        }
    }
}

impl State {
    fn request_refresh(&mut self, scenario: DemoScenario) -> bool {
        self.loading_visible_after = None;
        self.refresh.request(&mut self.client, scenario)
    }
}

// Poll only while an owned synthetic worker is outstanding. Rune schedules the
// next UI-thread poll; no worker mutates view state or joins an unfinished thread.
const REFRESH_POLL: Duration = Duration::from_millis(16);

fn poll(state: &mut State, now: f64, tx: &mut Tx) -> bool {
    // Rune may poll again in the same input turn before committing the view.
    // Let each synthetic refresh commit Loading on its own turn before publishing
    // an already-finished result. Close bypasses this presentation-only deadline.
    if state.closing.is_none()
        && matches!(state.client.state(), LoadState::Loading(_))
        && !state.refresh.is_idle()
    {
        let deadline = *state
            .loading_visible_after
            .get_or_insert(now + REFRESH_POLL.as_secs_f64());
        if now < deadline {
            tx.wake_at(deadline);
            return false;
        }
    }
    let published = state.refresh.poll(&mut state.client);
    if !state.refresh.is_idle() {
        tx.wake_after(REFRESH_POLL);
    } else {
        state.loading_visible_after = None;
        if state.refresh.is_closed() {
            match state.closing.take() {
                Some(Closing::Window) => tx.close_window(),
                Some(Closing::App) => tx.quit(),
                None => {}
            }
        }
    }
    published
}

fn close_request(state: &mut State, tx: &mut Tx) -> CloseResponse {
    state.refresh.begin_close();
    if state.refresh.is_closed() {
        return CloseResponse::Close;
    }
    if state.closing.is_none() {
        state.closing = Some(Closing::Window);
    }
    tx.wake_after(REFRESH_POLL);
    CloseResponse::Defer
}

fn quit_request(state: &mut State, tx: &mut Tx) -> QuitResponse {
    state.refresh.begin_close();
    if state.refresh.is_closed() {
        return QuitResponse::Quit;
    }
    state.closing = Some(Closing::App);
    tx.wake_after(REFRESH_POLL);
    QuitResponse::Defer
}

fn page_key(page: Page) -> String {
    format!("page-{}", page.key())
}

// Product-owned canvas and accent from the existing GPUI desktop; this is
// a contract probe, not a new approved visual baseline.
fn theme_spec() -> ThemeSpec {
    ThemeSpec {
        dark: true,
        canvas: [16, 20, 29],
        accent: [145, 181, 255],
        button_height: 44.0,
        control_radius: 8.0,
    }
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    let theme = rune::tok::theme(true);
    let kit = rune_components::kit(theme_spec());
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

    let mut refresh_actions = row().key("refresh-actions").gap(8.0);
    for scenario in DemoScenario::ALL {
        refresh_actions = refresh_actions.child(rune_components::button_with_intent(
            scenario.key(),
            scenario.label(),
            Intent::Secondary,
            ButtonState::new(state.closing.is_none() && !state.refresh.is_closed()),
            &kit,
            move |state: &mut State| {
                state.request_refresh(scenario);
            },
        ));
    }
    content = content.child(refresh_actions);
    if state.closing.is_some() {
        content =
            content.child(text("Finishing synthetic refresh before close").key("refresh-closing"));
    }

    match state.client.state() {
        LoadState::Loading(_) => {
            content = content.child(
                rune_components::notice(
                    "refresh-status",
                    "Loading synthetic data",
                    NoticeState::new(NoticeTone::Info, NoticeAnnouncement::Polite),
                    &kit,
                )
                .expect("fixed nonblank refresh status"),
            )
        }
        LoadState::Failed(error) => {
            content = content.child(
                rune_components::notice(
                    "refresh-status",
                    error.label(),
                    NoticeState::new(NoticeTone::Error, NoticeAnnouncement::Polite),
                    &kit,
                )
                .expect("fixed nonblank client error label"),
            )
        }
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
            Page::Agents => content = content.child(selection::agents(state, snapshot)),
            Page::Tasks => content = content.child(selection::tasks(state, snapshot)),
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

fn app() -> App<State> {
    App::new(AppSpec {
        poll: Some(poll),
        ..AppSpec::new(
            "PAP Rune DU0 — SYNTHETIC DEMO",
            (1000.0, 720.0),
            State::default,
            view,
        )
    })
    .on_close_request(close_request)
    .on_quit_request(quit_request)
}

fn main() {
    rune::orderly_exit();
    if let Err(error) = app().try_run() {
        eprintln!("DU0 host failed: {error}");
        std::process::exit(1);
    }
}

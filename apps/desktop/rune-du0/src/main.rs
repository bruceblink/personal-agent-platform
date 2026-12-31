#![forbid(unsafe_code)]
//! Synthetic workbench with opt-in standalone snapshot inspection.
#[cfg(feature = "history")]
mod history_host;
#[cfg(test)]
mod host_tests;
mod pages;
mod selection;
mod style;

use std::time::Duration;

use pap_rune_du0::{
    client::{ClientState, DemoScenario, LoadState, TaskFilter, local_load_time},
    navigation::{CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench},
    refresh::RefreshOwner,
};
use rune::{App, AppSpec, CloseResponse, Cx, El, QuitResponse, Tx, col, el, icon, row, text};
use rune_components::{NoticeAnnouncement, NoticeState, NoticeTone};
use rune_theme_opencode::icons as ic;

#[derive(Clone, Copy)]
enum Closing {
    Window,
    App,
}

struct State {
    #[cfg(feature = "history")]
    history: Option<history_host::History>,
    workbench: Workbench,
    client: ClientState,
    refresh: RefreshOwner,
    closing: Option<Closing>,
    loading_visible_after: Option<f64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            #[cfg(feature = "history")]
            history: None,
            workbench: Workbench::default(),
            client: ClientState::new(local_load_time()),
            refresh: RefreshOwner::default(),
            closing: None,
            loading_visible_after: None,
        }
    }
}

impl State {
    fn closed(&self) -> bool {
        #[cfg(feature = "history")]
        if self
            .history
            .as_ref()
            .is_some_and(|history| !history.closed())
        {
            return false;
        }
        self.refresh.is_closed()
    }

    fn begin_close(&mut self) {
        self.refresh.begin_close();
        #[cfg(feature = "history")]
        if let Some(history) = &mut self.history {
            history.close();
        }
    }

    fn request_refresh(&mut self, scenario: DemoScenario) -> bool {
        self.loading_visible_after = None;
        self.refresh.request(&mut self.client, scenario)
    }

    // Route only to a task present in the current snapshot. Reset a filter
    // that would hide it before selecting through the shared client.
    fn open_task(&mut self, id: &pap_domain::TaskId, tx: &mut Tx) {
        let Some(task) = self.client.snapshot().and_then(|s| s.task(id)) else {
            return;
        };
        if !self.client.filter().matches(task.state) {
            self.client.set_filter(TaskFilter::All);
        }
        if self.client.select_task(id) {
            self.workbench.navigate(Page::Tasks);
            tx.focus_when_shown(format!("task-{}", id.as_str()), true);
        }
    }
}

// Poll only while a worker or shutdown is outstanding. Rune schedules the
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
    #[cfg(feature = "history")]
    let published = state
        .history
        .as_mut()
        .is_some_and(|history| history.poll(now, tx))
        || published;
    if !state.refresh.is_idle() {
        tx.wake_after(REFRESH_POLL);
    } else {
        state.loading_visible_after = None;
        if state.closed() {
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
    state.begin_close();
    if state.closed() {
        return CloseResponse::Close;
    }
    if state.closing.is_none() {
        state.closing = Some(Closing::Window);
    }
    tx.wake_after(REFRESH_POLL);
    CloseResponse::Defer
}

fn quit_request(state: &mut State, tx: &mut Tx) -> QuitResponse {
    state.begin_close();
    if state.closed() {
        return QuitResponse::Quit;
    }
    state.closing = Some(Closing::App);
    tx.wake_after(REFRESH_POLL);
    QuitResponse::Defer
}

fn page_key(page: Page) -> String {
    format!("page-{}", page.key())
}

fn sidebar(state: &State) -> El {
    let page = state.workbench.page();
    let mut nav = col().key("navigation").w_full().gap(3.0);
    for candidate in Page::ALL {
        let glyph = match candidate {
            Page::Overview => &ic::WINDOW_ANALYTICS,
            Page::Agents => &ic::BRAIN,
            Page::Tasks => &ic::CHECKLIST,
            Page::System => &ic::SERVER,
            Page::Events => &ic::OUTLINE_LIST_CHANGELOG,
            Page::Settings => &ic::SETTINGS_GEAR,
        };
        let active = candidate == page;
        nav = nav.child(
            style::action_row(
                format!("nav-{}", candidate.key()),
                candidate.title(),
                active,
                move |state: &mut State, _: &mut Tx| state.workbench.navigate(candidate),
            )
            .a11y_selected(active)
            .child(icon(glyph, 17.0).color(if active {
                style::accent()
            } else {
                style::muted()
            }))
            .child(style::label(
                candidate.title(),
                if active {
                    style::bright()
                } else {
                    style::muted()
                },
                14.0,
            )),
        );
    }
    let mut actions = col().key("refresh-actions").gap(3.0);
    #[cfg(feature = "history")]
    if state.history.is_some() {
        actions = actions.child(
            history_host::switch(false)
                .disabled(!state.refresh.is_idle() || state.closing.is_some()),
        );
    }
    for scenario in DemoScenario::ALL {
        let glyph = match scenario {
            DemoScenario::Normal => &ic::REFRESH,
            DemoScenario::Empty => &ic::ARCHIVE,
            DemoScenario::Unavailable => &ic::WARNING,
        };
        actions = actions.child(
            style::action_row(
                scenario.key().to_owned(),
                scenario.label(),
                false,
                move |state: &mut State, _: &mut Tx| {
                    state.request_refresh(scenario);
                },
            )
            .h(28.0)
            .disabled(state.closing.is_some() || state.refresh.is_closed())
            .child(icon(glyph, 14.0).color(style::muted()))
            .child(style::label(scenario.label(), style::muted(), 12.0)),
        );
    }
    col()
        .key("sidebar")
        .w(190.0)
        .h_full()
        .fill(style::sidebar())
        .px(12.0)
        .pt(24.0)
        .pb(16.0)
        .gap(16.0)
        .child(
            row()
                .gap(10.0)
                .center_y()
                .px(4.0)
                .child(
                    el().size(32.0, 32.0)
                        .radius(8.0)
                        .fill(style::accent())
                        .center()
                        .child(
                            text("P")
                                .font(rune::TextStyle::new(19.0, 700.0))
                                .color(style::sidebar()),
                        ),
                )
                .child(
                    col()
                        .gap(1.0)
                        .child(style::label("PAP", style::bright(), 19.0))
                        .child(style::label("Workspace", style::muted(), 12.0)),
                ),
        )
        .child(style::divider())
        .child(nav)
        .child(col().grow(1.0))
        .child(style::divider())
        .child(
            col()
                .gap(5.0)
                .child(
                    style::label(DATA_SOURCE, style::accent(), 11.0)
                        .key("source-notice")
                        .role("status"),
                )
                .child(
                    style::label(CONNECTION, style::muted(), 12.0).key("connection-disconnected"),
                )
                .child(
                    style::label(REAL_OPERATIONS, style::muted(), 12.0)
                        .key("real-operations-disabled"),
                ),
        )
        .child(
            col()
                .gap(5.0)
                .child(style::label("Demo controls", style::muted(), 11.0).key("demo-controls"))
                .child(actions),
        )
}

fn view(state: &State, _: &mut Cx<State>) -> El {
    #[cfg(feature = "history")]
    if let Some(history) = &state.history
        && history.visible
    {
        return history_host::view(history);
    }
    let kit = rune_components::kit(rune_components::ThemeSpec {
        dark: true,
        canvas: [27, 29, 31],
        accent: [130, 211, 183],
        button_height: 34.0,
        control_radius: 6.0,
    });
    let page = state.workbench.page();
    let mut content = col()
        .key(page_key(page))
        // A route is a single live page, not an animated stack of stale data.
        // Keep normal in-page and navigation-button motion; switch only the page root whole.
        .transition(rune::Transition::none())
        .mount_whole()
        .grow(1.0)
        .gap(20.0)
        .px(32.0)
        .pt(28.0)
        .child(style::label(page.title(), style::bright(), 30.0).key("page-title"));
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
        LoadState::Ready(snapshot) => content = pages::ready(content, state, snapshot, page),
    }
    row()
        .w_full()
        .h_full()
        .fill(style::canvas())
        .child(sidebar(state))
        .child(el().w(1.0).h_full().fill(style::line()))
        .child(content)
}

fn app() -> App<State> {
    App::new(AppSpec {
        poll: Some(poll),
        ..AppSpec::new(
            if cfg!(feature = "history") {
                "PAP — Workspace"
            } else {
                "PAP — Synthetic workspace"
            },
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
    #[cfg(feature = "history")]
    let desktop = match history_host::launch(std::env::args_os().skip(1)) {
        Ok(state) => app().args([]).with_state(state),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    #[cfg(not(feature = "history"))]
    let desktop = {
        if std::env::args_os()
            .skip(1)
            .any(|arg| arg == "--snapshot" || arg == "--history")
        {
            eprintln!("This build does not support snapshots. Enable the history feature.");
            std::process::exit(2);
        }
        app()
    };
    if let Err(error) = desktop.try_run() {
        eprintln!("PAP desktop failed: {error}");
        std::process::exit(1);
    }
}

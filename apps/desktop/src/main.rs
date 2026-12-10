//! D3 workbench. Explicitly separated synthetic and historical read-only sources.
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::*;
use pap_desktop::{
    CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench,
    client::{
        AgentView, ClientBackend, ClientState, DemoScenario, LoadState, MetricView, MockBackend,
        Snapshot, TaskFilter, TaskView, VIEW_VERSION, local_load_time, state_label,
    },
    historical::{
        HistoricalBackend, HistoricalPage, HistoricalTask, HistoryError, HistoryLoadState,
        HistorySession, HistoryTicket,
    },
    launch::{Launch, parse_launch},
};
use pap_domain::{EvidenceSubject, TaskState};
use std::time::Duration;

const BACKGROUND: u32 = 0x10141d;
const SIDEBAR: u32 = 0x181e2a;
const SURFACE: u32 = 0x1c2331;
const BORDER: u32 = 0x303a4d;
const TEXT: u32 = 0xe8edf6;
const MUTED: u32 = 0x9daac0;
const ACCENT: u32 = 0x91b5ff;
const GREEN: u32 = 0x76d6b2;
const AMBER: u32 = 0xe7bd76;

const HISTORY_SOURCE: &str = "HISTORICAL SNAPSHOT";

struct Desktop {
    workbench: Workbench,
    client: ClientState,
    // At most one scheduled refresh. Replacing the task cancels the old future;
    // the ticket also rejects any late completion.
    _refresh_task: Option<Task<()>>,
    history_mode: bool,
    history: HistorySession,
    _history_task: Option<Task<()>>,
}

impl Desktop {
    fn new(launch: Launch) -> Self {
        let (history_mode, query) = match launch {
            Launch::Demo => (false, None),
            Launch::History(query) => (true, query),
        };
        Self {
            workbench: Workbench::default(),
            client: ClientState::new(local_load_time()),
            _refresh_task: None,
            history_mode,
            history: HistorySession::new(query),
            _history_task: None,
        }
    }

    fn refresh(&mut self, scenario: DemoScenario, cx: &mut Context<Self>) {
        self._refresh_task = None;
        let Some(ticket) = self.client.begin_refresh(scenario) else {
            cx.notify();
            return;
        };
        cx.notify();
        self._refresh_task = Some(cx.spawn(async move |this, cx| {
            // A bounded synthetic delay makes Loading observable without
            // sleeping on the UI thread or opening a real I/O connection.
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            let result = MockBackend::new(ticket.scenario()).load();
            let loaded_at = local_load_time();
            _ = this.update(cx, move |this, cx| {
                if this.client.complete_refresh(ticket, result, loaded_at) {
                    cx.notify();
                }
            });
        }));
    }

    fn source_label(&self) -> &'static str {
        if self.history_mode {
            HISTORY_SOURCE
        } else {
            DATA_SOURCE
        }
    }

    fn switch_source(&mut self, historical: bool, cx: &mut Context<Self>) {
        self.history_mode = historical;
        self.workbench.navigate(Page::Overview);
        // Never cancel a blocking read or release its slot on a source switch.
        // It may finish offscreen; the two view contracts are independent.
        cx.notify();
    }

    fn read_history(&mut self, ticket: Option<HistoryTicket>, cx: &mut Context<Self>) {
        let Some(ticket) = ticket else {
            cx.notify();
            return;
        };
        let query = ticket.query().clone();
        // A HistorySession reserves its slot before scheduling. Only a completed
        // read releases the slot; neither navigation nor source switch drops it.
        cx.notify();
        let worker = cx.background_spawn(async move {
            std::panic::catch_unwind(|| HistoricalBackend::new(query).load())
                .unwrap_or(Err(HistoryError::SnapshotUnavailable))
        });
        self._history_task = Some(cx.spawn(async move |this, cx| {
            let result = worker.await;
            _ = this.update(cx, move |this, cx| {
                if this.history.complete(&ticket, result) {
                    // Emit only a fixed outcome code after the session accepts
                    // the completed read; never log paths, IDs or raw SQL errors.
                    match this.history.state() {
                        HistoryLoadState::Ready(_) => eprintln!("PAP_HISTORY_READ=READY"),
                        HistoryLoadState::Failed(error) => {
                            eprintln!("PAP_HISTORY_READ=FAILED:{error:?}");
                        }
                        _ => {}
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn history_controls(&self, cx: &mut Context<Self>) -> Div {
        let busy = matches!(self.history.state(), HistoryLoadState::Loading);
        let configured = self.history.query().is_some();
        let next =
            matches!(self.history.state(), HistoryLoadState::Ready(p) if p.next_cursor.is_some());
        let row = div()
            .flex()
            .gap_2()
            .child(
                Button::new("history-refresh")
                    .label("Read / refresh")
                    .primary()
                    .disabled(!configured || busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ticket = this.history.begin_refresh();
                        this.read_history(ticket, cx);
                    })),
            )
            .child(
                Button::new("history-next")
                    .label("Next event page")
                    .disabled(!next || busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ticket = this.history.begin_next();
                        this.read_history(ticket, cx);
                    })),
            )
            .child(
                Button::new("history-reset")
                    .label("Reset query")
                    .disabled(!configured || busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ticket = this.history.begin_reset();
                        this.read_history(ticket, cx);
                    })),
            )
            .child(
                Button::new("history-demo")
                    .label("Switch to demo")
                    .on_click(cx.listener(|this, _, _, cx| this.switch_source(false, cx))),
            );
        let source = if configured {
            "Explicit local snapshot | source creation time unknown"
        } else {
            "No snapshot configured | restart with --snapshot <path>"
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(rgb(SURFACE))
            .child(row)
            .child(muted(source))
    }

    fn history_content(&self, page: Page, cx: &mut Context<Self>) -> Div {
        // These pages have no backing list/metrics API, irrespective of read state.
        match page {
            Page::Agents => return panel("Agent directory unavailable")
                .child(muted("Only the Agent identity attached to an inspected historical task is available.")),
            Page::System => return panel("System metrics unavailable")
                .child(muted("A historical database is not a device measurement or live connection.")),
            Page::Settings => return panel("Historical source").child(CONNECTION)
                .child(muted("Only an explicitly supplied stable standalone rollback-mode PAP snapshot is supported. No writes, real accounts or task execution. To change the path, restart with --snapshot.")),
            _ => {}
        }
        let data = match self.history.state() {
            HistoryLoadState::Unconfigured => return panel("No historical snapshot")
                .child(muted("Restart with --snapshot <path> [--task <id>] [--limit <1..128>]. No demo data will be substituted.")),
            HistoryLoadState::Idle => return panel("Snapshot not read")
                .child(muted("Choose Read / refresh to inspect the explicitly supplied file.")),
            HistoryLoadState::Loading => return panel("Loading historical snapshot")
                .child(muted("A single background read is in progress. No previous data is displayed.")),
            HistoryLoadState::Failed(error) => return panel("Historical read failed")
                .child(div().text_color(rgb(AMBER)).child(error.label()))
                .child(muted("No snapshot data available. Retry or reset the query. No automatic demo fallback.")),
            HistoryLoadState::Ready(data) => data,
        };
        match page {
            Page::Overview => stack()
                .child(
                    panel("Historical source summary")
                        .child(muted(
                            "Historical, not live. Snapshot creation time is unknown.",
                        ))
                        .child(muted(format!(
                            "View v{} | Local read: {}",
                            data.version,
                            data.loaded_at.map_or_else(
                                || "unavailable".into(),
                                |t| format!("{t} UTC epoch seconds")
                            )
                        )))
                        .child(muted(format!(
                            "Events in this page: {} | cursor: {}",
                            data.events.len(),
                            data.cursor
                        ))),
                )
                .child(history_task(data.task.as_ref())),
            Page::Tasks => history_task(data.task.as_ref()),
            Page::Events => self.history_events(data, cx),
            _ => unreachable!(),
        }
    }

    fn history_events(&self, data: &HistoricalPage, cx: &mut Context<Self>) -> Div {
        let mut result = panel("Historical event log").child(muted(format!(
            "{} events after cursor {} | Global log, not a task filter",
            data.events.len(),
            data.cursor
        )));
        if data.events.is_empty() {
            result = result.child(muted("No events on this page."));
        }
        for event in &data.events {
            let task = event.task_id.clone();
            let subject = match &event.subject {
                EvidenceSubject::Task(id) => format!("Task {id}"),
                EvidenceSubject::Run(id) => format!("Run {id}"),
                EvidenceSubject::Action(id) => format!("Action {id}"),
            };
            result =
                result.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pb_2()
                        .border_b_1()
                        .border_color(rgb(BORDER))
                        .child(muted(format!(
                            "#{} | {} | revision {}",
                            event.id, subject, event.revision
                        )))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "history-event-{}",
                                        event.id
                                    )))
                                    .label(format!("Task {}", event.task_id))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let ticket = this.history.begin_task(task.clone());
                                        if ticket.is_some() {
                                            this.workbench.navigate(Page::Tasks);
                                        }
                                        this.read_history(ticket, cx);
                                    })),
                                )
                                .child(muted(format!(
                                    "{} → {}",
                                    state_label(event.from),
                                    state_label(event.to)
                                ))),
                        ),
                );
        }
        result
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let current = self.workbench.page();
        let mut navigation = div().flex().flex_col().gap_2();
        for page in Page::ALL {
            let button = Button::new(page.key())
                .label(page.title())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workbench.navigate(page);
                    cx.notify();
                }));
            navigation = navigation.child(if current == page {
                button.primary()
            } else {
                button
            });
        }
        div()
            .flex()
            .flex_col()
            .w(px(212.0))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(BORDER))
            .p_4()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child("PAP"))
                    .child(muted("Personal Agent Platform")),
            )
            .child(div().text_xs().text_color(rgb(MUTED)).child("WORKSPACE"))
            .child(navigation)
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .pt_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(AMBER))
                            .child(self.source_label()),
                    )
                    .child(muted(CONNECTION)),
            )
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let mut buttons = div().flex().gap_2();
        for scenario in DemoScenario::ALL {
            let button = Button::new(scenario.key())
                .label(scenario.label())
                .on_click(cx.listener(move |this, _, _, cx| this.refresh(scenario, cx)));
            buttons = buttons.child(if scenario == DemoScenario::Normal {
                button.primary()
            } else {
                button
            });
        }
        let status = match self.client.state() {
            LoadState::Loading(_) => "Loading synthetic snapshot…".to_owned(),
            LoadState::Failed(error) => format!("Load failed: {}", error.label()),
            LoadState::Ready(snapshot) => {
                let loaded = self.client.loaded_at().map_or_else(
                    || "load time unavailable".to_owned(),
                    |seconds| {
                        format!(
                            "{:02}:{:02}:{:02} UTC (local load)",
                            seconds / 3600 % 24,
                            seconds / 60 % 60,
                            seconds % 60
                        )
                    },
                );
                format!(
                    "View v{} | Fixture: {} | {}",
                    snapshot.version, snapshot.source_updated_at, loaded
                )
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .bg(rgb(SURFACE))
            .child(buttons)
            .child(muted(status))
    }

    fn task_filters(&self, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().gap_2();
        for filter in TaskFilter::ALL {
            let button = Button::new(filter.label())
                .label(filter.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.client.set_filter(filter);
                    cx.notify();
                }));
            row = row.child(if self.client.filter() == filter {
                button.primary()
            } else {
                button
            });
        }
        row
    }

    fn tasks(&self, data: &Snapshot, cx: &mut Context<Self>) -> Div {
        let mut list = panel("Example tasks").flex_1().min_w_0();
        let detail = self.client.task_detail();
        let visible = self.client.visible_tasks().collect::<Vec<_>>();
        list = list.child(muted(format!(
            "{} shown / {} total",
            visible.len(),
            data.tasks.len()
        )));
        if visible.is_empty() {
            list = list.child(muted("No example tasks match this filter."));
        }
        for task in visible {
            let id = task.id.clone();
            let selected = detail.is_some_and(|current| current.id == id);
            let button = Button::new(SharedString::from(format!("task-{}", id.as_str())))
                .label(task.title.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.client.select_task(&id) {
                        cx.notify();
                    }
                }));
            let name = data
                .agent(&task.agent_id)
                .map_or("Unknown example agent", |a| a.name.as_str());
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .pb_2()
                    .child(if selected { button.primary() } else { button })
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap_2()
                            .child(muted(name.to_owned()))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(state_color(task.state))
                                    .child(state_label(task.state)),
                            ),
                    ),
            );
        }
        let mut detail_panel = panel("Task details").w(px(285.0)).flex_shrink_0();
        detail_panel = if let Some(task) = detail {
            detail_panel
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(task.title.clone()),
                )
                .child(muted(format!("Task ID: {}", task.id)))
                .child(muted(format!("Agent ID: {}", task.agent_id)))
                .child(
                    div()
                        .text_color(state_color(task.state))
                        .child(state_label(task.state)),
                )
                .child(muted(task.summary.clone()))
                .child(muted("Synthetic fixture only; no task was executed."))
                .child(muted(REAL_OPERATIONS))
        } else {
            detail_panel.child(muted("Select an example task to inspect its details."))
        };
        stack().child(self.task_filters(cx)).child(
            div()
                .flex()
                .gap_3()
                .items_start()
                .child(list)
                .child(detail_panel),
        )
    }

    fn agents(&self, data: &Snapshot, cx: &mut Context<Self>) -> Div {
        let mut list = panel("Example agent directory").flex_1().min_w_0();
        let detail = self.client.agent_detail();
        if data.agents.is_empty() {
            list = list.child(muted("No example agents."));
        }
        for agent in &data.agents {
            let id = agent.id.clone();
            let selected = detail.is_some_and(|current| current.id == id);
            let button = Button::new(SharedString::from(format!("agent-{}", id.as_str())))
                .label(agent.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.client.select_agent(&id) {
                        cx.notify();
                    }
                }));
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .pb_2()
                    .child(if selected { button.primary() } else { button })
                    .child(muted(agent.role.clone())),
            );
        }
        let info = match detail {
            Some(agent) => agent_detail(agent, data),
            None => panel("Agent details")
                .child(muted("Select an example agent to inspect its details.")),
        };
        div()
            .flex()
            .gap_3()
            .items_start()
            .child(list)
            .child(info.w(px(285.0)).flex_shrink_0())
    }

    fn content(&self, page: Page, cx: &mut Context<Self>) -> Div {
        if page == Page::Settings {
            return settings().child(
                Button::new("open-history")
                    .label("Switch to historical snapshot")
                    .on_click(cx.listener(|this, _, _, cx| this.switch_source(true, cx))),
            );
        }
        let Some(data) = self.client.snapshot() else {
            return match self.client.state() {
                LoadState::Loading(_) => {
                    panel("Loading").child(muted("Waiting for the local synthetic backend."))
                }
                LoadState::Failed(error) => panel("Load failed")
                    .child(div().text_color(rgb(AMBER)).child(error.label()))
                    .child(muted("No snapshot is available. Refresh demo to recover.")),
                LoadState::Ready(_) => unreachable!("ready always contains a snapshot"),
            };
        };
        match page {
            Page::Overview => overview(data),
            Page::Agents => self.agents(data, cx),
            Page::Tasks => self.tasks(data, cx),
            Page::System => system(data),
            Page::Events => events(data),
            Page::Settings => settings(),
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.workbench.page();
        let (content, controls, description, banner) = if self.history_mode {
            (
                self.history_content(page, cx),
                self.history_controls(cx),
                "Read-only historical snapshot inspection.",
                "Historical data may be stale. Manager is disconnected; real operations unavailable.",
            )
        } else {
            (
                self.content(page, cx),
                self.controls(cx),
                page.description(),
                "Preview only. Manager is disconnected; no real tasks or system metrics.",
            )
        };
        div()
            .flex()
            .size_full()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .child(self.sidebar(cx))
            .child(
                div()
                    .id("workbench-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p_6()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_2xl()
                                            .font_weight(FontWeight::BOLD)
                                            .child(page.title()),
                                    )
                                    .child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(rgb(SURFACE))
                                            .text_xs()
                                            .text_color(rgb(AMBER))
                                            .child(self.source_label()),
                                    ),
                            )
                            .child(muted(description))
                            .child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .bg(rgb(SURFACE))
                                    .child(muted(banner)),
                            ),
                    )
                    .child(controls)
                    .child(content),
            )
    }
}

fn history_task(task: Option<&HistoricalTask>) -> Div {
    let mut view = panel("Historical task detail");
    if let Some(task) = task {
        view = view
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Task ID: {}", task.id)),
            )
            .child(muted(format!(
                "Agent: {} ({})",
                task.agent_name, task.agent_id
            )))
            .child(div().text_color(state_color(task.state)).child(format!(
                "{} | revision {}",
                state_label(task.state),
                task.revision
            )))
            .child(muted(format!(
                "Run: {} | {}",
                task.run_id,
                state_label(task.run_state)
            )))
            .child(muted(format!(
                "Action: {} | {}",
                task.action_id,
                state_label(task.action_state)
            )))
            .child(muted(
                "Historical state only. No execution or cancellation is available.",
            ));
    } else {
        view = view.child(muted("Select a task from Events or supply --task <id> at launch. A full task list is unavailable."));
    }
    view
}

fn muted(text: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(rgb(MUTED)).child(text.into())
}

fn panel(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(BORDER))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
}

fn stack() -> Div {
    div().flex().flex_col().gap_4()
}

fn statistic(title: &'static str, value: usize) -> Div {
    panel(title).flex_1().min_w_0().child(
        div()
            .text_2xl()
            .font_weight(FontWeight::BOLD)
            .child(value.to_string()),
    )
}

fn overview(data: &Snapshot) -> Div {
    let mut recent = panel("Example tasks").child(muted(REAL_OPERATIONS));
    if data.tasks.is_empty() {
        recent = recent.child(muted("No example tasks."));
    }
    for task in &data.tasks {
        recent = recent.child(task_row(task, data));
    }
    stack()
        .child(
            div()
                .flex()
                .gap_3()
                .child(statistic("Example agents", data.agents.len()))
                .child(statistic("Example queued", data.count(TaskState::Queued)))
                .child(statistic("Example running", data.count(TaskState::Running))),
        )
        .child(system(data))
        .child(recent)
}

fn agent_detail(agent: &AgentView, data: &Snapshot) -> Div {
    panel("Agent details")
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(agent.name.clone()),
        )
        .child(muted(format!("Agent ID: {}", agent.id)))
        .child(muted(agent.role.clone()))
        .child(
            div()
                .text_color(rgb(ACCENT))
                .child(format!("Example availability: {}", agent.availability)),
        )
        .child(muted(format!(
            "Example tasks: {}",
            data.tasks.iter().filter(|t| t.agent_id == agent.id).count()
        )))
        .child(muted(CONNECTION))
        .child(muted(REAL_OPERATIONS))
}

fn state_color(state: TaskState) -> Rgba {
    rgb(match state {
        TaskState::Succeeded => GREEN,
        TaskState::Running => ACCENT,
        TaskState::Queued
        | TaskState::WaitingApproval
        | TaskState::Cancelling
        | TaskState::OutcomeUnknown => AMBER,
        _ => MUTED,
    })
}

fn task_row(task: &TaskView, data: &Snapshot) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(rgb(BORDER))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(task.title.clone()),
                )
                .child(muted(
                    data.agent(&task.agent_id)
                        .map_or("Unknown example agent", |a| a.name.as_str())
                        .to_owned(),
                )),
        )
        .child(
            div()
                .text_sm()
                .text_color(state_color(task.state))
                .child(state_label(task.state)),
        )
}

fn metric_row(metric: &MetricView) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_sm().child(metric.name.clone()))
                .child(muted(format!("{}%", metric.percent))),
        )
        .child(
            div()
                .h(px(6.0))
                .w_full()
                .rounded_md()
                .bg(rgb(BORDER))
                .child(
                    div()
                        .h_full()
                        .w(relative(f32::from(metric.percent) / 100.0))
                        .rounded_md()
                        .bg(rgb(ACCENT)),
                ),
        )
}

fn system(data: &Snapshot) -> Div {
    let mut view = panel("Illustrative system resources")
        .child(muted("Synthetic values, not device measurements"));
    if data.metrics.is_empty() {
        view = view.child(muted("No example resource data."));
    }
    view.children(data.metrics.iter().map(metric_row))
}

fn events(data: &Snapshot) -> Div {
    let mut view = panel("Illustrative event history");
    if data.events.is_empty() {
        view = view.child(muted("No example events."));
    }
    view.children(data.events.iter().map(|event| {
        div()
            .flex()
            .gap_3()
            .py_2()
            .child(muted(format!("{:03}", event.sequence)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(event.description.clone())
                    .child(muted(event.task_id.to_string())),
            )
    }))
}

fn settings() -> Div {
    panel("Connection & capabilities").child(CONNECTION).child(REAL_OPERATIONS)
        .child(muted(format!("Read-only client view contract v{VIEW_VERSION}")))
        .child(muted("This view uses only synthetic data. Historical snapshot inspection is separate. No live account is connected and no commands are executed."))
}

fn main() {
    let launch = match parse_launch(std::env::args_os().skip(1)) {
        Ok(launch) => launch,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            let bounds = Bounds::centered(None, size(px(1100.0), px(760.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Personal Agent Platform".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| Desktop::new(launch)))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}

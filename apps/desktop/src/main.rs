//! D2 workbench. Only a deterministic, read-only synthetic client backend.
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::*;
use pap_desktop::{
    CONNECTION, DATA_SOURCE, Page, REAL_OPERATIONS, Workbench,
    client::{
        AgentView, ClientBackend, ClientState, DemoScenario, LoadState, MetricView, MockBackend,
        Snapshot, TaskFilter, TaskView, VIEW_VERSION, local_load_time, state_label,
    },
};
use pap_domain::TaskState;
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

struct Desktop {
    workbench: Workbench,
    client: ClientState,
    // At most one scheduled refresh. Replacing the task cancels the old future;
    // the ticket also rejects any late completion.
    _refresh_task: Option<Task<()>>,
}

impl Desktop {
    fn new() -> Self {
        Self {
            workbench: Workbench::default(),
            client: ClientState::new(local_load_time()),
            _refresh_task: None,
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
                    .child(div().text_xs().text_color(rgb(AMBER)).child(DATA_SOURCE))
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
            return settings();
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
        let content = self.content(page, cx);
        div().flex().size_full().bg(rgb(BACKGROUND)).text_color(rgb(TEXT))
            .child(self.sidebar(cx))
            .child(div().id("workbench-scroll").flex().flex_col().flex_1().min_w_0().h_full()
                .overflow_y_scroll().p_6().gap_4()
                .child(div().flex().flex_col().gap_2()
                    .child(div().flex().items_center().justify_between().gap_3()
                        .child(div().text_2xl().font_weight(FontWeight::BOLD).child(page.title()))
                        .child(div().px_3().py_1().rounded_md().bg(rgb(SURFACE)).text_xs().text_color(rgb(AMBER)).child(DATA_SOURCE)))
                    .child(muted(page.description()))
                    .child(div().px_3().py_2().rounded_md().bg(rgb(SURFACE))
                        .child(muted("Preview only. Manager is disconnected; no real tasks or system metrics."))))
                .child(self.controls(cx))
                .child(content))
    }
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
        .child(muted("Only the synthetic backend is available. No database is opened, no account is connected, and no commands are executed."))
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            let bounds = Bounds::centered(None, size(px(1100.0), px(760.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Personal Agent Platform - Synthetic Demo".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| Desktop::new()))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}

//! Native D1 workbench. The only data source is the synthetic fixture.
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::*;
use pap_desktop::{
    AGENTS, AgentExample, CONNECTION, DATA_SOURCE, EVENTS, ExampleState, METRICS, MetricExample,
    Page, REAL_OPERATIONS, TASKS, TaskExample, Workbench, task_count,
};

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
}

impl Desktop {
    fn new() -> Self {
        Self {
            workbench: Workbench::default(),
        }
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
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child("Personal Agent Platform"),
                    ),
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
                    .child(div().text_sm().text_color(rgb(MUTED)).child(CONNECTION)),
            )
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.workbench.page();
        let content = match page {
            Page::Overview => overview(),
            Page::Agents => agents(),
            Page::Tasks => tasks(),
            Page::System => system(),
            Page::Events => events(),
            Page::Settings => settings(),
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
                    .gap_5()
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
                                    .child(div().text_2xl().font_weight(FontWeight::BOLD).child(page.title()))
                                    .child(
                                        div().px_3().py_1().rounded_md().bg(rgb(SURFACE))
                                            .text_xs().text_color(rgb(AMBER)).child(DATA_SOURCE)
                                    ),
                            )
                            .child(div().text_sm().text_color(rgb(MUTED)).child(page.description()))
                            .child(
                                div().px_3().py_2().rounded_md().bg(rgb(SURFACE))
                                    .text_sm().text_color(rgb(MUTED))
                                    .child("Preview only. Manager is disconnected; no real tasks or system metrics.")
                            ),
                    )
                    .child(content),
            )
    }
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

fn overview() -> Div {
    stack()
        .child(
            div()
                .flex()
                .gap_3()
                .child(statistic("Example agents", AGENTS.len()))
                .child(statistic(
                    "Example queued",
                    task_count(ExampleState::Queued),
                ))
                .child(statistic(
                    "Example running",
                    task_count(ExampleState::Running),
                )),
        )
        .child(system())
        .child(tasks())
}

fn agent_row(agent: AgentExample) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().font_weight(FontWeight::MEDIUM).child(agent.name))
                .child(div().text_sm().text_color(rgb(MUTED)).child(agent.role)),
        )
        .child(div().text_sm().text_color(rgb(ACCENT)).child(agent.status))
}

fn agents() -> Div {
    panel("Example agent directory").children(AGENTS.into_iter().map(agent_row))
}

fn state_color(state: ExampleState) -> Rgba {
    rgb(match state {
        ExampleState::Queued => AMBER,
        ExampleState::Running => ACCENT,
        ExampleState::Succeeded => GREEN,
    })
}

fn task_row(task: TaskExample) -> Div {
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
                .child(div().font_weight(FontWeight::MEDIUM).child(task.title))
                .child(div().text_sm().text_color(rgb(MUTED)).child(task.agent)),
        )
        .child(
            div()
                .text_sm()
                .text_color(state_color(task.state))
                .child(task.state.label()),
        )
}

fn tasks() -> Div {
    panel("Example tasks")
        .child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(REAL_OPERATIONS),
        )
        .children(TASKS.into_iter().map(task_row))
}

fn metric_row(metric: MetricExample) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_sm().child(metric.name))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child(format!("{}%", metric.percent)),
                ),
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

fn system() -> Div {
    panel("Illustrative system resources")
        .child(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("Synthetic values, not device measurements"),
        )
        .children(METRICS.into_iter().map(metric_row))
}

fn events() -> Div {
    panel("Illustrative event history").children(EVENTS.into_iter().map(|(id, event)| {
        div()
            .flex()
            .gap_4()
            .py_2()
            .child(div().text_color(rgb(MUTED)).child(id))
            .child(div().child(event))
    }))
}

fn settings() -> Div {
    panel("Connection & capabilities")
        .child(CONNECTION)
        .child(REAL_OPERATIONS)
        .child(div().text_sm().text_color(rgb(MUTED)).child(
            "This build is a presentation prototype. No database is opened, no account is connected, and no commands are executed.",
        ))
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

//! Actual Rune headless runtime integration, not native platform evidence.
use super::*;
use pap_rune_du0::client::ClientError;
use rune::rune_a11y::{Live, Role};
use rune::{Env, QuitReason, Runtime, Shell};
use std::{thread, time::Instant};

fn runtime() -> Runtime<State> {
    let mut rt = app().headless_runtime((1000.0, 720.0), Env::default());
    rt.frame(0.0);
    rt
}

fn settle(rt: &mut Runtime<State>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !rt.state.refresh.is_idle() {
        assert!(Instant::now() < deadline, "host failed to reap worker");
        rt.frame(0.016);
        thread::yield_now();
    }
    rt.frame(0.016);
}

fn click(rt: &mut Runtime<State>, scenario: DemoScenario) {
    // Rune's real headless pointer route settles previous view geometry first.
    rt.click(scenario.key());
}

fn assert_loading(rt: &Runtime<State>) {
    assert!(matches!(rt.state.client.state(), LoadState::Loading(_)));
    assert!(rt.state.client.snapshot().is_none());
    assert!(rt.state.client.loaded_at().is_none());
    assert_refresh_status(rt, "Loading synthetic data");
}

fn assert_refresh_status(rt: &Runtime<State>, label: &str) {
    assert!(rt.find("refresh-status").is_some());
    let tree = rt.accessibility_tree();
    let mut notices = tree.nodes.iter().filter(|(_, node)| {
        node.label() == Some(label) && matches!(node.role(), Role::Status | Role::Alert)
    });
    let (_, notice) = notices
        .next()
        .expect("refresh status in accessibility tree");
    assert_eq!(notice.role(), Role::Status);
    assert_eq!(notice.live(), Some(Live::Polite));
    assert!(notices.next().is_none(), "duplicate refresh status");
}

#[test]
fn visible_refresh_routes_error_empty_and_recovery() {
    let mut rt = runtime();
    click(&mut rt, DemoScenario::Unavailable);
    assert_loading(&rt);
    assert!(rt.find("overview-counts").is_none());
    settle(&mut rt);
    assert_eq!(
        rt.state.client.state(),
        &LoadState::Failed(ClientError::DemoUnavailable)
    );
    assert_refresh_status(&rt, ClientError::DemoUnavailable.label());
    assert!(rt.find("overview-counts").is_none());

    click(&mut rt, DemoScenario::Empty);
    assert_loading(&rt);
    settle(&mut rt);
    assert!(rt.state.client.snapshot().unwrap().tasks.is_empty());
    assert!(rt.find("refresh-status").is_none());
    assert!(rt.find("overview-counts").is_some());

    click(&mut rt, DemoScenario::Normal);
    assert_loading(&rt);
    settle(&mut rt);
    assert_eq!(rt.state.client.snapshot().unwrap().tasks.len(), 5);
    assert_eq!(rt.state.client.generation(), 3);
    assert!(rt.find("refresh-status").is_none());
}

#[test]
fn empty_snapshot_announces_missing_resources_tasks_and_events() {
    let mut rt = runtime();
    click(&mut rt, DemoScenario::Empty);
    settle(&mut rt);
    for (navigation, key, label) in [
        ("nav-overview", "metric-empty", "No example resource data."),
        ("nav-overview", "overview-tasks-empty", "No example tasks."),
        ("nav-system", "metric-empty", "No example resource data."),
        ("nav-events", "event-empty", "No example events."),
    ] {
        rt.click(navigation);
        assert!(rt.find(key).is_some(), "missing {key}");
        assert!(
            rt.accessibility_tree()
                .nodes
                .iter()
                .any(|(_, node)| { node.role() == Role::Label && node.value() == Some(label) }),
            "missing accessible label {label}"
        );
    }
}

#[test]
fn loading_removes_selected_task_and_never_restores_it_after_recovery() {
    let mut rt = runtime();
    rt.click("nav-tasks");
    rt.click("task-demo-report");
    assert!(rt.state.client.task_detail().is_some());
    assert!(rt.find("detail-id").is_some());

    click(&mut rt, DemoScenario::Unavailable);
    assert_loading(&rt);
    assert!(rt.state.client.task_detail().is_none());
    assert!(rt.find("task-demo-report").is_none());
    assert!(rt.find("detail-id").is_none());
    settle(&mut rt);
    assert_refresh_status(&rt, ClientError::DemoUnavailable.label());

    click(&mut rt, DemoScenario::Normal);
    assert_loading(&rt);
    settle(&mut rt);
    assert!(rt.state.client.task_detail().is_none());
    assert!(rt.find("task-demo-report").is_some());
    assert!(rt.find("detail-placeholder").is_some());
    assert!(rt.find("detail-id").is_none());
}

#[test]
fn overview_and_events_open_the_exact_task_with_visible_filter() {
    use pap_domain::TaskState;
    use pap_rune_du0::client::TaskFilter;

    let mut rt = runtime();
    rt.click("nav-tasks");
    rt.click("filter-running");
    assert_eq!(
        rt.state.client.filter(),
        TaskFilter::State(TaskState::Running)
    );
    rt.click("nav-overview");
    rt.click("overview-task-demo-report");
    assert_eq!(rt.state.workbench.page(), Page::Tasks);
    assert_eq!(rt.state.client.filter(), TaskFilter::All);
    assert_eq!(
        rt.state.client.task_detail().unwrap().id.as_str(),
        "demo-report"
    );
    assert!(rt.find("related-event-3").is_some());
    assert!(rt.find("related-event-2").is_none());

    rt.click("task-demo-notes");
    assert!(rt.find("related-events-empty").is_some());
    assert!(rt.find("related-event-3").is_none());
    rt.click("nav-events");
    rt.click("event-2");
    assert_eq!(rt.state.workbench.page(), Page::Tasks);
    assert_eq!(
        rt.state.client.task_detail().unwrap().id.as_str(),
        "demo-backlog"
    );
    assert!(rt.find("related-event-2").is_some());
    assert!(rt.find("related-event-3").is_none());

    rt.click("filter-succeeded");
    rt.click("nav-overview");
    rt.click("overview-task-demo-report");
    assert_eq!(
        rt.state.client.filter(),
        TaskFilter::State(TaskState::Succeeded)
    );
    assert_eq!(
        rt.state.client.task_detail().unwrap().id.as_str(),
        "demo-report"
    );
    assert!(rt.find("task-demo-report").is_some());
    assert!(rt.find("task-demo-backlog").is_none());
}

fn direct_poll(state: &mut State, now: f64) -> (bool, Tx) {
    let mut tx = Tx {
        clock: now,
        ..Tx::default()
    };
    (poll(state, now, &mut tx), tx)
}

#[test]
fn superseding_refresh_rearms_deadline_and_idle_poll_does_not_wake() {
    let mut state = State::default();
    let (published, tx) = direct_poll(&mut state, 1.0);
    assert!(!published);
    assert!(tx.wakes.is_empty());

    assert!(state.request_refresh(DemoScenario::Normal));
    let (published, tx) = direct_poll(&mut state, 1.0);
    assert!(!published);
    assert_eq!(tx.wakes.len(), 1);
    let first = state.loading_visible_after.unwrap();

    assert!(state.request_refresh(DemoScenario::Empty));
    let (published, tx) = direct_poll(&mut state, 1.008);
    assert!(!published);
    assert_eq!(tx.wakes.len(), 1);
    let latest = state.loading_visible_after.unwrap();
    assert!(latest > first);
    assert_eq!(state.client.generation(), 2);

    let (published, tx) = direct_poll(&mut state, first);
    assert!(!published);
    assert_eq!(tx.wakes.len(), 1);
    assert!(matches!(state.client.state(), LoadState::Loading(_)));
    assert!(state.client.snapshot().is_none());

    let deadline = Instant::now() + Duration::from_secs(5);
    while !state.refresh.is_idle() {
        assert!(Instant::now() < deadline, "worker did not settle");
        direct_poll(&mut state, latest);
        thread::yield_now();
    }
    assert!(state.client.snapshot().unwrap().tasks.is_empty());
    assert_eq!(state.client.generation(), 2);
    assert!(state.loading_visible_after.is_none());
    let (published, tx) = direct_poll(&mut state, latest + 1.0);
    assert!(!published);
    assert!(tx.wakes.is_empty());
}

#[test]
fn close_and_quit_reap_before_completing_headless_lifecycle() {
    for quit in [false, true] {
        let mut rt = runtime();
        click(&mut rt, DemoScenario::Normal);
        assert_loading(&rt);
        assert!(rt.state.loading_visible_after.is_some());
        // The selected presentation deadline has not allowed the host to reap
        // the ticket yet, even if the finite worker has finished.
        assert!(!rt.state.refresh.is_idle());
        if quit {
            assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
        } else {
            assert_eq!(rt.request_close(), CloseResponse::Defer);
        }
        assert!(!rt.window_closed());
        assert!(rt.take_shell_request().is_none());
        settle(&mut rt);
        assert!(rt.state.refresh.is_closed());
        assert!(rt.state.loading_visible_after.is_none());
        assert!(matches!(rt.state.client.state(), LoadState::Loading(_)));
        // A bare headless Runtime latches shell commands; the native host consumes them.
        // Check the exact deferred command before explicitly driving headless acceptance.
        let expected = if quit { Shell::Quit } else { Shell::Close };
        assert_eq!(rt.take_shell_request(), Some(expected));
        assert!(rt.take_shell_request().is_none());
        assert!(!rt.window_closed());
        if quit {
            assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Quit);
            assert!(rt.quitted());
        } else {
            assert_eq!(rt.request_close(), CloseResponse::Close);
        }
        assert!(rt.window_closed());
        assert!(matches!(rt.state.client.state(), LoadState::Loading(_)));
    }
}

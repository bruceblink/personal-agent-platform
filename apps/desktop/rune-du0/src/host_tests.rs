//! Actual Rune headless runtime integration, not native platform evidence.
use super::*;
use pap_rune_du0::client::ClientError;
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
    let (x, y) = rt.find(scenario.key()).expect("visible refresh control");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.016);
}

#[test]
fn visible_refresh_routes_error_empty_and_recovery() {
    let mut rt = runtime();
    click(&mut rt, DemoScenario::Unavailable);
    settle(&mut rt);
    assert_eq!(
        rt.state.client.state(),
        &LoadState::Failed(ClientError::DemoUnavailable)
    );
    assert!(rt.find("refresh-error").is_some());
    assert!(rt.find("overview-counts").is_none());

    click(&mut rt, DemoScenario::Empty);
    settle(&mut rt);
    assert!(rt.state.client.snapshot().unwrap().tasks.is_empty());
    assert!(rt.find("refresh-error").is_none());
    assert!(rt.find("overview-counts").is_some());

    click(&mut rt, DemoScenario::Normal);
    settle(&mut rt);
    assert_eq!(rt.state.client.snapshot().unwrap().tasks.len(), 5);
    assert_eq!(rt.state.client.generation(), 3);
}

#[test]
fn close_and_quit_reap_before_completing_headless_lifecycle() {
    for quit in [false, true] {
        let mut rt = runtime();
        let state = &mut rt.state;
        assert!(
            state
                .refresh
                .request(&mut state.client, DemoScenario::Normal)
        );
        assert!(matches!(state.client.state(), LoadState::Loading(_)));
        // No poll has reaped the ticket yet, even if the finite worker has finished.
        if quit {
            assert_eq!(rt.request_quit(QuitReason::User), QuitResponse::Defer);
        } else {
            assert_eq!(rt.request_close(), CloseResponse::Defer);
        }
        assert!(!rt.window_closed());
        assert!(rt.take_shell_request().is_none());
        settle(&mut rt);
        assert!(rt.state.refresh.is_closed());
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

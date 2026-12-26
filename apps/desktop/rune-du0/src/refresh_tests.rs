use super::*;
use crate::client::{LoadState, TaskFilter};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

fn settle(owner: &mut RefreshOwner, client: &mut ClientState) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while owner.active.is_some() {
        assert!(Instant::now() < deadline, "synthetic worker did not finish");
        owner.poll(client);
        thread::yield_now();
    }
    assert!(owner.is_idle());
}

#[test]
fn actual_backend_normal_empty_error_and_recovery() {
    let mut client = ClientState::new(Some(1));
    let mut owner = RefreshOwner::default();
    for scenario in [
        DemoScenario::Empty,
        DemoScenario::Unavailable,
        DemoScenario::Normal,
    ] {
        assert!(owner.request(&mut client, scenario));
        assert!(matches!(client.state(), LoadState::Loading(_)));
        assert!(client.loaded_at().is_none());
        assert!(client.snapshot().is_none());
        settle(&mut owner, &mut client);
        match scenario {
            DemoScenario::Empty => assert!(client.snapshot().unwrap().tasks.is_empty()),
            DemoScenario::Unavailable => {
                assert_eq!(
                    client.state(),
                    &LoadState::Failed(ClientError::DemoUnavailable)
                );
                assert!(client.loaded_at().is_none());
            }
            DemoScenario::Normal => assert_eq!(client.snapshot().unwrap().tasks.len(), 5),
        }
    }
    assert_eq!(client.generation(), 3);
}

fn held_worker(client: &mut ClientState) -> (RefreshOwner, mpsc::Sender<()>) {
    let ticket = client.begin_refresh(DemoScenario::Normal).unwrap();
    let (release, wait) = mpsc::channel();
    let handle = thread::spawn(move || {
        wait.recv().expect("test releases worker");
        MockBackend::new(ticket.scenario()).load()
    });
    (
        RefreshOwner {
            active: Some(Active { ticket, handle }),
            pending: None,
            closing: false,
        },
        release,
    )
}

#[test]
fn only_latest_pending_replaces_active_result() {
    let mut client = ClientState::new(Some(1));
    let (mut owner, release) = held_worker(&mut client);
    assert!(owner.request(&mut client, DemoScenario::Unavailable));
    assert!(owner.request(&mut client, DemoScenario::Empty));
    assert_eq!(client.generation(), 3);
    assert_eq!(owner.pending.unwrap().scenario(), DemoScenario::Empty);
    assert!(!owner.poll(&mut client));
    assert!(matches!(client.state(), LoadState::Loading(_)));
    assert_eq!(client.filter(), TaskFilter::All);
    release.send(()).unwrap();
    settle(&mut owner, &mut client);
    assert!(client.snapshot().unwrap().tasks.is_empty());
    assert!(owner.pending.is_none());
}

#[test]
fn close_preserves_owned_slot_until_reap_and_suppresses_result() {
    let mut client = ClientState::new(Some(1));
    let (mut owner, release) = held_worker(&mut client);
    assert!(owner.request(&mut client, DemoScenario::Unavailable));
    owner.begin_close();
    owner.begin_close();
    assert!(owner.pending.is_none());
    assert!(!owner.is_closed());
    assert!(!owner.poll(&mut client));
    assert!(!owner.request(&mut client, DemoScenario::Normal));
    release.send(()).unwrap();
    settle(&mut owner, &mut client);
    assert!(owner.is_closed());
    assert!(matches!(client.state(), LoadState::Loading(_)));
    assert!(client.snapshot().is_none());
}

#[test]
fn panic_becomes_worker_failure_not_success() {
    let mut client = ClientState::new(Some(1));
    let ticket = client.begin_refresh(DemoScenario::Normal).unwrap();
    let mut owner = RefreshOwner {
        active: Some(Active {
            ticket,
            handle: thread::spawn(|| panic!("synthetic test panic")),
        }),
        pending: None,
        closing: false,
    };
    settle(&mut owner, &mut client);
    assert_eq!(
        client.state(),
        &LoadState::Failed(ClientError::DemoWorkerFailed)
    );
    assert!(client.loaded_at().is_none());
}

#[test]
fn fallback_drop_reaps_finite_owned_worker() {
    let mut client = ClientState::new(Some(1));
    let ticket = client.begin_refresh(DemoScenario::Normal).unwrap();
    let (release, wait) = mpsc::channel();
    let (finished, observed) = mpsc::channel();
    let owner = RefreshOwner {
        active: Some(Active {
            ticket,
            handle: thread::spawn(move || {
                wait.recv().unwrap();
                finished.send(()).unwrap();
                MockBackend::new(ticket.scenario()).load()
            }),
        }),
        pending: None,
        closing: false,
    };
    let (started, ready) = mpsc::channel();
    let dropper = thread::spawn(move || {
        started.send(()).unwrap();
        drop(owner);
        // Once Drop returns, worker completion must already have been observed.
        observed.try_recv().is_ok()
    });
    ready.recv_timeout(Duration::from_secs(5)).unwrap();
    release.send(()).unwrap();
    assert!(dropper.join().unwrap());
}

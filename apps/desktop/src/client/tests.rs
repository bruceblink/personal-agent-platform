use super::*;

fn normal() -> Snapshot {
    MockBackend::new(DemoScenario::Normal).load().unwrap()
}

fn finish(state: &mut ClientState, scenario: DemoScenario, at: u64) {
    let ticket = state.begin_refresh(scenario).unwrap();
    assert!(state.complete_refresh(ticket, MockBackend::new(scenario).load(), Some(at)));
}

#[test]
fn fixture_is_versioned_deterministic_and_disconnected() {
    let data = normal();
    assert_eq!(data, normal());
    assert_eq!(data.version, VIEW_VERSION);
    assert_eq!(data.source, DataSource::SyntheticDemo);
    assert_eq!(data.connection, Connection::Disconnected);
    assert_eq!(data.agents.len(), 3);
    assert_eq!(data.tasks.len(), 5);
    assert_eq!(data.events.len(), 3);
    assert_eq!(data.metrics.len(), 3);
    assert_eq!(data.validate(), Ok(()));
    assert!(data.source_updated_at.contains("fixture"));
}

#[test]
fn shared_ids_and_all_lifecycle_labels_remain_distinct() {
    let states = [
        TaskState::Created,
        TaskState::Admitted,
        TaskState::Queued,
        TaskState::Running,
        TaskState::WaitingApproval,
        TaskState::Suspended,
        TaskState::Cancelling,
        TaskState::Succeeded,
        TaskState::Failed,
        TaskState::Rejected,
        TaskState::Cancelled,
        TaskState::TimedOut,
        TaskState::OutcomeUnknown,
    ];
    assert_eq!(
        states
            .into_iter()
            .map(state_label)
            .collect::<BTreeSet<_>>()
            .len(),
        13
    );
    assert_ne!(
        state_label(TaskState::Cancelling),
        state_label(TaskState::Cancelled)
    );
    assert_ne!(
        state_label(TaskState::OutcomeUnknown),
        state_label(TaskState::Succeeded)
    );
    assert!(!TaskState::Cancelling.is_terminal());
    assert!(!TaskState::OutcomeUnknown.is_terminal());
    assert!(AgentId::new(" bad").is_err());
    assert!(TaskId::new("x".repeat(129)).is_err());
}

#[test]
fn filtering_and_detail_selection_use_exact_shared_ids() {
    let mut state = ClientState::new(Some(7));
    let queued = task_id("demo-priorities");
    let running = task_id("demo-backlog");
    assert_eq!(state.visible_tasks().count(), 5);
    assert!(state.select_task(&queued));
    assert_eq!(state.task_detail().unwrap().id, queued);
    state.set_filter(TaskFilter::State(TaskState::Queued));
    assert_eq!(state.visible_tasks().count(), 2);
    assert_eq!(state.task_detail().unwrap().id, queued);
    assert!(!state.select_task(&running));
    state.set_filter(TaskFilter::State(TaskState::Running));
    assert!(state.task_detail().is_none());
    assert_eq!(state.visible_tasks().count(), 1);
    assert!(state.select_task(&running));
    state.set_filter(TaskFilter::State(TaskState::OutcomeUnknown));
    assert_eq!(state.visible_tasks().count(), 0);
    assert!(state.task_detail().is_none());
    assert!(!state.select_task(&task_id("missing")));
}

#[test]
fn agent_detail_requires_an_existing_identity() {
    let mut state = ClientState::new(Some(1));
    let id = agent_id("demo-assistant");
    assert!(state.select_agent(&id));
    assert_eq!(state.agent_detail().unwrap().id, id);
    assert!(!state.select_agent(&agent_id("missing")));
    assert_eq!(state.agent_detail().unwrap().id, id);
}

#[test]
fn refresh_immediately_invalidates_previous_snapshot_and_selections() {
    let mut state = ClientState::new(Some(1));
    assert!(state.select_task(&task_id("demo-report")));
    assert!(state.select_agent(&agent_id("demo-brief")));
    state.set_filter(TaskFilter::State(TaskState::Succeeded));
    let ticket = state.begin_refresh(DemoScenario::Normal).unwrap();
    assert!(matches!(state.state(), LoadState::Loading(t) if *t == ticket));
    assert!(state.snapshot().is_none());
    assert!(state.task_detail().is_none());
    assert!(state.agent_detail().is_none());
    assert_eq!(state.filter(), TaskFilter::All);
    assert_eq!(state.loaded_at(), None);
    assert_eq!(state.visible_tasks().count(), 0);
    assert!(!state.select_task(&task_id("demo-report")));
    assert!(state.complete_refresh(ticket, Ok(normal()), Some(2)));
    assert_eq!(state.loaded_at(), Some(2));
    assert_eq!(state.visible_tasks().count(), 5);
    assert!(state.task_detail().is_none());
}

#[test]
fn superseded_and_duplicate_results_cannot_replace_current_state() {
    let mut state = ClientState::new(Some(1));
    let first = state.begin_refresh(DemoScenario::Normal).unwrap();
    let second = state.begin_refresh(DemoScenario::Empty).unwrap();
    assert_ne!(first, second);
    assert!(!state.complete_refresh(first, Ok(normal()), Some(2)));
    assert!(matches!(state.state(), LoadState::Loading(t) if *t == second));
    assert!(state.complete_refresh(
        second,
        MockBackend::new(DemoScenario::Empty).load(),
        Some(3)
    ));
    assert!(state.snapshot().unwrap().tasks.is_empty());
    assert!(!state.complete_refresh(first, Err(ClientError::DemoUnavailable), Some(4)));
    assert!(!state.complete_refresh(second, Ok(normal()), Some(5)));
    assert_eq!(state.loaded_at(), Some(3));
    assert!(state.snapshot().unwrap().tasks.is_empty());
}

#[test]
fn empty_and_failure_are_not_successful_live_data() {
    let mut state = ClientState::new(None);
    finish(&mut state, DemoScenario::Empty, 4);
    let data = state.snapshot().unwrap();
    assert_eq!(data.source, DataSource::SyntheticDemo);
    assert_eq!(data.connection, Connection::Disconnected);
    assert!(
        data.agents.is_empty()
            && data.tasks.is_empty()
            && data.metrics.is_empty()
            && data.events.is_empty()
    );
    assert_eq!(state.loaded_at(), Some(4));
    finish(&mut state, DemoScenario::Unavailable, 5);
    assert_eq!(
        state.state(),
        &LoadState::Failed(ClientError::DemoUnavailable)
    );
    assert!(state.snapshot().is_none());
    assert_eq!(state.loaded_at(), None);
    assert!(state.task_detail().is_none());
    finish(&mut state, DemoScenario::Normal, 6);
    assert_eq!(state.visible_tasks().count(), 5);
    assert_eq!(state.loaded_at(), Some(6));
}

#[test]
fn snapshot_version_and_relationships_are_checked() {
    let mut data = normal();
    data.version += 1;
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.tasks[0].agent_id = agent_id("missing");
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.events[0].task_id = task_id("missing");
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.events[1].sequence = data.events[0].sequence;
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
}

#[test]
fn duplicate_identifiers_are_rejected() {
    let mut data = normal();
    data.agents.push(data.agents[0].clone());
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.tasks.push(data.tasks[0].clone());
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.metrics.push(data.metrics[0].clone());
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
}

#[test]
fn list_text_and_metric_budgets_are_enforced() {
    let mut data = normal();
    data.agents = (0..=MAX_AGENTS)
        .map(|i| AgentView {
            id: agent_id(&format!("agent-{i}")),
            name: "Name".into(),
            role: "Role".into(),
            availability: "Idle".into(),
        })
        .collect();
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.tasks = (0..=MAX_TASKS)
        .map(|i| TaskView {
            id: task_id(&format!("task-{i}")),
            agent_id: agent_id("demo-brief"),
            title: "Task".into(),
            summary: "Synthetic".into(),
            state: TaskState::Queued,
        })
        .collect();
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.events = (1..=MAX_EVENTS + 1)
        .map(|i| EventView {
            sequence: i as u64,
            task_id: task_id("demo-report"),
            description: "Fixture".into(),
        })
        .collect();
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.metrics[0].percent = 101;
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    let mut data = normal();
    data.tasks[0].summary = "x".repeat(MAX_TEXT_BYTES);
    assert_eq!(data.validate(), Ok(()));
    data.tasks[0].summary.push('x');
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
    data.tasks[0].summary = "bad\ntext".into();
    assert_eq!(data.validate(), Err(ClientError::InvalidSnapshot));
}

#[test]
fn invalid_response_does_not_leave_a_previous_success_visible() {
    let mut state = ClientState::new(Some(1));
    let ticket = state.begin_refresh(DemoScenario::Normal).unwrap();
    let mut data = normal();
    data.version += 1;
    assert!(state.complete_refresh(ticket, Ok(data), Some(2)));
    assert_eq!(
        state.state(),
        &LoadState::Failed(ClientError::InvalidSnapshot)
    );
    assert_eq!(state.loaded_at(), None);
    assert!(state.snapshot().is_none());
}

#[test]
fn generation_exhaustion_fails_closed_without_wrapping() {
    let mut state = ClientState::new(Some(1));
    state.generation = u64::MAX - 1;
    let ticket = state.begin_refresh(DemoScenario::Normal).unwrap();
    assert_eq!(state.generation(), u64::MAX);
    assert!(state.begin_refresh(DemoScenario::Normal).is_none());
    assert_eq!(
        state.state(),
        &LoadState::Failed(ClientError::GenerationExhausted)
    );
    assert_eq!(state.generation(), u64::MAX);
    assert!(!state.complete_refresh(ticket, Ok(normal()), Some(2)));
}

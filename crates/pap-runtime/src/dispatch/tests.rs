use super::*;
use pap_domain::{Agent, CapabilityDescriptor, CapabilityKind, Grant, GrantId, ResourceBudget};

struct Fixture {
    policy: Policy,
    session: Session,
    task: Task,
    run: Run,
    action: Action,
    request: MockRequest,
    grant_id: GrantId,
}

impl Fixture {
    fn new(work_ms: u64, output_limit: usize) -> Self {
        let agent = Agent::new(
            AgentId::new("agent").unwrap(),
            "synthetic",
            SecurityDomain::Sandbox,
        )
        .unwrap();
        let session = Session::new(SessionId::new("session").unwrap(), &agent);
        let mut task = Task::new(TaskId::new("task").unwrap(), &agent);
        task.transition(0, TaskState::Admitted).unwrap();
        task.transition(1, TaskState::Queued).unwrap();
        let run = Run::new(RunId::new("run").unwrap(), &task, &session).unwrap();
        let request = MockRequest {
            capability: CapabilityId::new("synthetic.echo").unwrap(),
            input: "synthetic input".into(),
            work_ms,
            output: "result".into(),
        };
        let resource = ResourceId::new("synthetic:fixture").unwrap();
        let action = Action::new(
            ActionId::new("action").unwrap(),
            &run,
            request.capability.clone(),
            1,
            resource.clone(),
            request.canonical_arguments().unwrap(),
        )
        .unwrap();
        let mut policy = Policy::new(8);
        policy.register_agent(agent.clone()).unwrap();
        policy
            .register_capability(CapabilityDescriptor {
                id: request.capability.clone(),
                version: 1,
                kind: CapabilityKind::SyntheticRead,
            })
            .unwrap();
        let grant_id = GrantId::new("grant").unwrap();
        policy
            .grant(Grant {
                id: grant_id.clone(),
                agent_id: agent.id().clone(),
                domain: agent.domain(),
                capability: request.capability.clone(),
                capability_version: 1,
                resource,
                arguments: request.canonical_arguments().unwrap(),
                budget: ResourceBudget {
                    max_concurrent_runs: 1,
                    max_queued_runs: 2,
                    max_duration_ms: 40,
                    max_input_bytes: 1024,
                    max_output_bytes: output_limit,
                    max_cost_microunits: 0,
                },
                expires_at_ms: 100,
            })
            .unwrap();
        Self {
            policy,
            session,
            task,
            run,
            action,
            request,
            grant_id,
        }
    }
    fn authorize(&self) -> AuthorizedContext {
        self.policy
            .authorize(
                &self.grant_id,
                self.action.invocation(),
                0,
                AdmissionSnapshot::default(),
            )
            .unwrap()
    }
    fn dispatch(
        &mut self,
        context: AuthorizedContext,
        request: MockRequest,
        control: DispatchControl,
    ) -> Result<DispatchReport, DispatchError> {
        dispatch_mock(
            &mut self.policy,
            context,
            ExecutionEntities {
                session: &self.session,
                task: &mut self.task,
                run: &mut self.run,
                action: &mut self.action,
            },
            request,
            control,
        )
    }
    fn states(&self) -> (TaskState, TaskState, TaskState) {
        (self.task.state(), self.run.state(), self.action.state())
    }
}

#[test]
fn authorized_dispatch_correlates_entities_and_records_all_transitions() {
    let mut f = Fixture::new(10, 32);
    let report = f
        .dispatch(f.authorize(), f.request.clone(), DispatchControl::default())
        .unwrap();
    assert_eq!(report.agent_id, *f.task.agent_id());
    assert_eq!(report.session_id, *f.session.id());
    assert_eq!(report.task_id, *f.task.id());
    assert_eq!(report.run_id, *f.run.id());
    assert_eq!(report.action_id, *f.action.invocation().action_id());
    assert_eq!(
        report.execution.outcome,
        RunOutcome::Succeeded {
            output: "result".into()
        }
    );
    assert_eq!(
        f.states(),
        (
            TaskState::Succeeded,
            TaskState::Succeeded,
            TaskState::Succeeded
        )
    );
    assert_eq!(f.task.history().len(), 4);
    assert_eq!(f.run.history().len(), 2);
    assert_eq!(f.action.history().len(), 4);
    assert_eq!(f.policy.spent_action_count(), 1);
}

#[test]
fn request_tampering_is_rejected_before_consuming_or_transitioning() {
    for field in 0..4 {
        let mut f = Fixture::new(10, 32);
        let context = f.authorize();
        let mut request = f.request.clone();
        match field {
            0 => request.input.push('x'),
            1 => request.output.push('x'),
            2 => request.work_ms += 1,
            _ => request.capability = CapabilityId::new("other").unwrap(),
        }
        assert_eq!(
            f.dispatch(context, request, DispatchControl::default()),
            Err(DispatchError::RequestMismatch)
        );
        assert_eq!(
            f.states(),
            (TaskState::Queued, TaskState::Queued, TaskState::Created)
        );
        assert_eq!(f.policy.spent_action_count(), 0);
    }
}

#[test]
fn revoked_expired_and_closed_session_requests_do_not_execute() {
    for reason in 0..3 {
        let mut f = Fixture::new(10, 32);
        let context = f.authorize();
        let mut control = DispatchControl::default();
        match reason {
            0 => f.policy.revoke(&f.grant_id).unwrap(),
            1 => control.now_ms = 100,
            _ => f.session.close(),
        }
        assert!(f.dispatch(context, f.request.clone(), control).is_err());
        assert_eq!(
            f.states(),
            (TaskState::Queued, TaskState::Queued, TaskState::Created)
        );
        assert_eq!(f.policy.spent_action_count(), 0);
    }
}

#[test]
fn failure_timeout_and_cancel_are_distinct_and_cancel_has_mock_evidence() {
    for (work_ms, control, expected, elapsed) in [
        (
            10,
            DispatchControl {
                completion: MockCompletion::Failure,
                ..Default::default()
            },
            TaskState::Failed,
            10,
        ),
        (
            40,
            DispatchControl {
                completion: MockCompletion::Failure,
                ..Default::default()
            },
            TaskState::TimedOut,
            40,
        ),
        (
            100,
            DispatchControl {
                timeline: MockTimeline {
                    cancel_at_ms: Some(8),
                },
                ..Default::default()
            },
            TaskState::Cancelled,
            8,
        ),
    ] {
        let mut f = Fixture::new(work_ms, 32);
        let report = f
            .dispatch(f.authorize(), f.request.clone(), control)
            .unwrap();
        assert_eq!(f.states(), (expected, expected, expected));
        assert_eq!(report.execution.elapsed_ms, elapsed);
        let last = f.action.history().last().unwrap();
        if expected == TaskState::Cancelled {
            assert_eq!(last.from, TaskState::Cancelling);
            assert_eq!(
                last.evidence.as_ref().unwrap().reference().as_str(),
                "mock:no-execution-resources"
            );
        } else {
            assert!(last.evidence.is_none());
        }
    }
}

#[test]
fn trusted_output_budget_blocks_output_and_consumes_the_attempt_once() {
    let mut f = Fixture::new(10, 5);
    let another = f.authorize();
    let report = f
        .dispatch(f.authorize(), f.request.clone(), DispatchControl::default())
        .unwrap();
    assert_eq!(report.execution.outcome, RunOutcome::OutputLimitExceeded);
    assert_eq!(report.execution.elapsed_ms, 0);
    assert_eq!(
        f.states(),
        (TaskState::Failed, TaskState::Failed, TaskState::Failed)
    );
    assert!(f
        .dispatch(another, f.request.clone(), DispatchControl::default())
        .is_err());
    assert_eq!(f.policy.spent_action_count(), 1);
}

#[test]
fn live_admission_is_rechecked_without_changing_entity_records() {
    let mut f = Fixture::new(10, 32);
    let control = DispatchControl {
        load: AdmissionSnapshot {
            active_runs: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        f.dispatch(f.authorize(), f.request.clone(), control),
        Err(DispatchError::Authorization(AuthorizationError::WouldQueue))
    );
    assert_eq!(
        f.states(),
        (TaskState::Queued, TaskState::Queued, TaskState::Created)
    );
    assert_eq!(f.policy.spent_action_count(), 0);
}

#[test]
fn canonical_request_encoding_is_unambiguous_and_bounded() {
    let mut a = Fixture::new(10, 32).request;
    let mut b = a.clone();
    a.input = "a".into();
    a.output = "bc".into();
    b.input = "ab".into();
    b.output = "c".into();
    assert_ne!(
        a.canonical_arguments().unwrap(),
        b.canonical_arguments().unwrap()
    );
    a.input = "x".repeat(pap_domain::MAX_ARGUMENT_BYTES);
    assert_eq!(a.canonical_arguments(), Err(DomainError::InvalidArguments));
}

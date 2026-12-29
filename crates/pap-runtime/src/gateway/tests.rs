use super::*;
use pap_domain::{
    Action, AdmissionSnapshot, Agent, AuthorizationError, Grant, ResourceBudget, Run, Session,
    Task, TaskState,
};

struct Fixture {
    policy: Policy,
    session: Session,
    task: Task,
    run: Run,
    action: Action,
    grant: GrantId,
    request: CapabilityRequest,
}

impl Fixture {
    fn new(request: CapabilityRequest, output_limit: usize, duration: u64) -> Self {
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
        let descriptor = request.descriptor();
        let action = Action::new(
            ActionId::new("action").unwrap(),
            &run,
            descriptor.capability.id.clone(),
            descriptor.capability.version,
            descriptor.resource.clone(),
            request.canonical_arguments().unwrap(),
        )
        .unwrap();
        let mut policy = Policy::new(8);
        policy.register_agent(agent.clone()).unwrap();
        for descriptor in CapabilityGateway::descriptors() {
            policy.register_capability(descriptor.capability).unwrap();
        }
        let grant = GrantId::new("grant").unwrap();
        policy
            .grant(Grant {
                id: grant.clone(),
                agent_id: agent.id().clone(),
                domain: SecurityDomain::Sandbox,
                capability: descriptor.capability.id,
                capability_version: descriptor.capability.version,
                resource: descriptor.resource,
                arguments: request.canonical_arguments().unwrap(),
                budget: ResourceBudget {
                    max_concurrent_runs: 1,
                    max_queued_runs: 2,
                    max_duration_ms: duration,
                    max_input_bytes: 3,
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
            grant,
            request,
        }
    }

    fn context(&self) -> AuthorizedContext {
        self.policy
            .authorize(
                &self.grant,
                self.action.invocation(),
                0,
                AdmissionSnapshot::default(),
            )
            .unwrap()
    }

    fn invoke(
        &mut self,
        gateway: &mut CapabilityGateway,
        request: CapabilityRequest,
        control: DispatchControl,
    ) -> Result<DispatchReport, GatewayError> {
        let grant = self.grant.clone();
        gateway.invoke(
            &mut self.policy,
            GatewayAuthorization::Grant(&grant),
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

    fn invoke_context(
        &mut self,
        gateway: &mut CapabilityGateway,
        context: AuthorizedContext,
        control: DispatchControl,
    ) -> Result<DispatchReport, GatewayError> {
        gateway.invoke(
            &mut self.policy,
            GatewayAuthorization::Context(Box::new(context)),
            ExecutionEntities {
                session: &self.session,
                task: &mut self.task,
                run: &mut self.run,
                action: &mut self.action,
            },
            self.request,
            control,
        )
    }

    fn assert_unstarted(&self) {
        assert_eq!(self.task.state(), TaskState::Queued);
        assert_eq!(self.run.state(), TaskState::Queued);
        assert_eq!(self.action.state(), TaskState::Created);
        assert_eq!(self.policy.spent_action_count(), 0);
    }
}

fn gateway() -> CapabilityGateway {
    CapabilityGateway::new(16).unwrap()
}

fn authorization_error(error: AuthorizationError) -> GatewayError {
    GatewayError::Dispatch(DispatchError::Authorization(error))
}

#[test]
fn tasks_list_is_bounded_structured_and_correlated() {
    for limit in 1..=MAX_TASK_ITEMS {
        let request = CapabilityRequest::TasksList { limit };
        let mut f = Fixture::new(request, MAX_PROVIDER_OUTPUT_BYTES, 10);
        let mut gateway = gateway();
        let report = f
            .invoke(&mut gateway, request, DispatchControl::default())
            .unwrap();
        let RunOutcome::Succeeded { output } = report.execution.outcome else {
            panic!("expected success")
        };
        assert!(output.starts_with(r#"{"schema_version":1,"source":"synthetic","items":["#));
        assert!(output.ends_with("]}"));
        assert_eq!(output.matches(r#""id":"todo-"#).count(), usize::from(limit));
        assert_eq!(report.execution.elapsed_ms, 2);
        assert_eq!(report.task_id, *f.task.id());
        assert_eq!(f.task.state(), TaskState::Succeeded);
        assert_eq!(f.run.state(), TaskState::Succeeded);
        assert_eq!(f.action.state(), TaskState::Succeeded);
        assert_eq!(f.policy.spent_action_count(), 1);
        assert_eq!(gateway.audit().len(), 1);
        assert_eq!(gateway.audit()[0].action_id, *f.action.id());
        assert_eq!(gateway.audit()[0].outcome, AuditOutcome::Succeeded);
        assert!(!format!("{:?}", gateway.audit()).contains("Prepare example report"));
    }
}

#[test]
fn system_metrics_are_fixed_not_host_measurements() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, MAX_PROVIDER_OUTPUT_BYTES, 10);
    let mut gateway = gateway();
    let context = f.context();
    let report = f
        .invoke_context(&mut gateway, context, DispatchControl::default())
        .unwrap();
    assert_eq!(report.execution.outcome, RunOutcome::Succeeded {
        output: r#"{"schema_version":1,"source":"synthetic","cpu_percent":24,"memory_percent":58,"disk_percent":37}"#.into(),
    });
    assert_eq!(report.execution.elapsed_ms, 1);
    assert_eq!(gateway.audit()[0].outcome, AuditOutcome::Succeeded);
}

#[test]
fn exact_parameter_and_provider_mismatch_is_rejected_without_consumption() {
    let request = CapabilityRequest::TasksList { limit: 1 };
    for changed in [
        CapabilityRequest::TasksList { limit: 2 },
        CapabilityRequest::SystemMetrics,
    ] {
        let mut f = Fixture::new(request, 1024, 10);
        let mut gateway = gateway();
        assert_eq!(
            f.invoke(&mut gateway, changed, DispatchControl::default()),
            Err(GatewayError::RequestMismatch)
        );
        f.assert_unstarted();
        assert_eq!(
            gateway.audit()[0].outcome,
            AuditOutcome::Rejected(GatewayError::RequestMismatch)
        );
    }
}

#[test]
fn invalid_limits_reject_and_canonical_encodings_are_distinct() {
    let request = CapabilityRequest::TasksList { limit: 1 };
    for limit in [0, 4, u8::MAX] {
        let mut f = Fixture::new(request, 1024, 10);
        let mut gateway = gateway();
        assert_eq!(
            f.invoke(
                &mut gateway,
                CapabilityRequest::TasksList { limit },
                DispatchControl::default()
            ),
            Err(GatewayError::Dispatch(DispatchError::Domain(
                DomainError::InvalidArguments
            )))
        );
        f.assert_unstarted();
    }
    assert_eq!(
        request.canonical_arguments().unwrap().as_bytes(),
        &[2, 1, 1]
    );
    assert_eq!(
        CapabilityRequest::SystemMetrics
            .canonical_arguments()
            .unwrap()
            .as_bytes(),
        &[2, 2]
    );
}

#[test]
fn resource_version_and_unregistered_route_must_match_even_with_a_grant() {
    let request = CapabilityRequest::SystemMetrics;
    for (cap, version, resource) in [
        ("system.get_metrics", 1, "synthetic:other"),
        ("system.get_metrics", 2, "synthetic:system"),
        ("synthetic.report", 1, "synthetic:system"),
        // A policy grant must never alias an external route to synthetic data.
        ("external.system.get_metrics", 1, "synthetic:system"),
        ("external.git.status", 1, "synthetic:system"),
    ] {
        let mut f = Fixture::new(request, 1024, 10);
        f.action = Action::new(
            ActionId::new("action").unwrap(),
            &f.run,
            CapabilityId::new(cap).unwrap(),
            version,
            ResourceId::new(resource).unwrap(),
            request.canonical_arguments().unwrap(),
        )
        .unwrap();
        // Construct a valid Policy grant for the mismatched invocation. A
        // trusted grant alone must not expand the Gateway's fixed route set.
        let i = f.action.invocation();
        if cap != "system.get_metrics" || version != CAPABILITY_VERSION {
            f.policy
                .register_capability(CapabilityDescriptor {
                    id: i.capability().clone(),
                    version,
                    kind: CapabilityKind::SyntheticRead,
                })
                .unwrap();
        }
        f.grant = GrantId::new("mismatched-route-grant").unwrap();
        f.policy
            .grant(Grant {
                id: f.grant.clone(),
                agent_id: i.agent_id().clone(),
                domain: SecurityDomain::Sandbox,
                capability: i.capability().clone(),
                capability_version: version,
                resource: i.resource().clone(),
                arguments: i.arguments().clone(),
                budget: ResourceBudget {
                    max_concurrent_runs: 1,
                    max_queued_runs: 2,
                    max_duration_ms: 10,
                    max_input_bytes: 1024,
                    max_output_bytes: 1024,
                    max_cost_microunits: 0,
                },
                expires_at_ms: 100,
            })
            .unwrap();
        let context = f.context();
        let mut gateway = gateway();
        assert_eq!(
            f.invoke_context(&mut gateway, context, DispatchControl::default()),
            Err(GatewayError::RequestMismatch)
        );
        f.assert_unstarted();
    }
}

#[test]
fn unknown_revoked_and_expired_grants_fail_closed() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let mut gateway = gateway();
    let actual_grant = f.grant.clone();
    f.grant = GrantId::new("missing").unwrap();
    assert_eq!(
        f.invoke(&mut gateway, request, DispatchControl::default()),
        Err(authorization_error(AuthorizationError::UnknownGrant))
    );
    f.grant = actual_grant;
    assert_eq!(
        f.invoke(
            &mut gateway,
            request,
            DispatchControl {
                now_ms: 100,
                ..DispatchControl::default()
            }
        ),
        Err(authorization_error(AuthorizationError::Expired))
    );
    let context = f.context();
    f.policy.revoke(&f.grant).unwrap();
    assert_eq!(
        f.invoke_context(&mut gateway, context, DispatchControl::default()),
        Err(authorization_error(AuthorizationError::StalePolicy))
    );
    f.assert_unstarted();
    assert_eq!(gateway.audit().len(), 3);
}

#[test]
fn foreign_policy_and_closed_session_reject() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let mut gateway = gateway();
    let other = Fixture::new(request, 1024, 10);
    assert_eq!(
        f.invoke_context(&mut gateway, other.context(), DispatchControl::default()),
        Err(authorization_error(AuthorizationError::InvalidIssuer))
    );
    let context = f.context();
    f.session.close();
    assert_eq!(
        f.invoke_context(&mut gateway, context, DispatchControl::default()),
        Err(GatewayError::Dispatch(DispatchError::Domain(
            DomainError::SessionClosed
        )))
    );
    f.assert_unstarted();
}

#[test]
fn load_and_cost_are_rechecked_before_execution() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let mut gateway = gateway();
    let context = f.context();
    assert_eq!(
        f.invoke_context(
            &mut gateway,
            context,
            DispatchControl {
                load: AdmissionSnapshot {
                    active_runs: 1,
                    ..AdmissionSnapshot::default()
                },
                ..DispatchControl::default()
            }
        ),
        Err(authorization_error(AuthorizationError::WouldQueue))
    );
    assert_eq!(
        f.invoke(
            &mut gateway,
            request,
            DispatchControl {
                load: AdmissionSnapshot {
                    requested_cost_microunits: 1,
                    ..AdmissionSnapshot::default()
                },
                ..DispatchControl::default()
            }
        ),
        Err(authorization_error(AuthorizationError::CostLimit))
    );
    f.assert_unstarted();
}

#[test]
fn output_deadline_and_cancellation_are_distinct_consumed_outcomes() {
    let request = CapabilityRequest::SystemMetrics;
    for (output_limit, duration, cancel, expected, audited) in [
        (
            1,
            10,
            None,
            RunOutcome::OutputLimitExceeded,
            AuditOutcome::OutputLimitExceeded,
        ),
        (1024, 1, None, RunOutcome::TimedOut, AuditOutcome::TimedOut),
        (
            1024,
            10,
            Some(0),
            RunOutcome::Cancelled,
            AuditOutcome::Cancelled,
        ),
    ] {
        let mut f = Fixture::new(request, output_limit, duration);
        let mut gateway = gateway();
        let report = f
            .invoke(
                &mut gateway,
                request,
                DispatchControl {
                    timeline: crate::MockTimeline {
                        cancel_at_ms: cancel,
                    },
                    ..DispatchControl::default()
                },
            )
            .unwrap();
        assert_eq!(report.execution.outcome, expected);
        assert_eq!(f.policy.spent_action_count(), 1);
        assert_eq!(gateway.audit()[0].outcome, audited);
        assert!(report.task_state.is_terminal());
    }
}

#[test]
fn repeated_context_cannot_replay_action_using_old_entity_snapshots() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let mut gateway = gateway();
    let duplicate = f.context();
    let old = (f.task.clone(), f.run.clone(), f.action.clone());
    f.invoke(&mut gateway, request, DispatchControl::default())
        .unwrap();
    (f.task, f.run, f.action) = old;
    assert_eq!(
        f.invoke_context(&mut gateway, duplicate, DispatchControl::default()),
        Err(authorization_error(AuthorizationError::Replay))
    );
    assert_eq!(f.policy.spent_action_count(), 1);
}

#[test]
fn audit_capacity_is_fail_closed_and_never_evicts() {
    assert!(matches!(
        CapabilityGateway::new(0),
        Err(GatewayError::InvalidAuditCapacity)
    ));
    assert!(matches!(
        CapabilityGateway::new(MAX_AUDIT_ENTRIES + 1),
        Err(GatewayError::InvalidAuditCapacity)
    ));
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let mut gateway = CapabilityGateway::new(1).unwrap();
    assert_eq!(
        f.invoke(
            &mut gateway,
            CapabilityRequest::TasksList { limit: 1 },
            DispatchControl::default()
        ),
        Err(GatewayError::RequestMismatch)
    );
    let entry = gateway.audit()[0].clone();
    assert_eq!(
        f.invoke(&mut gateway, request, DispatchControl::default()),
        Err(GatewayError::AuditFull)
    );
    f.assert_unstarted();
    assert_eq!(gateway.audit(), &[entry]);
}

#[test]
fn legacy_mock_encoding_cannot_use_gateway_authorization() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let descriptor = request.descriptor();
    let context = f.context();
    let mock = MockRequest {
        capability: descriptor.capability.id,
        input: String::new(),
        work_ms: 1,
        output: "not a provider response".into(),
    };
    assert_ne!(
        mock.canonical_arguments().unwrap(),
        request.canonical_arguments().unwrap()
    );
    assert_eq!(
        crate::dispatch_mock(
            &mut f.policy,
            context,
            ExecutionEntities {
                session: &f.session,
                task: &mut f.task,
                run: &mut f.run,
                action: &mut f.action,
            },
            mock.clone(),
            DispatchControl::default(),
        ),
        Err(DispatchError::RequestMismatch)
    );
    f.assert_unstarted();

    // Even a valid legacy grant using the same capability name cannot enter
    // the Gateway. Its canonical request is a different contract.
    f.action = Action::new(
        ActionId::new("legacy-action").unwrap(),
        &f.run,
        mock.capability.clone(),
        CAPABILITY_VERSION,
        descriptor.resource.clone(),
        mock.canonical_arguments().unwrap(),
    )
    .unwrap();
    f.grant = GrantId::new("legacy-grant").unwrap();
    f.policy
        .grant(Grant {
            id: f.grant.clone(),
            agent_id: f.task.agent_id().clone(),
            domain: SecurityDomain::Sandbox,
            capability: mock.capability.clone(),
            capability_version: CAPABILITY_VERSION,
            resource: descriptor.resource,
            arguments: mock.canonical_arguments().unwrap(),
            budget: ResourceBudget {
                max_concurrent_runs: 1,
                max_queued_runs: 2,
                max_duration_ms: 10,
                max_input_bytes: 1024,
                max_output_bytes: 1024,
                max_cost_microunits: 0,
            },
            expires_at_ms: 100,
        })
        .unwrap();
    let context = f.context();
    let mut gateway = gateway();
    assert_eq!(
        f.invoke_context(&mut gateway, context, DispatchControl::default()),
        Err(GatewayError::RequestMismatch)
    );
    f.assert_unstarted();
}

#[test]
fn context_cannot_authorize_another_action_and_disabled_agent_cannot_start() {
    let request = CapabilityRequest::SystemMetrics;
    let mut f = Fixture::new(request, 1024, 10);
    let context = f.context();
    let descriptor = request.descriptor();
    f.action = Action::new(
        ActionId::new("different-action").unwrap(),
        &f.run,
        descriptor.capability.id,
        CAPABILITY_VERSION,
        descriptor.resource,
        request.canonical_arguments().unwrap(),
    )
    .unwrap();
    let mut gateway = gateway();
    assert_eq!(
        f.invoke_context(&mut gateway, context, DispatchControl::default()),
        Err(authorization_error(AuthorizationError::BindingMismatch))
    );
    f.policy.disable_agent(f.task.agent_id()).unwrap();
    assert_eq!(
        f.invoke(&mut gateway, request, DispatchControl::default()),
        Err(authorization_error(AuthorizationError::AgentDisabled))
    );
    f.assert_unstarted();
}

#[test]
fn cross_domain_and_under_budget_grants_are_rejected() {
    let request = CapabilityRequest::TasksList { limit: 3 };
    let descriptor = request.descriptor();
    let mut policy = Policy::new(8);
    let office = Agent::new(
        AgentId::new("office").unwrap(),
        "synthetic",
        SecurityDomain::Office,
    )
    .unwrap();
    let sandbox = Agent::new(
        AgentId::new("sandbox").unwrap(),
        "synthetic",
        SecurityDomain::Sandbox,
    )
    .unwrap();
    policy.register_agent(office.clone()).unwrap();
    policy.register_agent(sandbox.clone()).unwrap();
    policy
        .register_capability(descriptor.capability.clone())
        .unwrap();
    let mut grant = Grant {
        id: GrantId::new("rejected").unwrap(),
        agent_id: office.id().clone(),
        domain: SecurityDomain::Office,
        capability: descriptor.capability.id,
        capability_version: CAPABILITY_VERSION,
        resource: descriptor.resource,
        arguments: request.canonical_arguments().unwrap(),
        budget: ResourceBudget {
            max_concurrent_runs: 1,
            max_queued_runs: 1,
            max_duration_ms: 10,
            max_input_bytes: 2,
            max_output_bytes: 1024,
            max_cost_microunits: 0,
        },
        expires_at_ms: 100,
    };
    assert_eq!(
        policy.grant(grant.clone()),
        Err(AuthorizationError::ScopeMismatch)
    );
    grant.agent_id = sandbox.id().clone();
    grant.domain = SecurityDomain::Sandbox;
    assert_eq!(policy.grant(grant), Err(AuthorizationError::InputLimit));
    assert_eq!(policy.spent_action_count(), 0);
}

#[test]
fn provider_result_respects_exact_byte_boundary() {
    let request = CapabilityRequest::TasksList { limit: 3 };
    let mut f = Fixture::new(request, 1024, 10);
    let mut g = gateway();
    let report = f
        .invoke(&mut g, request, DispatchControl::default())
        .unwrap();
    let RunOutcome::Succeeded { output } = report.execution.outcome else {
        panic!("expected success")
    };
    let bytes = output.len();
    assert!(bytes <= MAX_PROVIDER_OUTPUT_BYTES);
    for (limit, succeeds) in [(bytes, true), (bytes - 1, false)] {
        let mut f = Fixture::new(request, limit, 10);
        let mut g = gateway();
        let report = f
            .invoke(&mut g, request, DispatchControl::default())
            .unwrap();
        assert_eq!(
            report.execution.outcome,
            if succeeds {
                RunOutcome::Succeeded {
                    output: output.clone(),
                }
            } else {
                RunOutcome::OutputLimitExceeded
            }
        );
        assert_eq!(f.policy.spent_action_count(), 1);
    }
}

mod external_route_boundary;

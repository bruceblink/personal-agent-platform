//! J1 independent negative acceptance; not a Worker wire schema.
//! Fixed local fixture from Ramag's system summary request parser.
//! Do not register a real provider or reinterpret a PAP context as a
//! Ramag local grant.
use super::*;

const RAMAG_REQUEST: &[u8] = br#"{"capability":"ramag.system.get_metrics","version":1,"resource":"local:system-summary","resource_generation":1,"params":{}}"#;
const PAP_ARGUMENTS: &[u8] = &[2, 2];

fn exact_grant_fixture(capability: &str, resource: &str, arguments: &[u8]) -> Fixture {
    let request = CapabilityRequest::SystemMetrics;
    let mut fixture = Fixture::new(request, MAX_PROVIDER_OUTPUT_BYTES, 10);
    fixture.action = Action::new(
        ActionId::new("joint-j1-action").unwrap(),
        &fixture.run,
        CapabilityId::new(capability).unwrap(),
        CAPABILITY_VERSION,
        ResourceId::new(resource).unwrap(),
        Arguments::new(arguments.to_vec()).unwrap(),
    )
    .unwrap();
    let invocation = fixture.action.invocation();
    if capability != "system.get_metrics" {
        fixture
            .policy
            .register_capability(CapabilityDescriptor {
                id: invocation.capability().clone(),
                version: CAPABILITY_VERSION,
                kind: CapabilityKind::SyntheticRead,
            })
            .unwrap();
    }
    fixture.grant = GrantId::new("joint-j1-exact-grant").unwrap();
    fixture
        .policy
        .grant(Grant {
            id: fixture.grant.clone(),
            agent_id: invocation.agent_id().clone(),
            domain: SecurityDomain::Sandbox,
            capability: invocation.capability().clone(),
            capability_version: CAPABILITY_VERSION,
            resource: invocation.resource().clone(),
            arguments: invocation.arguments().clone(),
            budget: ResourceBudget {
                max_concurrent_runs: 1,
                max_queued_runs: 2,
                max_duration_ms: 5000,
                max_input_bytes: 8192,
                max_output_bytes: 65536,
                max_cost_microunits: 0,
            },
            expires_at_ms: 100,
        })
        .unwrap();
    fixture
}

#[test]
fn real_ramag_local_route_and_encoding_do_not_alias_pap_synthetic_provider() {
    let request = CapabilityRequest::SystemMetrics;
    assert_eq!(
        request.canonical_arguments().unwrap().as_bytes(),
        PAP_ARGUMENTS
    );
    for (capability, resource, arguments) in [
        // Exact real route and local fixture request.
        (
            "ramag.system.get_metrics",
            "local:system-summary",
            RAMAG_REQUEST,
        ),
        // Real route using PAP's synthetic canonical arguments.
        (
            "ramag.system.get_metrics",
            "local:system-summary",
            PAP_ARGUMENTS,
        ),
        // Alias the capability but keep the real resource.
        ("system.get_metrics", "local:system-summary", PAP_ARGUMENTS),
        // Alias both route fields but retain the real request encoding.
        ("system.get_metrics", "synthetic:system", RAMAG_REQUEST),
    ] {
        let mut fixture = exact_grant_fixture(capability, resource, arguments);
        let mut gateway = gateway();
        // Policy can authorize the exact synthetic test invocation, but
        // the fixed provider boundary must reject it before consumption.
        let context = fixture.context();
        assert_eq!(
            fixture.invoke(&mut gateway, request, DispatchControl::default()),
            Err(GatewayError::RequestMismatch),
        );
        fixture.assert_unstarted();
        assert_eq!(
            fixture.invoke_context(&mut gateway, context, DispatchControl::default()),
            Err(GatewayError::RequestMismatch),
        );
        fixture.assert_unstarted();
        assert_eq!(gateway.audit().len(), 2);
        for (index, entry) in gateway.audit().iter().enumerate() {
            assert_eq!(entry.sequence, index + 1);
            assert_eq!(entry.capability, *fixture.action.invocation().capability());
            assert_eq!(entry.resource, *fixture.action.invocation().resource());
            assert_eq!(
                entry.outcome,
                AuditOutcome::Rejected(GatewayError::RequestMismatch)
            );
        }
        assert!(!format!("{:?}", gateway.audit()).contains("resource_generation"));
    }

    // A legitimate synthetic request still succeeds and stays marked
    // synthetic. The rejection cases did not widen the route set.
    let mut fixture = Fixture::new(request, MAX_PROVIDER_OUTPUT_BYTES, 10);
    let report = fixture
        .invoke(&mut gateway(), request, DispatchControl::default())
        .unwrap();
    let RunOutcome::Succeeded { output } = report.execution.outcome else {
        panic!("expected synthetic response");
    };
    assert!(output.contains(r#""source":"synthetic""#));
    assert!(!output.contains("captured_unix_ms"));
}

//! External routes must not alias PAP's fixed synthetic provider.
//! This is a local negative fixture, not an external Worker wire schema.
use super::*;

const EXTERNAL_REQUEST: &[u8] = br#"{"capability":"external.system.get_metrics","version":1,"resource":"external:system-summary","resource_generation":1,"params":{}}"#;
const PAP_ARGUMENTS: &[u8] = &[2, 2];

fn exact_grant_fixture(
    capability: &str,
    resource: &str,
    arguments: &[u8],
) -> (Fixture, Result<(), AuthorizationError>, AuthorizedContext) {
    let request = CapabilityRequest::SystemMetrics;
    let mut fixture = Fixture::new(request, MAX_PROVIDER_OUTPUT_BYTES, 10);
    if capability != "system.get_metrics" {
        // Only a synthetic descriptor is installed in the test Policy.
        fixture
            .policy
            .register_capability(CapabilityDescriptor {
                id: CapabilityId::new(capability).unwrap(),
                version: CAPABILITY_VERSION,
                kind: CapabilityKind::SyntheticRead,
            })
            .unwrap();
    }
    // A valid, independently authorized synthetic action is not an
    // authorization for the foreign action below.
    let synthetic_context = fixture.context();
    fixture.action = Action::new(
        ActionId::new("external-route-action").unwrap(),
        &fixture.run,
        CapabilityId::new(capability).unwrap(),
        CAPABILITY_VERSION,
        ResourceId::new(resource).unwrap(),
        Arguments::new(arguments.to_vec()).unwrap(),
    )
    .unwrap();
    let invocation = fixture.action.invocation();
    fixture.grant = GrantId::new("external-route-exact-grant").unwrap();
    let granted = fixture.policy.grant(Grant {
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
    });
    let context = if granted.is_ok() {
        fixture.context()
    } else {
        synthetic_context
    };
    (fixture, granted, context)
}

#[test]
fn external_route_and_encoding_do_not_alias_pap_synthetic_provider() {
    let request = CapabilityRequest::SystemMetrics;
    assert_eq!(
        request.canonical_arguments().unwrap().as_bytes(),
        PAP_ARGUMENTS
    );
    for (capability, resource, arguments) in [
        // Exact external route and external resource fixture.
        (
            "external.system.get_metrics",
            "external:system-summary",
            EXTERNAL_REQUEST,
        ),
        // External route using PAP's synthetic canonical arguments.
        (
            "external.system.get_metrics",
            "external:system-summary",
            PAP_ARGUMENTS,
        ),
        // Alias the capability but keep the external resource.
        (
            "system.get_metrics",
            "external:system-summary",
            PAP_ARGUMENTS,
        ),
        // Synthetic scope can be granted, but the external route cannot alias
        // the fixed provider, even with exact foreign request bytes.
        (
            "external.system.get_metrics",
            "synthetic:system",
            EXTERNAL_REQUEST,
        ),
        // Alias both route fields but retain the real request encoding.
        ("system.get_metrics", "synthetic:system", EXTERNAL_REQUEST),
    ] {
        let (mut fixture, granted, context) = exact_grant_fixture(capability, resource, arguments);
        // The real local resource is forbidden by Policy itself. For
        // allowed synthetic resources, exact grants still cannot alias
        // a different provider or request encoding at the Gateway.
        if resource == "external:system-summary" {
            assert_eq!(granted, Err(AuthorizationError::ScopeMismatch));
            assert!(fixture
                .policy
                .authorize(
                    &fixture.grant,
                    fixture.action.invocation(),
                    0,
                    AdmissionSnapshot::default()
                )
                .is_err());
        } else {
            assert_eq!(granted, Ok(()));
        }
        let mut gateway = gateway();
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

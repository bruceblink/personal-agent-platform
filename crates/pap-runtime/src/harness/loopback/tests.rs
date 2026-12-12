use super::*;
fn attr(out: &mut Vec<u8>, kind: u16, value: &[u8]) {
    out.extend_from_slice(&((4 + value.len()) as u16).to_ne_bytes());
    out.extend_from_slice(&kind.to_ne_bytes());
    out.extend_from_slice(value);
    out.resize(aligned(out.len()).unwrap(), 0);
}
fn fixture_link() -> Vec<u8> {
    let mut b = vec![0; 16];
    b[2..4].copy_from_slice(&772u16.to_ne_bytes());
    b[4..8].copy_from_slice(&1u32.to_ne_bytes());
    b[8..12].copy_from_slice(&9u32.to_ne_bytes());
    attr(&mut b, 3, b"lo\0");
    b
}
fn fixture_addr(v6: bool) -> Vec<u8> {
    let mut b = vec![if v6 { 10 } else { 2 }, if v6 { 128 } else { 8 }, 128, 254];
    b.extend_from_slice(&1u32.to_ne_bytes());
    if v6 {
        attr(&mut b, 1, &V6);
    } else {
        attr(&mut b, 1, &V4);
        attr(&mut b, 2, &V4);
    }
    b
}
fn fixture_route() -> Vec<u8> {
    let mut b = vec![2, 32, 0, 0, 255, 2, 254, 2, 0, 0, 0, 0];
    attr(&mut b, 15, &255u32.to_ne_bytes());
    attr(&mut b, 1, &V4);
    attr(&mut b, 7, &V4);
    attr(&mut b, 4, &1u32.to_ne_bytes());
    b
}
fn nl(kind: u16, flags: u16, port: u32, seq: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&((HEADER + body.len()) as u32).to_ne_bytes());
    b.extend_from_slice(&kind.to_ne_bytes());
    b.extend_from_slice(&flags.to_ne_bytes());
    b.extend_from_slice(&seq.to_ne_bytes());
    b.extend_from_slice(&port.to_ne_bytes());
    b.extend_from_slice(body);
    b.resize(aligned(b.len()).unwrap(), 0);
    b
}
fn parser() -> Multipart {
    Multipart {
        port: 12,
        kind: 16,
        count: 0,
        total: 0,
        done: false,
    }
}
#[test]
fn multipart_completion_and_exact_kernel_identity() {
    let mut p = parser();
    let mut b = nl(16, 2, 12, 1, &fixture_link());
    b.extend(nl(3, 2, 12, 1, &[0; 4]));
    assert_eq!(
        p.accept(&b, |body| {
            assert_eq!(link(body), Ok(1));
            Ok(())
        }),
        Ok(())
    );
    assert!(p.done);
    assert_eq!(p.accept(&b, |_| Ok(())), Err(LoopbackError::InvalidMessage));
}
#[test]
fn rejects_interrupted_wrong_identity_and_bad_terminal() {
    for b in [
        nl(16, 18, 12, 1, &fixture_link()),
        nl(16, 2, 13, 1, &fixture_link()),
        nl(16, 2, 12, 2, &fixture_link()),
        nl(3, 2, 12, 1, &[1; 4]),
        nl(2, 2, 12, 1, &[0; 4]),
    ] {
        assert!(parser().accept(&b, |_| Ok(())).is_err());
    }
}
#[test]
fn rejects_short_records_truncated_attributes_and_budget_excess() {
    assert!(parser().accept(&[0; 15], |_| Ok(())).is_err());
    let mut bad = fixture_link();
    bad.truncate(bad.len() - 1);
    assert!(link(&bad).is_err());
    let mut p = parser();
    p.total = MAX_TOTAL;
    assert_eq!(
        p.accept(&nl(16, 2, 12, 1, &fixture_link()), |_| Ok(())),
        Err(LoopbackError::BudgetExceeded)
    );
}
#[test]
fn actual_loopback_type_and_up_flag_required() {
    let mut b = fixture_link();
    assert_eq!(link(&b), Ok(1));
    b[2..4].copy_from_slice(&1u16.to_ne_bytes());
    assert_eq!(link(&b), Err(LoopbackError::UnexpectedInterface));
    let mut b = fixture_link();
    b[8..12].copy_from_slice(&8u32.to_ne_bytes());
    assert_eq!(link(&b), Err(LoopbackError::UnexpectedInterface));
    let mut b = fixture_link();
    attr(&mut b, 10, &2u32.to_ne_bytes());
    assert_eq!(link(&b), Err(LoopbackError::UnexpectedInterface));
}
#[test]
fn only_canonical_loopback_addresses() {
    assert_eq!(address(&fixture_addr(false), 1), Ok(false));
    assert_eq!(address(&fixture_addr(true), 1), Ok(true));
    assert_eq!(
        address(&fixture_addr(false), 2),
        Err(LoopbackError::UnexpectedAddress)
    );
    let mut b = fixture_addr(false);
    b[1] = 24;
    assert_eq!(address(&b, 1), Err(LoopbackError::UnexpectedAddress));
    let mut b = fixture_addr(false);
    b[12] = 10;
    assert_eq!(address(&b, 1), Err(LoopbackError::UnexpectedAddress));
}
#[test]
fn rejects_default_gateway_other_tables_and_nexthop_metadata() {
    assert_eq!(route(&fixture_route(), 1), Ok(1));
    let mut b = fixture_route();
    b[1] = 0;
    assert_eq!(route(&b, 1), Err(LoopbackError::UnexpectedRoute));
    let mut b = fixture_route();
    b[4] = 254;
    assert_eq!(route(&b, 1), Err(LoopbackError::UnexpectedRoute));
    let mut b = fixture_route();
    attr(&mut b, 5, &[127, 0, 0, 1]);
    assert_eq!(route(&b, 1), Err(LoopbackError::UnexpectedRoute));
    let mut b = fixture_route();
    attr(&mut b, 30, &2u32.to_ne_bytes());
    assert_eq!(route(&b, 1), Err(LoopbackError::UnexpectedRoute));
}

fn fixture_rule(family: u8, table: u8) -> Vec<u8> {
    let mut b = vec![family, 0, 0, 0, table, 0, 0, 1, 0, 0, 0, 0];
    attr(&mut b, 15, &u32::from(table).to_ne_bytes());
    attr(&mut b, 14, &u32::MAX.to_ne_bytes());
    attr(&mut b, 21, &[2]);
    if table != 255 {
        let priority: u32 = if table == 254 { 32766 } else { 32767 };
        attr(&mut b, 6, &priority.to_ne_bytes());
    }
    b
}
#[test]
fn default_unicast_rules_for_each_family_are_exact() {
    for (family, table, slot) in [
        (2, 255, 0),
        (2, 254, 1),
        (2, 253, 2),
        (10, 255, 0),
        (10, 254, 1),
    ] {
        assert_eq!(rule(&fixture_rule(family, table), family), Ok(slot));
    }
    assert_eq!(
        rule(&fixture_rule(10, 253), 10),
        Err(LoopbackError::UnexpectedRule)
    );
    assert_eq!(
        rule(&fixture_rule(2, 255), 10),
        Err(LoopbackError::UnexpectedRule)
    );
}
#[test]
fn policy_rule_selectors_suppressors_and_actions_are_rejected() {
    for (kind, value) in [(10, 1u32), (16, 1), (17, 1), (19, 1), (20, 1)] {
        let mut b = fixture_rule(2, 255);
        attr(&mut b, kind, &value.to_ne_bytes());
        assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    }
    let mut b = fixture_rule(2, 255);
    b[7] = 8;
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    let mut b = fixture_rule(2, 255);
    b[2] = 8;
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    let mut b = fixture_rule(2, 255);
    b[8] = 2;
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    let mut b = fixture_rule(2, 255);
    b[24..28].copy_from_slice(&0u32.to_ne_bytes());
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
}
#[test]
fn noncanonical_rule_table_priority_and_duplicate_attrs_fail() {
    let mut b = fixture_rule(2, 123);
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    b = fixture_rule(2, 255);
    attr(&mut b, 6, &10u32.to_ne_bytes());
    assert_eq!(rule(&b, 2), Err(LoopbackError::UnexpectedRule));
    b = fixture_rule(2, 255);
    attr(&mut b, 15, &255u32.to_ne_bytes());
    assert_eq!(rule(&b, 2), Err(LoopbackError::InvalidMessage));
    b = fixture_rule(2, 255);
    b.truncate(b.len() - 1);
    assert!(rule(&b, 2).is_err());
}
#[test]
fn complete_default_rule_sets_required_even_with_no_ipv6_address() {
    assert_eq!(
        verify_rule_sets([true; 3], [true, true, false], true),
        Ok(())
    );
    assert_eq!(verify_rule_sets([true; 3], [false; 3], false), Ok(()));
    assert_eq!(
        verify_rule_sets([true; 3], [true, true, false], false),
        Ok(())
    );
    for (v4, v6, ipv6) in [
        ([true, false, true], [true, true, false], true),
        ([true; 3], [true, false, false], false),
        ([true; 3], [false; 3], true),
        ([true; 3], [true; 3], true),
    ] {
        assert_eq!(
            verify_rule_sets(v4, v6, ipv6),
            Err(LoopbackError::UnexpectedRule)
        );
    }
}

#[test]
fn ipv6_manual_main_table_route_is_not_the_canonical_local_route() {
    // Actual private namespace fixture: re-adding ::1 may create an
    // additional main-table unicast route with metric 256. Neither the
    // loopback device nor the destination alone makes that route valid.
    let mut local = vec![10, 128, 0, 0, 255, 2, 0, 2, 0, 0, 0, 0];
    attr(&mut local, 15, &255u32.to_ne_bytes());
    attr(&mut local, 1, &V6);
    attr(&mut local, 6, &0u32.to_ne_bytes());
    attr(&mut local, 4, &1u32.to_ne_bytes());
    attr(&mut local, 12, &[0; 32]);
    attr(&mut local, 20, &[0]);
    assert_eq!(route(&local, 1), Ok(3));
    let mut additional = vec![10, 128, 0, 0, 254, 2, 0, 1, 0, 0, 0, 0];
    attr(&mut additional, 15, &254u32.to_ne_bytes());
    attr(&mut additional, 1, &V6);
    attr(&mut additional, 6, &256u32.to_ne_bytes());
    attr(&mut additional, 4, &1u32.to_ne_bytes());
    attr(&mut additional, 12, &[0; 32]);
    attr(&mut additional, 20, &[0]);
    assert_eq!(route(&additional, 1), Err(LoopbackError::UnexpectedRoute));
}

#[test]
fn expired_dump_and_terminal_trailing_data_are_rejected() {
    assert_eq!(
        dump(Dump::Links, Instant::now(), |_| Ok(())),
        Err(LoopbackError::BudgetExceeded)
    );
    let mut terminal = nl(3, 2, 12, 1, &[0; 4]);
    terminal.extend(nl(16, 2, 12, 1, &fixture_link()));
    assert_eq!(
        parser().accept(&terminal, |_| Ok(())),
        Err(LoopbackError::InterruptedDump)
    );
    let mut p = parser();
    p.count = MAX_MESSAGES;
    assert_eq!(
        p.accept(&nl(16, 2, 12, 1, &fixture_link()), |_| Ok(())),
        Err(LoopbackError::BudgetExceeded)
    );
}

#[test]
fn explicit_ipv6_multicast_route_is_not_part_of_loopback_profile() {
    // Actual injected Linux RTN_MULTICAST route: ff00::/8 in local
    // table, dev lo, proto kernel, metric 256. The protocol label is
    // not provenance; the fixed loopback profile must reject this.
    let mut multicast = vec![10, 8, 0, 0, 255, 2, 0, 5, 0, 0, 0, 0];
    let mut dst = [0u8; 16];
    dst[0] = 0xff;
    attr(&mut multicast, 15, &255u32.to_ne_bytes());
    attr(&mut multicast, 1, &dst);
    attr(&mut multicast, 6, &256u32.to_ne_bytes());
    attr(&mut multicast, 4, &1u32.to_ne_bytes());
    attr(&mut multicast, 12, &[0; 32]);
    attr(&mut multicast, 20, &[0]);
    assert_eq!(route(&multicast, 1), Err(LoopbackError::UnexpectedRoute));
}

use super::*;

fn frame(line: &str) -> IncomingFrame {
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    let frames = decoder.feed(format!("{line}\n").as_bytes()).unwrap();
    decoder.finish().unwrap();
    assert_eq!(frames.len(), 1);
    frames.into_iter().next().unwrap()
}

fn wire(bytes: &[u8]) -> Value {
    assert_eq!(bytes.last(), Some(&b'\n'));
    let value: Value = serde_json::from_slice(bytes).unwrap();
    assert!(value.get("jsonrpc").is_none());
    value
}

fn ready_handshake(output_limit: usize) -> CodexHandshake {
    let mut h = CodexHandshake::new(output_limit).unwrap();
    let initialize = wire(&h.initialize().unwrap());
    assert_eq!(initialize["id"], 1);
    assert_eq!(initialize["method"], "initialize");
    assert_eq!(
        initialize["params"]["capabilities"]["experimentalApi"],
        false
    );
    assert_eq!(
        initialize["params"]["capabilities"]["explicitGatewayOauth"],
        true
    );
    assert!(h
        .accept_reply(&frame(r#"{"id":1,"result":{"userAgent":"codex"}} "#))
        .unwrap()
        .is_none());
    assert_eq!(
        wire(&h.initialized().unwrap()),
        json!({"method":"initialized"})
    );
    let start = wire(&h.start_thread().unwrap());
    assert_eq!(start["id"], 2);
    assert_eq!(start["method"], "thread/start");
    assert_eq!(start["params"]["sandbox"], "read-only");
    assert_eq!(start["params"]["modelProvider"], "pap_fixture");
    assert_eq!(start["params"]["ephemeral"], true);
    h
}

const THREAD_REPLY: &str = r#"{"id":2,"result":{"thread":{"id":"thread-1"},"sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user","modelProvider":"pap_fixture"}}"#;

fn bound_turn(output_limit: usize) -> TurnObserver {
    let mut h = ready_handshake(output_limit);
    assert!(h.accept_reply(&frame(THREAD_REPLY)).unwrap().is_none());
    assert_eq!(h.stage(), HandshakeStage::ThreadReady);
    let start = wire(&h.start_turn(Scenario::Stream).unwrap());
    assert_eq!(start["id"], 3);
    assert_eq!(start["params"]["threadId"], "thread-1");
    assert_eq!(
        start["params"]["sandboxPolicy"],
        json!({"type":"readOnly","networkAccess":false})
    );
    assert_eq!(start["params"]["approvalPolicy"], "on-request");
    assert_eq!(
        start["params"]["input"][0]["text"],
        Scenario::Stream.prompt()
    );
    let turn = h
        .accept_reply(&frame(r#"{"id":3,"result":{"turn":{"id":"turn-1"}}}"#))
        .unwrap()
        .unwrap();
    assert_eq!(h.stage(), HandshakeStage::Bound);
    assert_eq!(turn.thread_id(), "thread-1");
    assert_eq!(turn.turn_id(), "turn-1");
    assert!(matches!(
        h.start_turn(Scenario::Stream),
        Err(ProtocolError::WrongState)
    ));
    turn
}

fn delta(text: &str) -> IncomingFrame {
    frame(&json!({"method":"item/agentMessage/delta","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"item-1","delta":text}}).to_string())
}
fn terminal(status: &str) -> IncomingFrame {
    frame(&json!({"method":"turn/completed","params":{"threadId":"thread-1","turn":{"id":"turn-1","status":status}}}).to_string())
}
fn approval(id: Value) -> IncomingFrame {
    frame(&json!({"id":id,"method":"item/commandExecution/requestApproval","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"item-1"}}).to_string())
}

#[test]
fn fragmented_utf8_and_coalesced_frames_preserve_order() {
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    let line = "{\"method\":\"item/agentMessage/delta\",\"params\":{\"delta\":\"你好\"}}\n";
    let b = line.as_bytes();
    let split = b.iter().position(|x| *x >= 128).unwrap() + 1;
    assert!(decoder.feed(&b[..split]).unwrap().is_empty());
    let mut rest = b[split..].to_vec();
    rest.extend_from_slice(
        b"{\"id\":7,\"result\":{}}\r\n{\"id\":\"approve\",\"method\":\"approval\",\"params\":{}}\n",
    );
    let result = decoder.feed(&rest).unwrap();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].kind(), FrameKind::Notification);
    assert_eq!(result[0].method(), Some("item/agentMessage/delta"));
    assert_eq!(result[1].kind(), FrameKind::Reply);
    assert_eq!(result[2].kind(), FrameKind::ServerRequest);
    decoder.finish().unwrap();
    assert!(matches!(decoder.feed(b""), Err(ProtocolError::Closed)));
}

#[test]
fn exact_frame_limit_and_stream_limit_include_their_documented_bytes() {
    let line = b"{\"id\":1,\"result\":{}}";
    let mut decoder = JsonlDecoder::new(DecodeLimits {
        frame_bytes: line.len(),
        stream_bytes: line.len() + 1,
        frames: 1,
    })
    .unwrap();
    assert!(decoder.feed(line).unwrap().is_empty());
    assert_eq!(decoder.feed(b"\n").unwrap().len(), 1);
    assert!(matches!(
        decoder.feed(b"x"),
        Err(ProtocolError::StreamTooLarge)
    ));
    assert!(matches!(decoder.finish(), Err(ProtocolError::Closed)));
    let mut decoder = JsonlDecoder::new(DecodeLimits {
        frame_bytes: line.len() - 1,
        stream_bytes: line.len() + 1,
        frames: 1,
    })
    .unwrap();
    assert!(matches!(
        decoder.feed(line),
        Err(ProtocolError::FrameTooLarge)
    ));
    assert!(matches!(decoder.feed(b"\n"), Err(ProtocolError::Closed)));
}

#[test]
fn frame_count_limit_and_eof_are_fail_closed() {
    let mut decoder = JsonlDecoder::new(DecodeLimits {
        frames: 1,
        ..DecodeLimits::default()
    })
    .unwrap();
    let line = b"{\"id\":1,\"result\":{}}\n";
    assert_eq!(decoder.feed(line).unwrap().len(), 1);
    assert!(matches!(
        decoder.feed(line),
        Err(ProtocolError::TooManyFrames)
    ));
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    assert!(decoder.feed(&line[..line.len() - 1]).unwrap().is_empty());
    assert_eq!(decoder.finish(), Err(ProtocolError::TruncatedFrame));
    assert_eq!(decoder.finish(), Err(ProtocolError::Closed));
    assert!(matches!(
        JsonlDecoder::new(DecodeLimits {
            frame_bytes: MAX_FRAME_BYTES + 1,
            ..DecodeLimits::default()
        }),
        Err(ProtocolError::InvalidLimits)
    ));
}

#[test]
fn duplicate_member_names_rejected_even_in_nested_security_fields() {
    for line in [
        r#"{"id":1,"id":2,"result":{}}"#,
        r#"{"id":1,"result":{"sandbox":{"networkAccess":true,"networkAccess":false}}}"#,
        r#"{"method":"turn/completed","params":{"turn":{"id":"other","\u0069d":"turn-1"}}}"#,
        r#"{"method":"notice","params":{"items":[{"name":1,"name":2}]}}"#,
    ] {
        let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
        assert!(matches!(
            decoder.feed(format!("{line}\n").as_bytes()),
            Err(ProtocolError::MalformedJson)
        ));
        assert!(matches!(decoder.feed(b""), Err(ProtocolError::Closed)));
    }
}

#[test]
fn malformed_or_ambiguous_envelopes_reject() {
    for line in [
        r#"[]"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
        r#"{"id":1,"method":"call","result":{}}"#,
        r#"{"id":null,"result":{}}"#,
        r#"{"id":1.5,"result":{}}"#,
        r#"{"id":1,"result":{},"error":{"code":1,"message":"bad"}}"#,
        r#"{"method":"notice","params":1}"#,
        r#"{"id":1,"error":{"code":1}}"#,
        r#"{"method":"notice","extra":true}"#,
    ] {
        let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
        assert!(
            matches!(
                decoder.feed(format!("{line}\n").as_bytes()),
                Err(ProtocolError::InvalidEnvelope)
            ),
            "{line}"
        );
    }
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    assert!(matches!(
        decoder.feed(b"\xff\n"),
        Err(ProtocolError::MalformedJson)
    ));
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    assert!(matches!(
        decoder.feed(b"\n"),
        Err(ProtocolError::MalformedJson)
    ));
}

#[test]
fn server_notifications_accept_only_optional_emitted_time_metadata() {
    let warning = frame(
        r#"{"method":"configWarning","params":{"summary":"sandbox warning","details":null},"emittedAtMs":1798097131761}"#,
    );
    assert_eq!(warning.kind(), FrameKind::Notification);
    assert_eq!(warning.method(), Some("configWarning"));
    assert_eq!(
        warning.notification_params().unwrap()["summary"],
        "sandbox warning"
    );

    for line in [
        r#"{"method":"configWarning","params":{"summary":"warning"},"emittedAtMs":-1}"#,
        r#"{"method":"configWarning","params":{"summary":"warning"},"emittedAtMs":"now"}"#,
        r#"{"id":1,"method":"request","params":{},"emittedAtMs":1}"#,
        r#"{"id":1,"result":{},"emittedAtMs":1}"#,
    ] {
        let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
        assert!(matches!(
            decoder.feed(format!("{line}\n").as_bytes()),
            Err(ProtocolError::InvalidEnvelope)
        ));
    }
}

#[cfg(feature = "trusted-app-server-probe")]
#[test]
fn trusted_probe_invalid_frame_preview_is_bounded_and_preserved() {
    let raw = format!(
        r#"{{"method":"notice","params":1,"padding":"{}"}}"#,
        "x".repeat(2048)
    );
    let input = format!("{raw}\n");
    let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
    assert!(matches!(
        decoder.feed(input.as_bytes()),
        Err(ProtocolError::InvalidEnvelope)
    ));
    let preview = decoder.trusted_probe_invalid_frame_preview().unwrap();
    assert_eq!(preview.len(), 512);
    assert_eq!(preview, &raw.as_bytes()[..512]);
}

#[test]
fn handshake_requires_order_and_exact_reply_id() {
    let mut h = CodexHandshake::new(100).unwrap();
    assert_eq!(h.initialized(), Err(ProtocolError::WrongState));
    assert_eq!(h.start_thread(), Err(ProtocolError::WrongState));
    h.initialize().unwrap();
    assert_eq!(h.initialize(), Err(ProtocolError::WrongState));
    assert!(matches!(
        h.accept_reply(&frame(r#"{"id":"1","result":{}}"#)),
        Err(ProtocolError::WrongReply)
    ));
    assert_eq!(h.stage(), HandshakeStage::Failed);
    assert_eq!(h.initialized(), Err(ProtocolError::WrongState));
}

#[test]
fn remote_error_is_not_success_and_raw_diagnostic_is_not_retained() {
    let mut h = CodexHandshake::new(0).unwrap();
    h.initialize().unwrap();
    assert!(matches!(
        h.accept_reply(&frame(
            r#"{"id":1,"error":{"code":-32600,"message":"remote diagnostic"}}"#
        )),
        Err(ProtocolError::RemoteError(-32600))
    ));
    assert_eq!(h.stage(), HandshakeStage::Failed);
}

#[test]
fn thread_response_must_confirm_the_fixed_policy() {
    for (field, value) in [
        ("sandbox", json!({"type":"readOnly","networkAccess":true})),
        ("sandbox", json!({"type":"readOnly"})),
        (
            "sandbox",
            json!({"type":"workspaceWrite","networkAccess":false}),
        ),
        ("approvalPolicy", json!("never")),
        ("approvalsReviewer", json!("other")),
        ("modelProvider", json!("external")),
    ] {
        let mut h = ready_handshake(100);
        let mut result: Value = serde_json::from_str(THREAD_REPLY).unwrap();
        result["result"][field] = value;
        assert!(matches!(
            h.accept_reply(&frame(&result.to_string())),
            Err(ProtocolError::PolicyMismatch)
        ));
        assert_eq!(h.stage(), HandshakeStage::Failed);
        assert_eq!(
            h.start_turn(Scenario::Stream),
            Err(ProtocolError::WrongState)
        );
    }
}

#[test]
fn ids_and_outbound_configuration_are_bounded() {
    let mut h = ready_handshake(100);
    let mut result: Value = serde_json::from_str(THREAD_REPLY).unwrap();
    result["result"]["thread"]["id"] = json!("x".repeat(129));
    assert!(matches!(
        h.accept_reply(&frame(&result.to_string())),
        Err(ProtocolError::InvalidIdentifier)
    ));
    assert!(matches!(
        CodexHandshake::new(MAX_TURN_OUTPUT_BYTES + 1),
        Err(ProtocolError::InvalidLimits)
    ));
    assert_eq!(PINNED_CODEX_VERSION, "0.167.0");
    assert_eq!(PINNED_LINUX_ARCHIVE_SHA256.len(), 64);
}

#[test]
fn correlated_stream_and_terminal_remain_protocol_observations() {
    let mut t = bound_turn(64);
    assert_eq!(t.observe(&delta("PAP ")), Ok(Observation::Delta));
    assert_eq!(
        t.observe(&delta("synthetic stream.")),
        Ok(Observation::Delta)
    );
    assert_eq!(t.observed_text(), Some("PAP synthetic stream."));
    assert_eq!(t.terminal(), None);
    assert_eq!(
        t.observe(&terminal("completed")),
        Ok(Observation::Terminal(TurnTerminal::Completed))
    );
    assert_eq!(t.terminal(), Some(TurnTerminal::Completed));
    assert!(!t.interrupt_acknowledged());
    assert_eq!(t.interrupt(), Err(ProtocolError::WrongState));
}

#[test]
fn output_limit_counts_utf8_without_truncating_into_success() {
    let mut t = bound_turn(3);
    assert_eq!(t.observe(&delta("你")), Ok(Observation::Delta));
    assert_eq!(t.observed_text(), Some("你"));
    assert_eq!(
        t.observe(&delta("x")),
        Err(ProtocolError::OutputLimitExceeded)
    );
    assert_eq!(t.observed_text(), None);
    assert_eq!(t.terminal(), None);
    assert_eq!(
        t.observe(&terminal("completed")),
        Err(ProtocolError::Closed)
    );
}

#[test]
fn foreign_turn_and_late_delta_reject() {
    let mut t = bound_turn(100);
    let foreign = frame(
        r#"{"method":"item/agentMessage/delta","params":{"threadId":"thread-1","turnId":"wrong-turn","itemId":"item-1","delta":"bad"}}"#,
    );
    assert_eq!(t.observe(&foreign), Err(ProtocolError::CorrelationMismatch));
    assert_eq!(t.observed_text(), None);
    let mut t = bound_turn(100);
    t.observe(&terminal("completed")).unwrap();
    assert_eq!(t.observe(&delta("late")), Err(ProtocolError::LateEvent));
    assert_eq!(t.terminal(), None);
    let mut t = bound_turn(100);
    assert_eq!(
        t.observe(&terminal("inProgress")),
        Err(ProtocolError::UnknownTerminal)
    );
}

#[test]
fn interrupt_ack_is_independent_of_terminal_and_either_order_is_supported() {
    for terminal_first in [false, true] {
        let mut t = bound_turn(100);
        let value = wire(&t.interrupt().unwrap());
        assert_eq!(
            value,
            json!({"id":4,"method":"turn/interrupt","params":{"threadId":"thread-1","turnId":"turn-1"}})
        );
        assert_eq!(t.interrupt(), Err(ProtocolError::WrongState));
        if terminal_first {
            assert_eq!(
                t.observe(&terminal("interrupted")),
                Ok(Observation::Terminal(TurnTerminal::Interrupted))
            );
        }
        let ack = frame(r#"{"id":4,"result":{}}"#);
        assert_eq!(t.observe(&ack), Ok(Observation::InterruptAcknowledged));
        assert!(t.interrupt_acknowledged());
        if !terminal_first {
            assert_eq!(t.terminal(), None);
            assert_eq!(
                t.observe(&terminal("interrupted")),
                Ok(Observation::Terminal(TurnTerminal::Interrupted))
            );
        }
        assert_eq!(t.terminal(), Some(TurnTerminal::Interrupted));
    }
}

#[test]
fn wrong_interrupt_reply_and_completion_race_are_not_rewritten() {
    let mut t = bound_turn(100);
    t.interrupt().unwrap();
    assert_eq!(
        t.observe(&frame(r#"{"id":99,"result":{}}"#)),
        Err(ProtocolError::WrongReply)
    );
    assert!(!t.interrupt_acknowledged());
    let mut t = bound_turn(100);
    t.interrupt().unwrap();
    t.observe(&terminal("completed")).unwrap();
    t.observe(&frame(r#"{"id":4,"result":{}}"#)).unwrap();
    assert_eq!(t.terminal(), Some(TurnTerminal::Completed));
}

#[test]
fn only_correlated_approval_decline_is_encodable() {
    let mut t = bound_turn(100);
    for id in [json!(9), json!("approval-9")] {
        let Observation::Decline(bytes) = t.observe(&approval(id.clone())).unwrap() else {
            panic!("expected decline");
        };
        assert_eq!(
            wire(&bytes),
            json!({"id":id,"result":{"decision":"decline"}})
        );
    }
    assert_eq!(
        t.observe(&approval(json!(9))),
        Err(ProtocolError::DuplicateApproval)
    );
    let mut t = bound_turn(100);
    let wrong = frame(
        r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"threadId":"thread-other","turnId":"turn-1","itemId":"item-1"}}"#,
    );
    assert_eq!(t.observe(&wrong), Err(ProtocolError::CorrelationMismatch));
    let mut t = bound_turn(100);
    let unknown = frame(
        r#"{"id":1,"method":"item/fileChange/requestApproval","params":{"threadId":"thread-1","turnId":"turn-1","itemId":"item-1"}}"#,
    );
    assert_eq!(
        t.observe(&unknown),
        Err(ProtocolError::UnsupportedServerRequest)
    );
}

#[test]
fn approval_ledger_is_bounded_and_late_requests_are_not_answered() {
    let mut t = bound_turn(100);
    for i in 0..MAX_APPROVALS {
        assert!(matches!(
            t.observe(&approval(json!(i))),
            Ok(Observation::Decline(_))
        ));
    }
    assert_eq!(
        t.observe(&approval(json!(MAX_APPROVALS))),
        Err(ProtocolError::ApprovalLimitExceeded)
    );
    let mut t = bound_turn(100);
    t.observe(&terminal("failed")).unwrap();
    assert_eq!(
        t.observe(&approval(json!(1))),
        Err(ProtocolError::LateEvent)
    );
}

#[test]
fn unrelated_notifications_are_not_permission_or_result_evidence() {
    let mut t = bound_turn(100);
    let notice = frame(
        r#"{"method":"item/started","params":{"threadId":"thread-1","turnId":"turn-1","item":{"type":"commandExecution","id":"cmd"}}}"#,
    );
    assert_eq!(t.observe(&notice), Ok(Observation::UntrackedNotification));
    assert_eq!(t.terminal(), None);
    assert_eq!(t.observed_text(), Some(""));
    assert!(!t.interrupt_acknowledged());
}

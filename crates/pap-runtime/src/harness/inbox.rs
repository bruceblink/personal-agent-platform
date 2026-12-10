//! S4-B infrastructure: bounded buffering while a turn start reply is pending.
//!
//! This component never launches a process or writes to stdio. The caller must
//! have sent the fixed turn request, maintain one session-wide JsonlDecoder,
//! enforce its own I/O deadline, and classify/replay the queued frames in order.
//! A bound protocol turn is not execution authorization or reclamation proof.
use super::{
    CodexHandshake, FrameKind, HandshakeStage, IncomingFrame, ProtocolError, TurnObserver,
};
use std::time::{Duration, Instant};

pub const MAX_EARLY_FRAMES: usize = 128;
pub const MAX_EARLY_WIRE_BYTES: usize = 1024 * 1024;
pub const MAX_BIND_WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InboxError {
    InvalidLimits,
    WrongStage,
    Closed,
    DeadlineExceeded,
    TooManyPendingFrames,
    PendingBytesExceeded,
    Protocol(ProtocolError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InboxLimits {
    pub frames: usize,
    pub wire_bytes: usize,
    pub wait: Duration,
}

impl Default for InboxLimits {
    fn default() -> Self {
        Self {
            frames: MAX_EARLY_FRAMES,
            wire_bytes: MAX_EARLY_WIRE_BYTES,
            wait: MAX_BIND_WAIT,
        }
    }
}

/// Contains only a correlated protocol observer and untrusted early frames.
/// No business status, authorization, or resource evidence is constructed.
pub struct BoundTurn {
    observer: TurnObserver,
    early: Vec<IncomingFrame>,
}

impl BoundTurn {
    /// The next driver must classify/replay every pending frame before exposing
    /// observations or dispatching later frames. This is not a result API.
    pub fn into_parts(self) -> (TurnObserver, Vec<IncomingFrame>) {
        (self.observer, self.early)
    }
}

/// Consumes a handshake already awaiting the fixed turn/start reply.
/// One-shot: error, timeout, or successful bind permanently closes the inbox.
/// Raw byte and frame count limits are independent of the decoder's limits;
/// wire bytes do not represent the allocator's exact memory consumption.
pub struct EarlyTurnInbox {
    handshake: Option<CodexHandshake>,
    early: Vec<IncomingFrame>,
    used: usize,
    limits: InboxLimits,
    deadline: Instant,
}

impl EarlyTurnInbox {
    pub fn new(handshake: CodexHandshake, limits: InboxLimits) -> Result<Self, InboxError> {
        Self::new_at(handshake, limits, Instant::now())
    }

    fn new_at(
        handshake: CodexHandshake,
        limits: InboxLimits,
        now: Instant,
    ) -> Result<Self, InboxError> {
        if handshake.stage() != HandshakeStage::AwaitTurn {
            return Err(InboxError::WrongStage);
        }
        if !(1..=MAX_EARLY_FRAMES).contains(&limits.frames)
            || !(1..=MAX_EARLY_WIRE_BYTES).contains(&limits.wire_bytes)
            || limits.wait.is_zero()
            || limits.wait > MAX_BIND_WAIT
        {
            return Err(InboxError::InvalidLimits);
        }
        let deadline = now
            .checked_add(limits.wait)
            .ok_or(InboxError::InvalidLimits)?;
        Ok(Self {
            handshake: Some(handshake),
            early: Vec::new(),
            used: 0,
            limits,
            deadline,
        })
    }

    fn close(&mut self) {
        self.handshake = None;
        self.early.clear();
        self.used = 0;
    }

    /// Must be polled by the future transport even when no input arrives.
    /// This is a deadline check, not an interruptible I/O implementation.
    pub fn check_deadline(&mut self) -> Result<(), InboxError> {
        self.check_at(Instant::now())
    }

    fn check_at(&mut self, now: Instant) -> Result<(), InboxError> {
        if self.handshake.is_none() {
            return Err(InboxError::Closed);
        }
        if now >= self.deadline {
            self.close();
            return Err(InboxError::DeadlineExceeded);
        }
        Ok(())
    }

    pub fn accept(&mut self, frame: IncomingFrame) -> Result<Option<BoundTurn>, InboxError> {
        self.accept_at(frame, Instant::now())
    }

    fn accept_at(
        &mut self,
        frame: IncomingFrame,
        now: Instant,
    ) -> Result<Option<BoundTurn>, InboxError> {
        self.check_at(now)?;
        let result = self.accept_inner(frame);
        if result.is_err() {
            self.close();
        }
        result
    }

    fn accept_inner(&mut self, frame: IncomingFrame) -> Result<Option<BoundTurn>, InboxError> {
        match frame.kind() {
            FrameKind::Reply => {
                let mut handshake = self.handshake.take().ok_or(InboxError::Closed)?;
                let observer = handshake
                    .accept_reply(&frame)
                    .map_err(InboxError::Protocol)?
                    .ok_or(InboxError::WrongStage)?;
                let early = std::mem::take(&mut self.early);
                self.used = 0;
                Ok(Some(BoundTurn { observer, early }))
            }
            FrameKind::Notification | FrameKind::ServerRequest => {
                // Never respond to or treat an early notification as authority.
                // The only supported server-request method in S4-A is decline.
                if frame.kind() == FrameKind::ServerRequest
                    && frame.method() != Some("item/commandExecution/requestApproval")
                {
                    return Err(InboxError::Protocol(
                        ProtocolError::UnsupportedServerRequest,
                    ));
                }
                if self.early.len() >= self.limits.frames {
                    return Err(InboxError::TooManyPendingFrames);
                }
                self.used = self
                    .used
                    .checked_add(frame.wire_bytes())
                    .filter(|n| *n <= self.limits.wire_bytes)
                    .ok_or(InboxError::PendingBytesExceeded)?;
                self.early.push(frame);
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{DecodeLimits, JsonlDecoder, Observation, Scenario, TurnTerminal};

    fn parse(s: &str) -> IncomingFrame {
        let mut decoder = JsonlDecoder::new(DecodeLimits::default()).unwrap();
        let mut frames = decoder.feed(s.as_bytes()).unwrap();
        decoder.finish().unwrap();
        assert_eq!(frames.len(), 1);
        frames.remove(0)
    }

    fn awaiting() -> CodexHandshake {
        let mut h = CodexHandshake::new(64).unwrap();
        h.initialize().unwrap();
        h.accept_reply(&parse("{\"id\":1,\"result\":{}}\n"))
            .unwrap();
        h.initialized().unwrap();
        h.start_thread().unwrap();
        h.accept_reply(&parse(concat!(
            r#"{"id":2,"result":{"thread":{"id":"thread"},"sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user","modelProvider":"pap_fixture"}}"#,
            "\n"
        ))).unwrap();
        h.start_turn(Scenario::Stream).unwrap();
        h
    }

    fn bound_reply() -> IncomingFrame {
        parse(concat!(r#"{"id":3,"result":{"turn":{"id":"turn"}}}"#, "\n"))
    }

    fn delta() -> IncomingFrame {
        parse(concat!(
            r#"{"method":"item/agentMessage/delta","params":{"threadId":"thread","turnId":"turn","itemId":"item","delta":"hello"}}"#,
            "\n"
        ))
    }

    fn terminal() -> IncomingFrame {
        parse(concat!(
            r#"{"method":"turn/completed","params":{"threadId":"thread","turn":{"id":"turn","status":"completed"}}}"#,
            "\n"
        ))
    }

    #[test]
    fn binds_only_after_correlated_reply_and_preserves_fifo() {
        let mut inbox = EarlyTurnInbox::new(awaiting(), InboxLimits::default()).unwrap();
        assert!(inbox.accept(delta()).unwrap().is_none());
        assert!(inbox.accept(terminal()).unwrap().is_none());
        let (mut observer, early) = inbox.accept(bound_reply()).unwrap().unwrap().into_parts();
        assert_eq!(early.len(), 2);
        assert_eq!(observer.observed_text(), Some(""));
        assert_eq!(observer.observe(&early[0]).unwrap(), Observation::Delta);
        assert_eq!(
            observer.observe(&early[1]).unwrap(),
            Observation::Terminal(TurnTerminal::Completed)
        );
        assert_eq!(observer.observed_text(), Some("hello"));
        assert!(matches!(inbox.accept(delta()), Err(InboxError::Closed)));
    }

    #[test]
    fn exact_wire_bytes_include_crlf_and_exclude_no_whitespace() {
        let raw = "{\"method\":\"notice\", \"params\":{}}\r\n";
        let frame = parse(raw);
        assert_eq!(frame.wire_bytes(), raw.len());
        let mut inbox = EarlyTurnInbox::new(
            awaiting(),
            InboxLimits {
                wire_bytes: raw.len(),
                ..InboxLimits::default()
            },
        )
        .unwrap();
        assert!(inbox.accept(frame).unwrap().is_none());
        assert!(matches!(
            inbox.accept(delta()),
            Err(InboxError::PendingBytesExceeded)
        ));
        assert!(matches!(
            inbox.accept(bound_reply()),
            Err(InboxError::Closed)
        ));
    }

    #[test]
    fn count_overflow_clears_and_closes() {
        let mut inbox = EarlyTurnInbox::new(
            awaiting(),
            InboxLimits {
                frames: 1,
                ..InboxLimits::default()
            },
        )
        .unwrap();
        assert!(inbox.accept(delta()).unwrap().is_none());
        assert!(matches!(
            inbox.accept(terminal()),
            Err(InboxError::TooManyPendingFrames)
        ));
        assert!(inbox.early.is_empty());
        assert!(matches!(
            inbox.accept(bound_reply()),
            Err(InboxError::Closed)
        ));
    }

    #[test]
    fn wrong_reply_discards_untrusted_frames() {
        let mut inbox = EarlyTurnInbox::new(awaiting(), InboxLimits::default()).unwrap();
        inbox.accept(delta()).unwrap();
        assert!(matches!(
            inbox.accept(parse("{\"id\":99,\"result\":{}}\n")),
            Err(InboxError::Protocol(ProtocolError::WrongReply))
        ));
        assert!(inbox.early.is_empty());
        assert!(matches!(
            inbox.accept(bound_reply()),
            Err(InboxError::Closed)
        ));
    }

    #[test]
    fn early_approval_is_only_replayed_after_binding_and_unknown_request_rejected() {
        let mut inbox = EarlyTurnInbox::new(awaiting(), InboxLimits::default()).unwrap();
        assert!(inbox.accept(parse(concat!(r#"{"id":8,"method":"item/commandExecution/requestApproval","params":{"threadId":"thread","turnId":"turn","itemId":"item"}}"#, "\n"))).unwrap().is_none());
        let (mut observer, early) = inbox.accept(bound_reply()).unwrap().unwrap().into_parts();
        let Observation::Decline(bytes) = observer.observe(&early[0]).unwrap() else {
            panic!("expected decline")
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["result"]["decision"], "decline");
        let mut inbox = EarlyTurnInbox::new(awaiting(), InboxLimits::default()).unwrap();
        assert!(matches!(
            inbox.accept(parse("{\"id\":7,\"method\":\"unknown\",\"params\":{}}\n")),
            Err(InboxError::Protocol(
                ProtocolError::UnsupportedServerRequest
            ))
        ));
        assert!(matches!(
            inbox.accept(bound_reply()),
            Err(InboxError::Closed)
        ));
    }

    #[test]
    fn deadline_expires_at_exact_boundary_even_without_frames() {
        let now = Instant::now();
        let mut inbox = EarlyTurnInbox::new_at(
            awaiting(),
            InboxLimits {
                wait: Duration::from_millis(10),
                ..InboxLimits::default()
            },
            now,
        )
        .unwrap();
        assert!(inbox
            .accept_at(delta(), now + Duration::from_millis(9))
            .unwrap()
            .is_none());
        assert_eq!(
            inbox.check_at(now + Duration::from_millis(10)),
            Err(InboxError::DeadlineExceeded)
        );
        assert!(inbox.early.is_empty());
        assert!(matches!(
            inbox.accept_at(bound_reply(), now + Duration::from_millis(11)),
            Err(InboxError::Closed)
        ));
    }

    #[test]
    fn invalid_limits_and_wrong_stage_rejected() {
        assert!(matches!(
            EarlyTurnInbox::new(CodexHandshake::new(1).unwrap(), InboxLimits::default()),
            Err(InboxError::WrongStage)
        ));
        for limits in [
            InboxLimits {
                frames: 0,
                ..InboxLimits::default()
            },
            InboxLimits {
                frames: MAX_EARLY_FRAMES + 1,
                ..InboxLimits::default()
            },
            InboxLimits {
                wire_bytes: 0,
                ..InboxLimits::default()
            },
            InboxLimits {
                wire_bytes: MAX_EARLY_WIRE_BYTES + 1,
                ..InboxLimits::default()
            },
            InboxLimits {
                wait: Duration::ZERO,
                ..InboxLimits::default()
            },
            InboxLimits {
                wait: MAX_BIND_WAIT + Duration::from_millis(1),
                ..InboxLimits::default()
            },
        ] {
            assert!(matches!(
                EarlyTurnInbox::new(awaiting(), limits),
                Err(InboxError::InvalidLimits)
            ));
        }
    }
}

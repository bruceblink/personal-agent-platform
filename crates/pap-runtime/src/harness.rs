//! S4-A: transport-independent protocol foundation for Codex App Server 0.167.0.
//! The next S4 slice must bind this to a verified, isolated process owner.
//! Protocol acknowledgements and terminal notifications are not OS reclamation
//! evidence. No process launcher, credential access, real model, or tool I/O
//! is present in this module.
#[cfg(target_os = "linux")]
pub mod app_server_launch;
#[cfg(target_os = "linux")]
pub mod child_profile;
#[cfg(target_os = "linux")]
pub mod fd_boundary;
mod framing;
pub mod inbox;
#[cfg(target_os = "linux")]
pub mod loopback;
#[cfg(target_os = "linux")]
pub mod namespace;
#[cfg(target_os = "linux")]
pub mod owned_child;
#[cfg(target_os = "linux")]
pub mod package;
#[cfg(target_os = "linux")]
pub mod root_scope;
#[cfg(target_os = "linux")]
pub mod transport;

use framing::{checked_identifier, Envelope};
pub use framing::{
    DecodeLimits, FrameKind, IncomingFrame, JsonlDecoder, RpcId, MAX_FRAME_BYTES, MAX_STREAM_BYTES,
    MAX_STREAM_FRAMES,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const PINNED_CODEX_VERSION: &str = "0.167.0";
pub const PINNED_LINUX_ARCHIVE_SHA256: &str =
    "3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e";
pub const MAX_TURN_OUTPUT_BYTES: usize = 1024 * 1024;
pub const MAX_APPROVALS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolError {
    InvalidLimits,
    FrameTooLarge,
    StreamTooLarge,
    TooManyFrames,
    MalformedJson,
    InvalidEnvelope,
    InvalidIdentifier,
    TruncatedFrame,
    Closed,
    WrongState,
    UnexpectedFrame,
    WrongReply,
    RemoteError(i64),
    InvalidResponse,
    PolicyMismatch,
    CorrelationMismatch,
    OutputLimitExceeded,
    UnsupportedServerRequest,
    DuplicateApproval,
    ApprovalLimitExceeded,
    LateEvent,
    UnknownTerminal,
    Serialization,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scenario {
    Stream,
    DeniedApproval,
    Cancellation,
}

impl Scenario {
    fn prompt(self) -> &'static str {
        match self {
            Self::Stream => "Emit only the synthetic stream fixture.",
            Self::DeniedApproval => "Exercise only the synthetic denied approval fixture.",
            Self::Cancellation => "Exercise only the synthetic process cancellation fixture.",
        }
    }
}

fn encode(value: Value) -> Result<Vec<u8>, ProtocolError> {
    let mut frame = serde_json::to_vec(&value).map_err(|_| ProtocolError::Serialization)?;
    if frame.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge);
    }
    frame.push(b'\n');
    Ok(frame)
}

fn request(id: i64, method: &str, params: Value) -> Result<Vec<u8>, ProtocolError> {
    encode(json!({ "id": id, "method": method, "params": params }))
}

fn reply(frame: &IncomingFrame, expected: i64) -> Result<&Value, ProtocolError> {
    let Envelope::Reply { id, result } = &frame.0 else {
        return Err(ProtocolError::UnexpectedFrame);
    };
    if *id != RpcId::Number(expected) {
        return Err(ProtocolError::WrongReply);
    }
    result
        .as_ref()
        .map_err(|code| ProtocolError::RemoteError(*code))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandshakeStage {
    New,
    AwaitInitialize,
    SendInitialized,
    Ready,
    AwaitThread,
    ThreadReady,
    AwaitTurn,
    Bound,
    Failed,
}

/// Exactly one synthetic thread and turn per owned App Server session. Only
/// the fixed request surface is available. A future transport owner must route
/// asynchronous notifications separately (including those before a reply),
/// enforce real deadlines, verify the binary/isolation, and close/reap it.
pub struct CodexHandshake {
    stage: HandshakeStage,
    thread: Option<String>,
    output_limit: usize,
}

impl CodexHandshake {
    pub fn new(output_limit: usize) -> Result<Self, ProtocolError> {
        if output_limit > MAX_TURN_OUTPUT_BYTES {
            return Err(ProtocolError::InvalidLimits);
        }
        Ok(Self {
            stage: HandshakeStage::New,
            thread: None,
            output_limit,
        })
    }

    pub fn stage(&self) -> HandshakeStage {
        self.stage
    }

    pub fn initialize(&mut self) -> Result<Vec<u8>, ProtocolError> {
        if self.stage != HandshakeStage::New {
            return Err(ProtocolError::WrongState);
        }
        let bytes = request(
            1,
            "initialize",
            json!({
                "clientInfo": {"name":"pap_harness","version":"0.1.0"},
                "capabilities":{"experimentalApi":false,"explicitGatewayOauth":true}
            }),
        )?;
        self.stage = HandshakeStage::AwaitInitialize;
        Ok(bytes)
    }

    pub fn initialized(&mut self) -> Result<Vec<u8>, ProtocolError> {
        if self.stage != HandshakeStage::SendInitialized {
            return Err(ProtocolError::WrongState);
        }
        let bytes = encode(json!({"method":"initialized"}))?;
        self.stage = HandshakeStage::Ready;
        Ok(bytes)
    }

    pub fn start_thread(&mut self) -> Result<Vec<u8>, ProtocolError> {
        if self.stage != HandshakeStage::Ready {
            return Err(ProtocolError::WrongState);
        }
        let bytes = request(
            2,
            "thread/start",
            json!({
                "cwd":"/work","model":"mock-model","modelProvider":"pap_fixture",
                "sandbox":"read-only","approvalPolicy":"on-request",
                "approvalsReviewer":"user","ephemeral":true
            }),
        )?;
        self.stage = HandshakeStage::AwaitThread;
        Ok(bytes)
    }

    pub fn start_turn(&mut self, scenario: Scenario) -> Result<Vec<u8>, ProtocolError> {
        if self.stage != HandshakeStage::ThreadReady {
            return Err(ProtocolError::WrongState);
        }
        let thread = self.thread.as_deref().ok_or(ProtocolError::WrongState)?;
        let bytes = request(
            3,
            "turn/start",
            json!({
                "threadId":thread,
                "input":[{"type":"text","text":scenario.prompt(),"text_elements":[]}],
                "approvalPolicy":"on-request","approvalsReviewer":"user",
                "sandboxPolicy":{"type":"readOnly","networkAccess":false}
            }),
        )?;
        self.stage = HandshakeStage::AwaitTurn;
        Ok(bytes)
    }

    /// Only replies are accepted here. The caller must retain any earlier
    /// notifications in a bounded queue and handle them after binding the turn.
    /// No transport I/O, actual clock, or permission is inferred from this state.
    pub fn accept_reply(
        &mut self,
        frame: &IncomingFrame,
    ) -> Result<Option<TurnObserver>, ProtocolError> {
        let result = self.accept_reply_inner(frame);
        if result.is_err() {
            self.stage = HandshakeStage::Failed;
        }
        result
    }

    fn accept_reply_inner(
        &mut self,
        frame: &IncomingFrame,
    ) -> Result<Option<TurnObserver>, ProtocolError> {
        match self.stage {
            HandshakeStage::AwaitInitialize => {
                if !reply(frame, 1)?.is_object() {
                    return Err(ProtocolError::InvalidResponse);
                }
                self.stage = HandshakeStage::SendInitialized;
                Ok(None)
            }
            HandshakeStage::AwaitThread => {
                let result = reply(frame, 2)?;
                if result["sandbox"]["type"] != "readOnly"
                    || result["sandbox"]["networkAccess"] != false
                    || result["approvalPolicy"] != "on-request"
                    || result["approvalsReviewer"] != "user"
                    || result["modelProvider"] != "pap_fixture"
                {
                    return Err(ProtocolError::PolicyMismatch);
                }
                self.thread = Some(checked_identifier(&result["thread"]["id"])?.into());
                self.stage = HandshakeStage::ThreadReady;
                Ok(None)
            }
            HandshakeStage::AwaitTurn => {
                let result = reply(frame, 3)?;
                let turn = checked_identifier(&result["turn"]["id"])?.to_owned();
                let thread = self.thread.take().ok_or(ProtocolError::WrongState)?;
                self.stage = HandshakeStage::Bound;
                Ok(Some(TurnObserver {
                    thread,
                    turn,
                    output_limit: self.output_limit,
                    text: String::new(),
                    terminal: None,
                    interrupt_sent: false,
                    interrupt_ack: false,
                    approvals: BTreeSet::new(),
                    failed: false,
                }))
            }
            _ => Err(ProtocolError::WrongState),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnTerminal {
    Completed,
    Failed,
    Interrupted,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Observation {
    Delta,
    Terminal(TurnTerminal),
    InterruptAcknowledged,
    /// The only approval response this protocol layer can encode is decline.
    Decline(Vec<u8>),
    /// Non-target notification, not a permission or successful tool result.
    /// The future event driver must explicitly classify or abort it.
    UntrackedNotification,
}

/// Holds protocol observations, not a domain Task/Run terminal state.
/// A terminal notification or an interrupt acknowledgement cannot produce
/// ResourcesReclaimed evidence. Process exit, owned namespace/descendant
/// verification, real time/output budgets, and policy integration remain S4 work.
pub struct TurnObserver {
    thread: String,
    turn: String,
    output_limit: usize,
    text: String,
    terminal: Option<TurnTerminal>,
    interrupt_sent: bool,
    interrupt_ack: bool,
    approvals: BTreeSet<RpcId>,
    failed: bool,
}

impl TurnObserver {
    pub fn thread_id(&self) -> &str {
        &self.thread
    }
    pub fn turn_id(&self) -> &str {
        &self.turn
    }
    pub fn observed_text(&self) -> Option<&str> {
        (!self.failed).then_some(self.text.as_str())
    }
    pub fn terminal(&self) -> Option<TurnTerminal> {
        if self.failed {
            None
        } else {
            self.terminal
        }
    }
    pub fn interrupt_acknowledged(&self) -> bool {
        !self.failed && self.interrupt_ack
    }

    pub fn interrupt(&mut self) -> Result<Vec<u8>, ProtocolError> {
        if self.failed || self.terminal.is_some() || self.interrupt_sent {
            return Err(ProtocolError::WrongState);
        }
        let bytes = request(
            4,
            "turn/interrupt",
            json!({"threadId":self.thread,"turnId":self.turn}),
        )?;
        self.interrupt_sent = true;
        Ok(bytes)
    }

    fn correlate(&self, params: &Value, turn: &Value) -> Result<(), ProtocolError> {
        if checked_identifier(&params["threadId"])? != self.thread
            || checked_identifier(turn)? != self.turn
        {
            return Err(ProtocolError::CorrelationMismatch);
        }
        Ok(())
    }

    pub fn observe(&mut self, frame: &IncomingFrame) -> Result<Observation, ProtocolError> {
        if self.failed {
            return Err(ProtocolError::Closed);
        }
        let result = self.observe_inner(frame);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn observe_inner(&mut self, frame: &IncomingFrame) -> Result<Observation, ProtocolError> {
        match &frame.0 {
            Envelope::Reply { .. } => {
                if !self.interrupt_sent || self.interrupt_ack {
                    return Err(ProtocolError::UnexpectedFrame);
                }
                if !reply(frame, 4)?.is_object() {
                    return Err(ProtocolError::InvalidResponse);
                }
                self.interrupt_ack = true;
                Ok(Observation::InterruptAcknowledged)
            }
            Envelope::Notification { method, params } if method == "item/agentMessage/delta" => {
                if self.terminal.is_some() {
                    return Err(ProtocolError::LateEvent);
                }
                self.correlate(params, &params["turnId"])?;
                checked_identifier(&params["itemId"])?;
                let delta = params["delta"]
                    .as_str()
                    .ok_or(ProtocolError::InvalidResponse)?;
                self.text
                    .len()
                    .checked_add(delta.len())
                    .filter(|n| *n <= self.output_limit)
                    .ok_or(ProtocolError::OutputLimitExceeded)?;
                self.text.push_str(delta);
                Ok(Observation::Delta)
            }
            Envelope::Notification { method, params } if method == "turn/completed" => {
                if self.terminal.is_some() {
                    return Err(ProtocolError::LateEvent);
                }
                self.correlate(params, &params["turn"]["id"])?;
                let terminal = match params["turn"]["status"].as_str() {
                    Some("completed") => TurnTerminal::Completed,
                    Some("failed") => TurnTerminal::Failed,
                    Some("interrupted") => TurnTerminal::Interrupted,
                    _ => return Err(ProtocolError::UnknownTerminal),
                };
                self.terminal = Some(terminal);
                Ok(Observation::Terminal(terminal))
            }
            Envelope::Notification { .. } => Ok(Observation::UntrackedNotification),
            Envelope::ServerRequest { id, method, params } => {
                if self.terminal.is_some() {
                    return Err(ProtocolError::LateEvent);
                }
                if method != "item/commandExecution/requestApproval" {
                    return Err(ProtocolError::UnsupportedServerRequest);
                }
                self.correlate(params, &params["turnId"])?;
                checked_identifier(&params["itemId"])?;
                if self.approvals.contains(id) {
                    return Err(ProtocolError::DuplicateApproval);
                }
                if self.approvals.len() >= MAX_APPROVALS {
                    return Err(ProtocolError::ApprovalLimitExceeded);
                }
                let bytes = encode(json!({"id":id.value(),"result":{"decision":"decline"}}))?;
                self.approvals.insert(id.clone());
                Ok(Observation::Decline(bytes))
            }
        }
    }
}

#[cfg(test)]
mod tests;

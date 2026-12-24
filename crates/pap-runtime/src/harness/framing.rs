//! Bounded JSONL framing for the pinned Codex App Server protocol.
//! No process launch, I/O, authentication, or tool authority is provided here.
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::fmt;

use super::ProtocolError;

pub const MAX_FRAME_BYTES: usize = 1024 * 1024;
pub const MAX_STREAM_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_STREAM_FRAMES: usize = 4096;
const DEFAULT_STREAM_BYTES: usize = 4 * 1024 * 1024;
const MAX_IDENTIFIER_BYTES: usize = 128;
#[cfg(feature = "trusted-app-server-probe")]
const TRUSTED_PROBE_INVALID_FRAME_PREVIEW_BYTES: usize = 512;

/// Reject duplicate JSON member names at every level before interpreting any
/// security-sensitive fields. serde_json supplies its normal recursion limit.
struct UniqueJson(Value);

impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueVisitor)
    }
}

struct UniqueVisitor;

impl<'de> Visitor<'de> for UniqueVisitor {
    type Value = UniqueJson;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON with unique object member names")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Bool(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Number(value.into())))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Number(value.into())))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Number::from_f64(value)
            .map(|n| UniqueJson(Value::Number(n)))
            .ok_or_else(|| E::custom("non-finite number"))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::String(value.into())))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::String(value)))
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Null))
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(UniqueJson(Value::Null))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(UniqueJson(value)) = seq.next_element()? {
            values.push(value);
        }
        Ok(UniqueJson(Value::Array(values)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut values = Map::new();
        while let Some((key, UniqueJson(value))) = map.next_entry::<String, UniqueJson>()? {
            if values.insert(key, value).is_some() {
                return Err(de::Error::custom("duplicate object member"));
            }
        }
        Ok(UniqueJson(Value::Object(values)))
    }
}

pub(super) fn checked_identifier(value: &Value) -> Result<&str, ProtocolError> {
    value
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= MAX_IDENTIFIER_BYTES
                && s.trim() == *s
                && !s.chars().any(char::is_control)
        })
        .ok_or(ProtocolError::InvalidIdentifier)
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RpcId {
    Number(i64),
    Text(String),
}

impl RpcId {
    fn parse(value: Value) -> Result<Self, ProtocolError> {
        match value {
            Value::Number(n) => n
                .as_i64()
                .map(Self::Number)
                .ok_or(ProtocolError::InvalidEnvelope),
            value @ Value::String(_) => Ok(Self::Text(checked_identifier(&value)?.into())),
            _ => Err(ProtocolError::InvalidEnvelope),
        }
    }

    pub(super) fn value(&self) -> Value {
        match self {
            Self::Number(n) => (*n).into(),
            Self::Text(s) => Value::String(s.clone()),
        }
    }
}

pub(super) enum Envelope {
    Reply {
        id: RpcId,
        result: Result<Value, i64>,
    },
    Notification {
        method: String,
        params: Value,
    },
    ServerRequest {
        id: RpcId,
        method: String,
        params: Value,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameKind {
    Reply,
    Notification,
    ServerRequest,
}

/// Only the bounded decoder constructs incoming frames. Raw payloads are not
/// Debug-printed and are not exposed as an arbitrary outbound RPC surface.
pub struct IncomingFrame(pub(super) Envelope, usize);

impl IncomingFrame {
    /// Encoded bytes consumed by this frame, including the terminating LF.
    pub fn wire_bytes(&self) -> usize {
        self.1
    }

    pub fn kind(&self) -> FrameKind {
        match self.0 {
            Envelope::Reply { .. } => FrameKind::Reply,
            Envelope::Notification { .. } => FrameKind::Notification,
            Envelope::ServerRequest { .. } => FrameKind::ServerRequest,
        }
    }

    pub fn method(&self) -> Option<&str> {
        match &self.0 {
            Envelope::Reply { .. } => None,
            Envelope::Notification { method, .. } | Envelope::ServerRequest { method, .. } => {
                Some(method)
            }
        }
    }

    pub fn notification_params(&self) -> Option<&Value> {
        match &self.0 {
            Envelope::Notification { params, .. } => Some(params),
            _ => None,
        }
    }
}

pub(super) fn parse_unique_json(bytes: &[u8]) -> Result<Value, ProtocolError> {
    serde_json::from_slice::<UniqueJson>(bytes)
        .map(|parsed| parsed.0)
        .map_err(|_| ProtocolError::MalformedJson)
}

fn parse_line(line: &[u8]) -> Result<IncomingFrame, ProtocolError> {
    let value = parse_unique_json(line)?;
    let Value::Object(mut object) = value else {
        return Err(ProtocolError::InvalidEnvelope);
    };
    let id = object.remove("id").map(RpcId::parse).transpose()?;
    let method = object.remove("method");
    let params = object.remove("params");
    let result = object.remove("result");
    let error = object.remove("error");
    let emitted_at_ms = object.remove("emittedAtMs");
    if !object.is_empty() {
        // The pinned App Server protocol has no jsonrpc field.
        return Err(ProtocolError::InvalidEnvelope);
    }
    if let Some(timestamp) = emitted_at_ms {
        // Codex v0.167.0 wraps server notifications with optional emission
        // time metadata. This field is not part of replies or server requests.
        if id.is_some() || method.is_none() {
            return Err(ProtocolError::InvalidEnvelope);
        }
        if !timestamp.is_null() && timestamp.as_i64().is_none_or(|value| value < 0) {
            return Err(ProtocolError::InvalidEnvelope);
        }
    }
    let envelope = match (id, method, params, result, error) {
        (id, Some(method), params, None, None) => {
            let method = checked_identifier(&method)?.to_owned();
            let params = params.unwrap_or(Value::Null);
            if !(params.is_object() || params.is_null()) {
                return Err(ProtocolError::InvalidEnvelope);
            }
            match id {
                Some(id) => Envelope::ServerRequest { id, method, params },
                None => Envelope::Notification { method, params },
            }
        }
        (Some(id), None, None, Some(result), None) => Envelope::Reply {
            id,
            result: Ok(result),
        },
        (Some(id), None, None, None, Some(error)) => {
            let code = error
                .get("code")
                .and_then(Value::as_i64)
                .ok_or(ProtocolError::InvalidEnvelope)?;
            if error
                .get("message")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            {
                return Err(ProtocolError::InvalidEnvelope);
            }
            Envelope::Reply {
                id,
                result: Err(code),
            }
        }
        _ => return Err(ProtocolError::InvalidEnvelope),
    };
    Ok(IncomingFrame(envelope, line.len() + 1))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecodeLimits {
    pub frame_bytes: usize,
    pub stream_bytes: usize,
    pub frames: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            frame_bytes: MAX_FRAME_BYTES,
            stream_bytes: DEFAULT_STREAM_BYTES,
            frames: MAX_STREAM_FRAMES,
        }
    }
}

/// One process-session decoder. Limits are cumulative, not reset per chunk.
/// A malformed frame or budget violation poisons the stream permanently.
pub struct JsonlDecoder {
    limits: DecodeLimits,
    buffer: Vec<u8>,
    bytes: usize,
    frames: usize,
    closed: bool,
    #[cfg(feature = "trusted-app-server-probe")]
    invalid_frame_preview: Option<Vec<u8>>,
}

impl JsonlDecoder {
    pub fn new(limits: DecodeLimits) -> Result<Self, ProtocolError> {
        if !(1..=MAX_FRAME_BYTES).contains(&limits.frame_bytes)
            || !(1..=MAX_STREAM_BYTES).contains(&limits.stream_bytes)
            || !(1..=MAX_STREAM_FRAMES).contains(&limits.frames)
            || limits.frame_bytes > limits.stream_bytes
        {
            return Err(ProtocolError::InvalidLimits);
        }
        Ok(Self {
            limits,
            buffer: Vec::new(),
            bytes: 0,
            frames: 0,
            closed: false,
            #[cfg(feature = "trusted-app-server-probe")]
            invalid_frame_preview: None,
        })
    }

    #[cfg(feature = "trusted-app-server-probe")]
    pub(super) fn trusted_probe_invalid_frame_preview(&self) -> Option<&[u8]> {
        self.invalid_frame_preview.as_deref()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<IncomingFrame>, ProtocolError> {
        if self.closed {
            return Err(ProtocolError::Closed);
        }
        let result = self.feed_inner(bytes);
        if result.is_err() {
            self.closed = true;
            self.buffer.clear();
        }
        result
    }

    fn feed_inner(&mut self, bytes: &[u8]) -> Result<Vec<IncomingFrame>, ProtocolError> {
        self.bytes = self
            .bytes
            .checked_add(bytes.len())
            .filter(|n| *n <= self.limits.stream_bytes)
            .ok_or(ProtocolError::StreamTooLarge)?;
        let mut decoded = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if self.frames >= self.limits.frames {
                    return Err(ProtocolError::TooManyFrames);
                }
                match parse_line(&self.buffer) {
                    Ok(frame) => decoded.push(frame),
                    Err(error) => {
                        #[cfg(feature = "trusted-app-server-probe")]
                        if self.invalid_frame_preview.is_none() {
                            self.invalid_frame_preview = Some(
                                self.buffer
                                    .iter()
                                    .copied()
                                    .take(TRUSTED_PROBE_INVALID_FRAME_PREVIEW_BYTES)
                                    .collect(),
                            );
                        }
                        return Err(error);
                    }
                }
                self.frames += 1;
                self.buffer.clear();
            } else {
                if self.buffer.len() >= self.limits.frame_bytes {
                    return Err(ProtocolError::FrameTooLarge);
                }
                self.buffer.push(byte);
            }
        }
        Ok(decoded)
    }

    /// EOF is framing evidence only. It is not process exit or reclamation.
    pub fn finish(&mut self) -> Result<(), ProtocolError> {
        if self.closed {
            return Err(ProtocolError::Closed);
        }
        self.closed = true;
        if self.buffer.is_empty() {
            Ok(())
        } else {
            self.buffer.clear();
            Err(ProtocolError::TruncatedFrame)
        }
    }
}

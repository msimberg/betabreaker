//! Defines passive caller-measured trace records and their JSON loaders.
//! Trace JSON is limited to 1,048,576 bytes and each log to 65,536 events.
//! Timestamps are canonical signed `i64` decimal strings in integer microseconds
//! and must be non-negative and non-decreasing. Counters and revisions use
//! canonical decimal strings. Unsigned forms reject leading zeros, plus signs,
//! fractions, exponents, and whitespace; positive forms also reject zero.
//! Signed forms reject `-0`. Trace records never replay events into session state.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::protocol::RevisionIdDto;
use crate::{parse_canonical_positive_u64, parse_canonical_signed_i64, parse_canonical_unsigned};

/// Trace log format version, currently 1.
pub const TRACE_FORMAT: u32 = 1;
/// Maximum trace JSON size of 1,048,576 bytes, inclusive.
pub const MAX_TRACE_BYTES: usize = 1_048_576;
/// Maximum event count of 65,536 per trace log, inclusive.
pub const MAX_TRACE_EVENTS: usize = 65_536;

const ROOT_KEYS: [&str; 3] = ["format", "sessionId", "events"];
const EVENT_KEYS: [&str; 6] = [
    "kind",
    "timestampMicroseconds",
    "sessionRevision",
    "revision",
    "sourceSequence",
    "counters",
];
const REVISION_KEYS: [&str; 3] = ["sessionId", "kind", "number"];
const COUNTER_KEYS: [&str; 4] = [
    "admittedFrames",
    "droppedFrames",
    "queuedFrames",
    "supersededOutputs",
];
const EVENT_KINDS: [&str; 5] = [
    "source-declared",
    "frame-declared",
    "observation-declared",
    "declaration-changed",
    "frame-removed",
];
const DECLARATION_KINDS: [&str; 6] = [
    "evidence",
    "orientation",
    "gravity",
    "nominal-scale",
    "body-profile",
    "route-boundaries",
];

/// Reports trace validation, I/O, timestamp, revision, and size failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceError {
    InvalidJson,
    InvalidFormat,
    UnsupportedFormat,
    UnknownField,
    MissingField,
    InvalidField,
    InvalidPath,
    InvalidDecimal,
    NegativeTimestamp,
    NonMonotonicTimestamp,
    SessionMismatch,
    SizeLimit,
    Unavailable,
}

impl TraceError {
    /// Returns the stable kebab-case error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidJson => "invalid-json",
            Self::InvalidFormat => "invalid-format",
            Self::UnsupportedFormat => "unsupported-format",
            Self::UnknownField => "unknown-field",
            Self::MissingField => "missing-field",
            Self::InvalidField => "invalid-field",
            Self::InvalidPath => "invalid-path",
            Self::InvalidDecimal => "invalid-decimal",
            Self::NegativeTimestamp => "negative-timestamp",
            Self::NonMonotonicTimestamp => "non-monotonic-timestamp",
            Self::SessionMismatch => "session-mismatch",
            Self::SizeLimit => "size-limit",
            Self::Unavailable => "unavailable",
        }
    }
}

impl fmt::Display for TraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for TraceError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TraceEventKind {
    SourceDeclared,
    FrameDeclared,
    ObservationDeclared,
    DeclarationChanged,
    FrameRemoved,
}

/// Stores optional caller-measured counters as decimal strings. Log validation
/// requires canonical non-negative `u64` forms. `SessionOwner` never mutates them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceCounters {
    #[serde(
        default,
        rename = "admittedFrames",
        skip_serializing_if = "Option::is_none"
    )]
    pub admitted_frames: Option<String>,
    #[serde(
        default,
        rename = "droppedFrames",
        skip_serializing_if = "Option::is_none"
    )]
    pub dropped_frames: Option<String>,
    #[serde(
        default,
        rename = "queuedFrames",
        skip_serializing_if = "Option::is_none"
    )]
    pub queued_frames: Option<String>,
    #[serde(
        default,
        rename = "supersededOutputs",
        skip_serializing_if = "Option::is_none"
    )]
    pub superseded_outputs: Option<String>,
}

/// Records one caller-measured event with an integer-microsecond timestamp.
/// Log validation requires non-negative, non-decreasing timestamps and matching
/// session IDs for revision references.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceEvent {
    pub kind: TraceEventKind,
    #[serde(rename = "timestampMicroseconds")]
    pub timestamp_microseconds: String,
    #[serde(
        default,
        rename = "sessionRevision",
        skip_serializing_if = "Option::is_none"
    )]
    pub session_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<RevisionIdDto>,
    #[serde(
        default,
        rename = "sourceSequence",
        skip_serializing_if = "Option::is_none"
    )]
    pub source_sequence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counters: Option<TraceCounters>,
}

/// Defines a passive measurement log for one session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceLog {
    format: u32,
    #[serde(rename = "sessionId")]
    session_id: String,
    events: Vec<TraceEvent>,
}

impl TraceLog {
    /// Creates an empty format-1 log for a nonzero session ID.
    /// Zero returns `invalid-decimal`.
    pub fn new(session_id: u64) -> Result<Self, TraceError> {
        if session_id == 0 {
            return Err(TraceError::InvalidDecimal);
        }
        Ok(Self {
            format: TRACE_FORMAT,
            session_id: session_id.to_string(),
            events: Vec::new(),
        })
    }

    /// Appends a caller-measured event after validating decimals, timestamp order,
    /// revision session, and event count. `SessionOwner` never mutates counters,
    /// and traces are never replayed into session state. Failures return
    /// `TraceError` without appending; 65,536 existing events return `size-limit`.
    pub fn push_event(&mut self, event: TraceEvent) -> Result<(), TraceError> {
        if self.events.len() >= MAX_TRACE_EVENTS {
            return Err(TraceError::SizeLimit);
        }
        let previous = self
            .events
            .last()
            .map(|event| {
                parse_canonical_signed_i64(&event.timestamp_microseconds)
                    .map_err(|()| TraceError::InvalidDecimal)
            })
            .transpose()?;
        validate_event(&event, &self.session_id, previous)?;
        self.events.push(event);
        Ok(())
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn events(&self) -> &[TraceEvent] {
        &self.events
    }

    /// Serializes compact JSON and omits optional fields that are `None`.
    /// Returns `invalid-format` if serialization fails or `size-limit` when the
    /// serialized JSON exceeds `MAX_TRACE_BYTES`.
    pub fn to_json(&self) -> Result<String, TraceError> {
        let text = serde_json::to_string(self).map_err(|_| TraceError::InvalidFormat)?;
        if text.len() > MAX_TRACE_BYTES {
            return Err(TraceError::SizeLimit);
        }
        Ok(text)
    }

    /// Parses and validates trace JSON up to `MAX_TRACE_BYTES`.
    /// Oversized input returns `size-limit`, malformed JSON returns `invalid-json`,
    /// and invalid content returns the applicable validation code.
    pub fn from_json(text: &str) -> Result<Self, TraceError> {
        if text.len() > MAX_TRACE_BYTES {
            return Err(TraceError::SizeLimit);
        }
        let mut value: Value = serde_json::from_str(text).map_err(|_| TraceError::InvalidJson)?;
        validate_log_value(&value)?;
        normalize_json_integers(&mut value);
        serde_json::from_value(value).map_err(|_| TraceError::InvalidField)
    }

    /// Decodes UTF-8 trace bytes with the same cap and validation as `from_json`.
    /// Invalid UTF-8 returns `invalid-json`; oversized input returns `size-limit`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TraceError> {
        if bytes.len() > MAX_TRACE_BYTES {
            return Err(TraceError::SizeLimit);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| TraceError::InvalidJson)?;
        Self::from_json(text)
    }
}

fn validate_log_value(value: &Value) -> Result<(), TraceError> {
    let root = value.as_object().ok_or(TraceError::InvalidFormat)?;
    check_keys(root, &ROOT_KEYS, &ROOT_KEYS)?;
    let format = root.get("format").ok_or(TraceError::MissingField)?;
    let format_number = format.as_f64().ok_or(TraceError::InvalidField)?;
    if !format_number.is_finite() || format_number.fract() != 0.0 {
        return Err(TraceError::InvalidField);
    }
    if format_number != f64::from(TRACE_FORMAT) {
        return Err(TraceError::UnsupportedFormat);
    }
    let session_id = root
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    parse_canonical_positive_u64(session_id).map_err(|()| TraceError::InvalidDecimal)?;
    let events = root
        .get("events")
        .and_then(Value::as_array)
        .ok_or(TraceError::InvalidField)?;
    if events.len() > MAX_TRACE_EVENTS {
        return Err(TraceError::SizeLimit);
    }
    let mut previous = None;
    for value in events {
        previous = Some(validate_event_value(value, session_id, previous)?);
    }
    Ok(())
}

fn validate_event_value(
    value: &Value,
    session_id: &str,
    previous: Option<i64>,
) -> Result<i64, TraceError> {
    let event = value.as_object().ok_or(TraceError::InvalidField)?;
    check_keys(event, &EVENT_KEYS, &EVENT_KEYS[..2])?;
    let kind = event
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    if !EVENT_KINDS.contains(&kind) {
        return Err(TraceError::InvalidField);
    }
    let timestamp = event
        .get("timestampMicroseconds")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    let timestamp = validate_timestamp(timestamp, previous)?;
    if let Some(value) = event.get("sessionRevision") {
        let decimal = value.as_str().ok_or(TraceError::InvalidField)?;
        parse_canonical_positive_u64(decimal).map_err(|()| TraceError::InvalidDecimal)?;
    }
    if let Some(value) = event.get("revision") {
        validate_revision_value(value, session_id)?;
    }
    if let Some(value) = event.get("sourceSequence") {
        let decimal = value.as_str().ok_or(TraceError::InvalidField)?;
        parse_canonical_positive_u64(decimal).map_err(|()| TraceError::InvalidDecimal)?;
    }
    if let Some(value) = event.get("counters") {
        validate_counters_value(value)?;
    }
    Ok(timestamp)
}

fn validate_revision_value(value: &Value, session_id: &str) -> Result<(), TraceError> {
    let revision = value.as_object().ok_or(TraceError::InvalidField)?;
    check_keys(revision, &REVISION_KEYS, &REVISION_KEYS)?;
    let revision_session = revision
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    parse_canonical_positive_u64(revision_session).map_err(|()| TraceError::InvalidDecimal)?;
    let kind = revision
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    if !DECLARATION_KINDS.contains(&kind) {
        return Err(TraceError::InvalidField);
    }
    let number = revision
        .get("number")
        .and_then(Value::as_str)
        .ok_or(TraceError::InvalidField)?;
    parse_canonical_positive_u64(number).map_err(|()| TraceError::InvalidDecimal)?;
    if revision_session != session_id {
        return Err(TraceError::SessionMismatch);
    }
    Ok(())
}

fn validate_counters_value(value: &Value) -> Result<(), TraceError> {
    let counters = value.as_object().ok_or(TraceError::InvalidField)?;
    for key in counters.keys() {
        if !COUNTER_KEYS.contains(&key.as_str()) {
            return Err(TraceError::UnknownField);
        }
    }
    for key in COUNTER_KEYS {
        if let Some(value) = counters.get(key) {
            let decimal = value.as_str().ok_or(TraceError::InvalidField)?;
            parse_canonical_unsigned(decimal).map_err(|()| TraceError::InvalidDecimal)?;
        }
    }
    Ok(())
}

fn validate_event(
    event: &TraceEvent,
    session_id: &str,
    previous: Option<i64>,
) -> Result<(), TraceError> {
    validate_timestamp(&event.timestamp_microseconds, previous)?;
    if let Some(value) = &event.session_revision {
        parse_canonical_positive_u64(value).map_err(|()| TraceError::InvalidDecimal)?;
    }
    if let Some(revision) = &event.revision {
        validate_revision(revision, session_id)?;
    }
    if let Some(value) = &event.source_sequence {
        parse_canonical_positive_u64(value).map_err(|()| TraceError::InvalidDecimal)?;
    }
    if let Some(counters) = &event.counters {
        validate_counters(counters)?;
    }
    Ok(())
}

fn validate_timestamp(timestamp: &str, previous: Option<i64>) -> Result<i64, TraceError> {
    let parsed = parse_canonical_signed_i64(timestamp).map_err(|()| TraceError::InvalidDecimal)?;
    if parsed < 0 {
        return Err(TraceError::NegativeTimestamp);
    }
    if previous.is_some_and(|previous| parsed < previous) {
        return Err(TraceError::NonMonotonicTimestamp);
    }
    Ok(parsed)
}

fn validate_revision(revision: &RevisionIdDto, session_id: &str) -> Result<(), TraceError> {
    let revision_session = parse_canonical_positive_u64(&revision.session_id)
        .map_err(|()| TraceError::InvalidDecimal)?;
    let root_session =
        parse_canonical_positive_u64(session_id).map_err(|()| TraceError::InvalidDecimal)?;
    parse_canonical_positive_u64(&revision.number).map_err(|()| TraceError::InvalidDecimal)?;
    if revision_session != root_session {
        return Err(TraceError::SessionMismatch);
    }
    Ok(())
}

fn validate_counters(counters: &TraceCounters) -> Result<(), TraceError> {
    for value in [
        &counters.admitted_frames,
        &counters.dropped_frames,
        &counters.queued_frames,
        &counters.superseded_outputs,
    ]
    .into_iter()
    .flatten()
    {
        parse_canonical_unsigned(value).map_err(|()| TraceError::InvalidDecimal)?;
    }
    Ok(())
}

fn check_keys(
    object: &Map<String, Value>,
    allowed: &[&str],
    required: &[&str],
) -> Result<(), TraceError> {
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(TraceError::UnknownField);
    }
    if required.iter().any(|key| !object.contains_key(*key)) {
        return Err(TraceError::MissingField);
    }
    Ok(())
}

fn normalize_json_integers(value: &mut Value) {
    match value {
        Value::Number(number) => {
            if let Some(float) = number.as_f64()
                && float.is_finite()
                && float.fract() == 0.0
                && (0.0..=4_294_967_295.0).contains(&float)
            {
                *value = Value::from(float as u64);
            }
        }
        Value::Array(values) => {
            for value in values {
                normalize_json_integers(value);
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                normalize_json_integers(value);
            }
        }
        Value::Null | Value::Bool(_) | Value::String(_) => {}
    }
}

/// Loads a trace log from a native regular file with a 1,048,576-byte cap.
/// I/O failures return `unavailable`, symlinks and other file types return
/// `invalid-path`, and oversized input returns `size-limit`. Metadata checks
/// do not provide atomic O_NOFOLLOW semantics.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_trace_log(path: &std::path::Path) -> Result<TraceLog, TraceError> {
    use std::fs;
    use std::io::Read;

    let metadata = fs::symlink_metadata(path).map_err(|_| TraceError::Unavailable)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(TraceError::InvalidPath);
    }
    if metadata.len() > MAX_TRACE_BYTES as u64 {
        return Err(TraceError::SizeLimit);
    }
    let file = fs::File::open(path).map_err(|_| TraceError::Unavailable)?;
    let mut bytes = Vec::new();
    file.take(MAX_TRACE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| TraceError::Unavailable)?;
    if bytes.len() > MAX_TRACE_BYTES {
        return Err(TraceError::SizeLimit);
    }
    TraceLog::from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_round_trip_omits_absent_fields() {
        let mut log = TraceLog::new(7).expect("valid session");
        log.push_event(TraceEvent {
            kind: TraceEventKind::SourceDeclared,
            timestamp_microseconds: "0".to_owned(),
            session_revision: None,
            revision: None,
            source_sequence: None,
            counters: None,
        })
        .expect("valid event");
        let text = log.to_json().expect("serialize");
        assert_eq!(
            text,
            r#"{"format":1,"sessionId":"7","events":[{"kind":"source-declared","timestampMicroseconds":"0"}]}"#
        );
        assert_eq!(TraceLog::from_json(&text).expect("parse"), log);
    }

    #[test]
    fn rejects_null_and_non_monotonic_events() {
        let null = r#"{"format":1,"sessionId":"1","events":[{"kind":"frame-declared","timestampMicroseconds":"0","counters":null}]}"#;
        assert_eq!(
            TraceLog::from_json(null)
                .expect_err("null is invalid")
                .code(),
            "invalid-field"
        );
        let decreasing = r#"{"format":1,"sessionId":"1","events":[{"kind":"frame-declared","timestampMicroseconds":"2"},{"kind":"frame-declared","timestampMicroseconds":"1"}]}"#;
        assert_eq!(
            TraceLog::from_json(decreasing)
                .expect_err("decreasing time")
                .code(),
            "non-monotonic-timestamp"
        );
    }
}

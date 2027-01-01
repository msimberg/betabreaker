//! Defines the canonical JSON wire protocol and its request correlation rules.
//! Request text is limited to 1,048,576 UTF-8 bytes.
//! Request IDs are JSON integer tokens without a fraction or exponent.
//! Valid IDs are 1 through 9,007,199,254,740,991 (2^53 - 1).
//! Domain IDs and revisions use canonical decimal strings, separate from request IDs.
//! Positive `u64` form rejects zero, leading zeros, plus signs, fractions,
//! exponents, and whitespace. Signed `i64` form permits zero but rejects `-0`
//! and the other non-canonical forms.
use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::{
    BodyProfile, Contact, Declaration, DeclarationKind, DeferredRevision, DomainError, Frame,
    FrameId, Goal, GoalLimbs, Gravity, HoldId, NominalScale, Observation, ObservationId,
    Orientation, Output, Region, RevisionId, RouteBoundaries, RouteId, RouteReference, SceneId,
    SceneReference, SessionId, SessionOwner, Snapshot, Source, SourceId, SourceKind, Start,
    StartLimbs, parse_canonical_positive_u64, parse_canonical_signed_i64,
};

/// Maximum request text size of 1,048,576 UTF-8 bytes, inclusive.
pub const MAX_REQUEST_BYTES: usize = 1_048_576;
/// Maximum request ID of 9,007,199,254,740,991 (2^53 - 1), inclusive.
pub const MAX_REQUEST_ID: u64 = 9_007_199_254_740_991;
/// Maximum unsigned 64-bit decimal value of 18,446,744,073,709,551,615,
/// inclusive.
pub const MAX_U64: u64 = u64::MAX;

/// A request ID in the inclusive range 1 to `MAX_REQUEST_ID`.
/// JSON transport requires an integer token without a fraction or exponent.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct RequestId(u64);

/// Reports an out-of-range request ID or an exhausted ID sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RequestIdExhausted;

impl fmt::Display for RequestIdExhausted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("request ID space exhausted")
    }
}

impl std::error::Error for RequestIdExhausted {}

impl RequestId {
    /// Creates an ID or returns `RequestIdExhausted` outside the supported range.
    pub fn new(value: u64) -> Result<Self, RequestIdExhausted> {
        if (1..=MAX_REQUEST_ID).contains(&value) {
            Ok(Self(value))
        } else {
            Err(RequestIdExhausted)
        }
    }

    /// Returns the first request ID, which is 1.
    pub fn first() -> Self {
        Self(1)
    }

    pub fn get(self) -> u64 {
        self.0
    }

    /// Returns the next ID or `RequestIdExhausted` at `MAX_REQUEST_ID`.
    pub fn next(self) -> Result<Self, RequestIdExhausted> {
        self.0
            .checked_add(1)
            .ok_or(RequestIdExhausted)
            .and_then(Self::new)
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Serialize for RequestId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u64(self.0)
    }
}

impl<'de> Deserialize<'de> for RequestId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RequestIdVisitor;

        impl Visitor<'_> for RequestIdVisitor {
            type Value = RequestId;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a safe positive JSON integer request ID")
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                RequestId::new(value).map_err(E::custom)
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                u64::try_from(value)
                    .map_err(E::custom)
                    .and_then(|value| self.visit_u64(value))
            }

            fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Err(E::custom("request ID must be a JSON integer"))
            }
        }

        deserializer.deserialize_u64(RequestIdVisitor)
    }
}

/// An unidentifiable envelope fault with code `invalid-request`.
/// No response text is available for this fault.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProtocolError;

impl ProtocolError {
    /// Returns the stable wire code `invalid-request`.
    pub fn code(self) -> &'static str {
        "invalid-request"
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("unidentifiable protocol envelope")
    }
}

impl std::error::Error for ProtocolError {}

/// A protocol operation with a kebab-case wire name.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    Create,
    Replace,
    Dispose,
    GetCurrent,
    GetOutput,
    DeclareSource,
    RemoveSource,
    DeclareFrame,
    RemoveFrame,
    DeclareObservation,
    RemoveObservation,
    SetOrientation,
    SetGravity,
    SetNominalScale,
    SetBodyProfile,
    SetRouteBoundaries,
}

impl Operation {
    /// Parses a kebab-case wire name or returns `None` if it is unknown.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "create" => Self::Create,
            "replace" => Self::Replace,
            "dispose" => Self::Dispose,
            "get-current" => Self::GetCurrent,
            "get-output" => Self::GetOutput,
            "declare-source" => Self::DeclareSource,
            "remove-source" => Self::RemoveSource,
            "declare-frame" => Self::DeclareFrame,
            "remove-frame" => Self::RemoveFrame,
            "declare-observation" => Self::DeclareObservation,
            "remove-observation" => Self::RemoveObservation,
            "set-orientation" => Self::SetOrientation,
            "set-gravity" => Self::SetGravity,
            "set-nominal-scale" => Self::SetNominalScale,
            "set-body-profile" => Self::SetBodyProfile,
            "set-route-boundaries" => Self::SetRouteBoundaries,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Replace => "replace",
            Self::Dispose => "dispose",
            Self::GetCurrent => "get-current",
            Self::GetOutput => "get-output",
            Self::DeclareSource => "declare-source",
            Self::RemoveSource => "remove-source",
            Self::DeclareFrame => "declare-frame",
            Self::RemoveFrame => "remove-frame",
            Self::DeclareObservation => "declare-observation",
            Self::RemoveObservation => "remove-observation",
            Self::SetOrientation => "set-orientation",
            Self::SetGravity => "set-gravity",
            Self::SetNominalScale => "set-nominal-scale",
            Self::SetBodyProfile => "set-body-profile",
            Self::SetRouteBoundaries => "set-route-boundaries",
        }
    }
}

/// A kebab-case rejection code.
/// Frame pairs separate missing and retained removal markers. Revision pairs
/// separate future and superseded numbers.
/// Capacity variants report source, frame, or observation registry limits.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    SessionExists,
    NoSession,
    SessionMismatch,
    InvalidSessionId,
    WorkerError,
    InvalidRequest,
    InvalidValue,
    DuplicateRequest,
    StaleRequest,
    StaleRevision,
    DuplicateFrame,
    StaleFrameSequence,
    ReferenceInUse,
    UnknownSource,
    ReleasedSource,
    /// The frame was never declared or its release history was evicted.
    UnknownFrame,
    /// The frame was explicitly removed and its marker is retained.
    ReleasedFrame,
    UnknownObservation,
    ReleasedObservation,
    /// The output revision number is above the current kind sequence.
    UnknownRevision,
    /// The output revision was superseded by a newer kind revision.
    RevisionReleased,
    SourceCapacity,
    FrameCapacity,
    ObservationCapacity,
    IdExhausted,
}

impl ErrorCode {
    pub fn name(self) -> &'static str {
        match self {
            Self::SessionExists => "session-exists",
            Self::NoSession => "no-session",
            Self::SessionMismatch => "session-mismatch",
            Self::InvalidSessionId => "invalid-session-id",
            Self::WorkerError => "worker-error",
            Self::InvalidRequest => "invalid-request",
            Self::InvalidValue => "invalid-value",
            Self::DuplicateRequest => "duplicate-request",
            Self::StaleRequest => "stale-request",
            Self::StaleRevision => "stale-revision",
            Self::DuplicateFrame => "duplicate-frame",
            Self::StaleFrameSequence => "stale-frame-sequence",
            Self::ReferenceInUse => "reference-in-use",
            Self::UnknownSource => "unknown-source",
            Self::ReleasedSource => "released-source",
            Self::UnknownFrame => "unknown-frame",
            Self::ReleasedFrame => "released-frame",
            Self::UnknownObservation => "unknown-observation",
            Self::ReleasedObservation => "released-observation",
            Self::UnknownRevision => "unknown-revision",
            Self::RevisionReleased => "revision-released",
            Self::SourceCapacity => "source-capacity",
            Self::FrameCapacity => "frame-capacity",
            Self::ObservationCapacity => "observation-capacity",
            Self::IdExhausted => "id-exhausted",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::SessionExists => "An analysis session is already active",
            Self::NoSession => "No analysis session is active",
            Self::SessionMismatch => "The session ID does not match the active session",
            Self::InvalidSessionId => "The session ID is not a canonical positive u64 decimal",
            Self::WorkerError => "The worker could not execute the operation",
            Self::InvalidRequest => "The request command does not match the protocol schema",
            Self::InvalidValue => "A command value is outside its allowed domain",
            Self::DuplicateRequest => "The request ID was already used",
            Self::StaleRequest => "The request ID is below the accepted high-water mark",
            Self::StaleRevision => {
                "The expected session revision does not match the current revision"
            }
            Self::DuplicateFrame => "A frame with this source sequence is already declared",
            Self::StaleFrameSequence => {
                "The frame source sequence is at or below the admitted high-water mark"
            }
            Self::ReferenceInUse => "The record still has dependent records",
            Self::UnknownSource => "The source was not allocated",
            Self::ReleasedSource => "The source was released",
            Self::UnknownFrame => "The frame is not declared or its release history was evicted",
            Self::ReleasedFrame => "The frame was explicitly removed",
            Self::UnknownObservation => "The observation was not allocated",
            Self::ReleasedObservation => "The observation was released",
            Self::UnknownRevision => {
                "The output revision number is above the current kind sequence"
            }
            Self::RevisionReleased => "The output revision was superseded",
            Self::SourceCapacity => "The maximum number of current sources is reached",
            Self::FrameCapacity => "The maximum number of current frames is reached",
            Self::ObservationCapacity => "The maximum number of current observations is reached",
            Self::IdExhausted => "The next domain identifier or revision is not available",
        }
    }

    fn from_domain(error: DomainError) -> Self {
        match error {
            DomainError::ActiveSession => Self::SessionExists,
            DomainError::NoActiveSession => Self::NoSession,
            DomainError::SessionMismatch => Self::SessionMismatch,
            DomainError::StaleRevision => Self::StaleRevision,
            DomainError::DuplicateFrame => Self::DuplicateFrame,
            DomainError::StaleFrameSequence => Self::StaleFrameSequence,
            DomainError::ReferenceInUse => Self::ReferenceInUse,
            DomainError::UnknownSource => Self::UnknownSource,
            DomainError::ReleasedSource => Self::ReleasedSource,
            DomainError::UnknownFrame => Self::UnknownFrame,
            DomainError::ReleasedFrame => Self::ReleasedFrame,
            DomainError::UnknownObservation => Self::UnknownObservation,
            DomainError::ReleasedObservation => Self::ReleasedObservation,
            DomainError::UnknownRevision => Self::UnknownRevision,
            DomainError::RevisionReleased => Self::RevisionReleased,
            DomainError::SourceCapacity => Self::SourceCapacity,
            DomainError::FrameCapacity => Self::FrameCapacity,
            DomainError::ObservationCapacity => Self::ObservationCapacity,
            DomainError::IdExhausted => Self::IdExhausted,
            DomainError::InvalidValue => Self::InvalidValue,
            DomainError::InvalidSessionId => Self::InvalidSessionId,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeclarationKindDto {
    Evidence,
    Orientation,
    Gravity,
    NominalScale,
    BodyProfile,
    RouteBoundaries,
}

impl From<DeclarationKind> for DeclarationKindDto {
    fn from(kind: DeclarationKind) -> Self {
        match kind {
            DeclarationKind::Evidence => Self::Evidence,
            DeclarationKind::Orientation => Self::Orientation,
            DeclarationKind::Gravity => Self::Gravity,
            DeclarationKind::NominalScale => Self::NominalScale,
            DeclarationKind::BodyProfile => Self::BodyProfile,
            DeclarationKind::RouteBoundaries => Self::RouteBoundaries,
        }
    }
}

impl DeclarationKindDto {
    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "evidence" => Self::Evidence,
            "orientation" => Self::Orientation,
            "gravity" => Self::Gravity,
            "nominal-scale" => Self::NominalScale,
            "body-profile" => Self::BodyProfile,
            "route-boundaries" => Self::RouteBoundaries,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum OriginDto {
    #[serde(rename = "user-declared")]
    UserDeclared,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BindingDto {
    #[serde(rename = "deferred")]
    Deferred,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SourceKindDto {
    #[serde(rename = "recorded-video")]
    RecordedVideo,
    #[serde(rename = "synthetic")]
    Synthetic,
}

impl From<SourceKind> for SourceKindDto {
    fn from(kind: SourceKind) -> Self {
        match kind {
            SourceKind::RecordedVideo => Self::RecordedVideo,
            SourceKind::Synthetic => Self::Synthetic,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum OperationEnvelopeTag {
    #[serde(rename = "operation")]
    Operation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AcceptedType {
    #[serde(rename = "accepted")]
    Accepted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ReadyType {
    #[serde(rename = "ready")]
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum InitializationErrorType {
    #[serde(rename = "initialization-error")]
    InitializationError,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RejectedType {
    #[serde(rename = "rejected")]
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OperationRequest {
    #[serde(rename = "type")]
    pub request_type: OperationEnvelopeTag,
    #[serde(rename = "requestId")]
    pub request_id: RequestId,
    pub command: CommandDto,
}

impl OperationRequest {
    pub fn new(request_id: RequestId, command: CommandDto) -> Self {
        Self {
            request_type: OperationEnvelopeTag::Operation,
            request_id,
            command,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "operation", rename_all = "kebab-case")]
pub enum CommandDto {
    Create,
    Replace {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
    },
    Dispose {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
    },
    GetCurrent {
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    GetOutput {
        #[serde(rename = "sessionId")]
        session_id: String,
        revision: RevisionIdDto,
    },
    DeclareSource {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: DeclareSourceInputDto,
    },
    RemoveSource {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: RemoveSourceInputDto,
    },
    DeclareFrame {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: DeclareFrameInputDto,
    },
    RemoveFrame {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: RemoveFrameInputDto,
    },
    DeclareObservation {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: DeclareObservationInputDto,
    },
    RemoveObservation {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: RemoveObservationInputDto,
    },
    SetOrientation {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: OrientationDto,
    },
    SetGravity {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: GravityDto,
    },
    SetNominalScale {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: NominalScaleDto,
    },
    SetBodyProfile {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: BodyProfileDto,
    },
    SetRouteBoundaries {
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(rename = "expectedRevision")]
        expected_revision: String,
        input: RouteBoundariesDto,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareSourceInputDto {
    pub kind: SourceKindDto,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveSourceInputDto {
    #[serde(rename = "sourceId")]
    pub source_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareFrameInputDto {
    #[serde(rename = "sourceId")]
    pub source_id: String,
    #[serde(rename = "sourceSequence")]
    pub source_sequence: String,
    #[serde(rename = "timestampMicroseconds")]
    pub timestamp_microseconds: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveFrameInputDto {
    #[serde(rename = "frameId")]
    pub frame_id: FrameIdDto,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeclareObservationInputDto {
    #[serde(rename = "frameId")]
    pub frame_id: FrameIdDto,
    pub region: RegionDto,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveObservationInputDto {
    #[serde(rename = "observationId")]
    pub observation_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameIdDto {
    #[serde(rename = "sourceId")]
    pub source_id: String,
    #[serde(rename = "sourceSequence")]
    pub source_sequence: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionDto {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionIdDto {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub kind: DeclarationKindDto,
    pub number: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneReferenceDto {
    pub binding: BindingDto,
    #[serde(rename = "sceneId")]
    pub scene_id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteReferenceDto {
    pub binding: BindingDto,
    #[serde(rename = "routeId")]
    pub route_id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum OrientationDto {
    Unknown,
    Declared {
        scene: SceneReferenceDto,
        up: [f64; 3],
        forward: [f64; 3],
        origin: OriginDto,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum GravityDto {
    Unknown,
    Declared {
        scene: SceneReferenceDto,
        down: [f64; 3],
        origin: OriginDto,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum NominalScaleDto {
    Undeclared,
    Declared {
        scene: SceneReferenceDto,
        #[serde(rename = "sceneUnitsPerNominalUnit")]
        scene_units_per_nominal_unit: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum BodyProfileDto {
    Undeclared,
    Declared {
        scene: SceneReferenceDto,
        #[serde(rename = "shoulderWidth")]
        shoulder_width: f64,
        #[serde(rename = "hipWidth")]
        hip_width: f64,
        #[serde(rename = "torsoLength")]
        torso_length: f64,
        #[serde(rename = "armReach")]
        arm_reach: f64,
        #[serde(rename = "legReach")]
        leg_reach: f64,
        #[serde(rename = "centerOfMassAboveHip")]
        center_of_mass_above_hip: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteBoundariesDto {
    pub route: Option<RouteReferenceDto>,
    pub start: StartDto,
    pub goal: GoalDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum StartDto {
    Unresolved,
    Declared { limbs: StartLimbsDto },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartLimbsDto {
    #[serde(rename = "leftHand")]
    pub left_hand: Vec<ContactDto>,
    #[serde(rename = "rightHand")]
    pub right_hand: Vec<ContactDto>,
    #[serde(rename = "leftFoot")]
    pub left_foot: Vec<ContactDto>,
    #[serde(rename = "rightFoot")]
    pub right_foot: Vec<ContactDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum GoalDto {
    Unresolved,
    TopOut,
    RequiredSupports { limbs: GoalLimbsDto },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalLimbsDto {
    #[serde(rename = "leftHand")]
    pub left_hand: Option<Vec<ContactDto>>,
    #[serde(rename = "rightHand")]
    pub right_hand: Option<Vec<ContactDto>>,
    #[serde(rename = "leftFoot")]
    pub left_foot: Option<Vec<ContactDto>>,
    #[serde(rename = "rightFoot")]
    pub right_foot: Option<Vec<ContactDto>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ContactDto {
    OffWall,
    Hold {
        #[serde(rename = "holdId")]
        hold_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDto {
    #[serde(rename = "sourceId")]
    pub source_id: String,
    pub kind: SourceKindDto,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDto {
    #[serde(rename = "frameId")]
    pub frame_id: FrameIdDto,
    #[serde(rename = "timestampMicroseconds")]
    pub timestamp_microseconds: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationDto {
    #[serde(rename = "observationId")]
    pub observation_id: String,
    #[serde(rename = "frameId")]
    pub frame_id: FrameIdDto,
    pub region: RegionDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DeclarationDto {
    Evidence {
        sources: Vec<SourceDto>,
        frames: Vec<FrameDto>,
        observations: Vec<ObservationDto>,
    },
    Orientation(OrientationDto),
    Gravity(GravityDto),
    NominalScale(NominalScaleDto),
    BodyProfile(BodyProfileDto),
    RouteBoundaries(RouteBoundariesDto),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputDto {
    pub revision: RevisionIdDto,
    pub parent: Option<RevisionIdDto>,
    pub declaration: DeclarationDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotDto {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "sessionRevision")]
    pub session_revision: String,
    pub outputs: Vec<OutputDto>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ResultDto {
    Snapshot {
        snapshot: SnapshotDto,
    },
    Replaced {
        #[serde(rename = "replacedSessionId")]
        replaced_session_id: String,
        snapshot: SnapshotDto,
    },
    Disposed {
        #[serde(rename = "disposedSessionId")]
        disposed_session_id: String,
    },
    Changed {
        change: DeclarationKindDto,
        snapshot: SnapshotDto,
    },
    Output {
        change: DeclarationKindDto,
        output: OutputDto,
        snapshot: SnapshotDto,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedResponse {
    #[serde(rename = "type")]
    pub response_type: AcceptedType,
    #[serde(rename = "requestId")]
    pub request_id: RequestId,
    pub operation: Operation,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "sessionRevision")]
    pub session_revision: String,
    pub result: ResultDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejectedResponse {
    #[serde(rename = "type")]
    pub response_type: RejectedType,
    #[serde(rename = "requestId")]
    pub request_id: RequestId,
    pub operation: Option<Operation>,
    pub code: ErrorCode,
    pub message: String,
    #[serde(rename = "sessionId")]
    pub session_id: Option<String>,
    #[serde(rename = "currentRevision")]
    pub current_revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyResponse {
    #[serde(rename = "type")]
    pub response_type: ReadyType,
}

impl ReadyResponse {
    pub fn new() -> Self {
        Self {
            response_type: ReadyType::Ready,
        }
    }
}

impl Default for ReadyResponse {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitializationErrorResponse {
    #[serde(rename = "type")]
    pub response_type: InitializationErrorType,
    pub message: String,
}

impl InitializationErrorResponse {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            response_type: InitializationErrorType::InitializationError,
            message: message.into(),
        }
    }
}

/// Owns one `SessionOwner` and correlates JSON request text by request ID.
///
/// Unidentifiable envelopes return `Err(ProtocolError)` without response text
/// or high-water advancement. These include bad JSON, non-object values, wrong
/// `type`, missing or invalid `requestId`, JSON numbers outside the finite `f64`
/// range, and text over 1,048,576 UTF-8 bytes.
///
/// The first identified ID above the high-water mark advances it before command
/// decoding or domain execution. Malformed commands and domain rejections
/// consume that ID. An ID equal to the mark returns `duplicate-request`; a lower
/// ID returns `stale-request`. Neither rejection advances the mark.
/// Accepted and rejected commands return correlated JSON text in `Ok`.
pub struct ProtocolHandler {
    owner: SessionOwner,
    request_high_water: u64,
}

impl ProtocolHandler {
    /// Creates a handler with no session and a zero request high-water mark.
    pub fn new() -> Self {
        Self {
            owner: SessionOwner::new(),
            request_high_water: 0,
        }
    }

    /// Returns the owned session owner for native queries.
    pub fn owner(&self) -> &SessionOwner {
        &self.owner
    }

    /// Handles one JSON request string under the correlation contract above.
    /// Returns response JSON text or `Err(ProtocolError)` for an unidentifiable envelope.
    pub fn handle(&mut self, request: &str) -> Result<String, ProtocolError> {
        if request.len() > MAX_REQUEST_BYTES {
            return Err(ProtocolError);
        }
        let value: Value = serde_json::from_str(request).map_err(|_| ProtocolError)?;
        let Some(object) = value.as_object() else {
            return Err(ProtocolError);
        };
        if object.get("type").and_then(Value::as_str) != Some("operation") {
            return Err(ProtocolError);
        }
        let Some(request_id) = object.get("requestId").and_then(parse_request_id_value) else {
            return Err(ProtocolError);
        };
        if request_id == self.request_high_water {
            return Ok(self.rejection(request_id, None, ErrorCode::DuplicateRequest));
        }
        if request_id < self.request_high_water {
            return Ok(self.rejection(request_id, None, ErrorCode::StaleRequest));
        }
        self.request_high_water = request_id;

        let command_value = object.get("command");
        let operation_hint = command_value.and_then(extract_operation);
        if object.len() != 3
            || !object.contains_key("type")
            || !object.contains_key("requestId")
            || !object.contains_key("command")
        {
            return Ok(self.rejection(request_id, operation_hint, ErrorCode::InvalidRequest));
        }
        let command_value = command_value.expect("envelope contains command");
        let command = match decode_command(command_value) {
            Ok(command) => command,
            Err(error) => return Ok(self.rejection(request_id, operation_hint, error.code)),
        };
        let operation = command.operation();
        let body = match execute(&mut self.owner, command) {
            Ok(body) => body,
            Err(code) => return Ok(self.rejection(request_id, Some(operation), code)),
        };
        let response = AcceptedResponse {
            response_type: AcceptedType::Accepted,
            request_id: RequestId::new(request_id).expect("validated request ID"),
            operation,
            session_id: body.session_id.to_string(),
            session_revision: body.session_revision.to_string(),
            result: body.result,
        };
        Ok(serde_json::to_string(&response).expect("accepted response serializes"))
    }

    #[cfg(test)]
    pub(crate) fn set_request_high_water(&mut self, value: u64) {
        self.request_high_water = value;
    }

    fn rejection(&self, request_id: u64, operation: Option<Operation>, code: ErrorCode) -> String {
        let (session_id, current_revision) = match self.owner.active_session_info() {
            Some((session_id, revision)) => {
                (Some(session_id.to_string()), Some(revision.to_string()))
            }
            None => (None, None),
        };
        let response = RejectedResponse {
            response_type: RejectedType::Rejected,
            request_id: RequestId::new(request_id).expect("validated request ID"),
            operation,
            code,
            message: code.message().to_owned(),
            session_id,
            current_revision,
        };
        serde_json::to_string(&response).expect("rejected response serializes")
    }
}

impl Default for ProtocolHandler {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_request_id_value(value: &Value) -> Option<u64> {
    let number = value.as_number()?;
    let id = number.as_u64()?;
    RequestId::new(id).ok().map(RequestId::get)
}

fn extract_operation(value: &Value) -> Option<Operation> {
    let map = value.as_object()?;
    let operation = map.get("operation")?.as_str()?;
    Operation::parse(operation)
}

#[derive(Clone, Copy)]
struct DecodeError {
    code: ErrorCode,
}

const fn invalid_request() -> DecodeError {
    DecodeError {
        code: ErrorCode::InvalidRequest,
    }
}

const fn invalid_value() -> DecodeError {
    DecodeError {
        code: ErrorCode::InvalidValue,
    }
}

const fn invalid_session_id() -> DecodeError {
    DecodeError {
        code: ErrorCode::InvalidSessionId,
    }
}

fn as_object(value: &Value) -> Result<&Map<String, Value>, DecodeError> {
    value.as_object().ok_or_else(invalid_request)
}

fn require_keys(map: &Map<String, Value>, keys: &[&str]) -> Result<(), DecodeError> {
    if map.len() != keys.len() || !keys.iter().all(|key| map.contains_key(*key)) {
        return Err(invalid_request());
    }
    Ok(())
}

fn field<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Value, DecodeError> {
    map.get(key).ok_or_else(invalid_request)
}

fn expect_string<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a str, DecodeError> {
    field(map, key)?.as_str().ok_or_else(invalid_request)
}

fn expect_tag(map: &Map<String, Value>, key: &str, expected: &str) -> Result<(), DecodeError> {
    if expect_string(map, key)? == expected {
        Ok(())
    } else {
        Err(invalid_request())
    }
}

fn parse_session_id_value(value: &Value) -> Result<SessionId, DecodeError> {
    let string = value.as_str().ok_or_else(invalid_request)?;
    parse_canonical_positive_u64(string)
        .map(SessionId::from_parts)
        .map_err(|()| invalid_session_id())
}

fn parse_session_id_field(map: &Map<String, Value>, key: &str) -> Result<SessionId, DecodeError> {
    parse_session_id_value(field(map, key)?)
}

fn parse_source_id_field(map: &Map<String, Value>, key: &str) -> Result<SourceId, DecodeError> {
    let string = expect_string(map, key)?;
    parse_canonical_positive_u64(string)
        .map(SourceId::from_parts)
        .map_err(|()| invalid_value())
}

fn parse_observation_id_field(
    map: &Map<String, Value>,
    key: &str,
) -> Result<ObservationId, DecodeError> {
    let string = expect_string(map, key)?;
    parse_canonical_positive_u64(string)
        .map(ObservationId::from_parts)
        .map_err(|()| invalid_value())
}

fn parse_positive_u64_string(value: &str) -> Result<u64, DecodeError> {
    parse_canonical_positive_u64(value).map_err(|()| invalid_value())
}

fn parse_positive_u64_field(map: &Map<String, Value>, key: &str) -> Result<u64, DecodeError> {
    parse_positive_u64_string(expect_string(map, key)?)
}

fn parse_signed_i64_field(map: &Map<String, Value>, key: &str) -> Result<i64, DecodeError> {
    parse_canonical_signed_i64(expect_string(map, key)?).map_err(|()| invalid_value())
}

fn parse_u32_json(value: &Value, positive: bool) -> Result<u32, DecodeError> {
    let Some(number) = value.as_number() else {
        return Err(invalid_request());
    };
    let parsed = if let Some(unsigned) = number.as_u64() {
        if unsigned > u64::from(u32::MAX) {
            return Err(invalid_value());
        }
        unsigned
    } else if number.as_i64().is_some() {
        return Err(invalid_value());
    } else if let Some(float) = number.as_f64() {
        if !float.is_finite() || float.fract() != 0.0 || float < 0.0 || float > f64::from(u32::MAX)
        {
            return Err(invalid_value());
        }
        float as u64
    } else {
        return Err(invalid_value());
    };
    if positive && parsed == 0 {
        return Err(invalid_value());
    }
    Ok(parsed as u32)
}

fn parse_u32_field(
    map: &Map<String, Value>,
    key: &str,
    positive: bool,
) -> Result<u32, DecodeError> {
    parse_u32_json(field(map, key)?, positive)
}

fn parse_f64_json(value: &Value) -> Result<f64, DecodeError> {
    let Some(number) = value.as_number() else {
        return Err(invalid_request());
    };
    let Some(float) = number.as_f64() else {
        return Err(invalid_value());
    };
    if float.is_finite() {
        Ok(float)
    } else {
        Err(invalid_value())
    }
}

fn parse_f64_field(map: &Map<String, Value>, key: &str) -> Result<f64, DecodeError> {
    parse_f64_json(field(map, key)?)
}

fn parse_vector(value: &Value) -> Result<[f64; 3], DecodeError> {
    let array = value.as_array().ok_or_else(invalid_request)?;
    if array.len() != 3 {
        return Err(invalid_request());
    }
    let mut vector = [0.0; 3];
    for (index, component) in array.iter().enumerate() {
        vector[index] = parse_f64_json(component)?;
    }
    Ok(vector)
}

fn parse_scene_id_value(value: &Value) -> Result<SceneId, DecodeError> {
    let string = value.as_str().ok_or_else(invalid_request)?;
    SceneId::parse(string).map_err(|_| invalid_value())
}

fn parse_scene_reference(value: &Value) -> Result<SceneReference, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["binding", "sceneId", "revision"])?;
    expect_tag(map, "binding", "deferred")?;
    let scene_id = parse_scene_id_value(field(map, "sceneId")?)?;
    let revision_string = expect_string(map, "revision")?;
    let revision = DeferredRevision::parse(revision_string).map_err(|_| invalid_value())?;
    Ok(SceneReference::new(scene_id, revision))
}

fn parse_route_reference(value: &Value) -> Result<RouteReference, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["binding", "routeId", "revision"])?;
    expect_tag(map, "binding", "deferred")?;
    let route_id_string = expect_string(map, "routeId")?;
    let route_id = RouteId::parse(route_id_string).map_err(|_| invalid_value())?;
    let revision_string = expect_string(map, "revision")?;
    let revision = DeferredRevision::parse(revision_string).map_err(|_| invalid_value())?;
    Ok(RouteReference::new(route_id, revision))
}

fn parse_source_kind_tag(value: &str) -> Result<SourceKind, DecodeError> {
    match value {
        "recorded-video" => Ok(SourceKind::RecordedVideo),
        "synthetic" => Ok(SourceKind::Synthetic),
        _ => Err(invalid_request()),
    }
}

fn parse_orientation(value: &Value) -> Result<Orientation, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    let orientation = match status {
        "unknown" => {
            require_keys(map, &["status"])?;
            Orientation::Unknown
        }
        "declared" => {
            require_keys(map, &["status", "scene", "up", "forward", "origin"])?;
            let scene = parse_scene_reference(field(map, "scene")?)?;
            let up = parse_vector(field(map, "up")?)?;
            let forward = parse_vector(field(map, "forward")?)?;
            expect_tag(map, "origin", "user-declared")?;
            Orientation::Declared {
                scene,
                up,
                forward,
                origin: crate::Origin::UserDeclared,
            }
        }
        _ => return Err(invalid_request()),
    };
    crate::domain::validate_orientation(&orientation).map_err(|_| invalid_value())?;
    Ok(orientation)
}

fn parse_gravity(value: &Value) -> Result<Gravity, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    let gravity = match status {
        "unknown" => {
            require_keys(map, &["status"])?;
            Gravity::Unknown
        }
        "declared" => {
            require_keys(map, &["status", "scene", "down", "origin"])?;
            let scene = parse_scene_reference(field(map, "scene")?)?;
            let down = parse_vector(field(map, "down")?)?;
            expect_tag(map, "origin", "user-declared")?;
            Gravity::Declared {
                scene,
                down,
                origin: crate::Origin::UserDeclared,
            }
        }
        _ => return Err(invalid_request()),
    };
    crate::domain::validate_gravity(&gravity).map_err(|_| invalid_value())?;
    Ok(gravity)
}

fn parse_nominal_scale(value: &Value) -> Result<NominalScale, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    let scale = match status {
        "undeclared" => {
            require_keys(map, &["status"])?;
            NominalScale::Undeclared
        }
        "declared" => {
            require_keys(map, &["status", "scene", "sceneUnitsPerNominalUnit"])?;
            let scene = parse_scene_reference(field(map, "scene")?)?;
            let scene_units_per_nominal_unit = parse_f64_field(map, "sceneUnitsPerNominalUnit")?;
            NominalScale::Declared {
                scene,
                scene_units_per_nominal_unit,
            }
        }
        _ => return Err(invalid_request()),
    };
    crate::domain::validate_nominal_scale(&scale).map_err(|_| invalid_value())?;
    Ok(scale)
}

fn parse_body_profile(value: &Value) -> Result<BodyProfile, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    let profile = match status {
        "undeclared" => {
            require_keys(map, &["status"])?;
            BodyProfile::Undeclared
        }
        "declared" => {
            require_keys(
                map,
                &[
                    "status",
                    "scene",
                    "shoulderWidth",
                    "hipWidth",
                    "torsoLength",
                    "armReach",
                    "legReach",
                    "centerOfMassAboveHip",
                ],
            )?;
            let scene = parse_scene_reference(field(map, "scene")?)?;
            BodyProfile::Declared {
                scene,
                shoulder_width: parse_f64_field(map, "shoulderWidth")?,
                hip_width: parse_f64_field(map, "hipWidth")?,
                torso_length: parse_f64_field(map, "torsoLength")?,
                arm_reach: parse_f64_field(map, "armReach")?,
                leg_reach: parse_f64_field(map, "legReach")?,
                center_of_mass_above_hip: parse_f64_field(map, "centerOfMassAboveHip")?,
            }
        }
        _ => return Err(invalid_request()),
    };
    crate::domain::validate_body_profile(&profile).map_err(|_| invalid_value())?;
    Ok(profile)
}

fn parse_contact(value: &Value) -> Result<Contact, DecodeError> {
    let map = as_object(value)?;
    let kind = expect_string(map, "kind")?;
    match kind {
        "off-wall" => {
            require_keys(map, &["kind"])?;
            Ok(Contact::OffWall)
        }
        "hold" => {
            require_keys(map, &["kind", "holdId"])?;
            let hold_id_string = expect_string(map, "holdId")?;
            let hold_id = HoldId::parse(hold_id_string).map_err(|_| invalid_value())?;
            Ok(Contact::Hold(hold_id))
        }
        _ => Err(invalid_request()),
    }
}

fn parse_contact_array(value: &Value) -> Result<Vec<Contact>, DecodeError> {
    let array = value.as_array().ok_or_else(invalid_request)?;
    array.iter().map(parse_contact).collect()
}

fn parse_start(value: &Value) -> Result<Start, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    match status {
        "unresolved" => {
            require_keys(map, &["status"])?;
            Ok(Start::Unresolved)
        }
        "declared" => {
            require_keys(map, &["status", "limbs"])?;
            let limbs = as_object(field(map, "limbs")?)?;
            require_keys(limbs, &["leftHand", "rightHand", "leftFoot", "rightFoot"])?;
            Ok(Start::Declared(StartLimbs {
                left_hand: parse_contact_array(field(limbs, "leftHand")?)?,
                right_hand: parse_contact_array(field(limbs, "rightHand")?)?,
                left_foot: parse_contact_array(field(limbs, "leftFoot")?)?,
                right_foot: parse_contact_array(field(limbs, "rightFoot")?)?,
            }))
        }
        _ => Err(invalid_request()),
    }
}

fn parse_optional_contact_array(value: &Value) -> Result<Option<Vec<Contact>>, DecodeError> {
    if value.is_null() {
        Ok(None)
    } else {
        parse_contact_array(value).map(Some)
    }
}

fn parse_goal(value: &Value) -> Result<Goal, DecodeError> {
    let map = as_object(value)?;
    let status = expect_string(map, "status")?;
    match status {
        "unresolved" => {
            require_keys(map, &["status"])?;
            Ok(Goal::Unresolved)
        }
        "top-out" => {
            require_keys(map, &["status"])?;
            Ok(Goal::TopOut)
        }
        "required-supports" => {
            require_keys(map, &["status", "limbs"])?;
            let limbs = as_object(field(map, "limbs")?)?;
            require_keys(limbs, &["leftHand", "rightHand", "leftFoot", "rightFoot"])?;
            Ok(Goal::RequiredSupports(GoalLimbs {
                left_hand: parse_optional_contact_array(field(limbs, "leftHand")?)?,
                right_hand: parse_optional_contact_array(field(limbs, "rightHand")?)?,
                left_foot: parse_optional_contact_array(field(limbs, "leftFoot")?)?,
                right_foot: parse_optional_contact_array(field(limbs, "rightFoot")?)?,
            }))
        }
        _ => Err(invalid_request()),
    }
}

fn parse_route_boundaries(value: &Value) -> Result<RouteBoundaries, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["route", "start", "goal"])?;
    let route_value = field(map, "route")?;
    let route = if route_value.is_null() {
        None
    } else {
        Some(parse_route_reference(route_value)?)
    };
    let start = parse_start(field(map, "start")?)?;
    let goal = parse_goal(field(map, "goal")?)?;
    let boundaries = RouteBoundaries { route, start, goal };
    crate::domain::validate_route_boundaries(&boundaries).map_err(|_| invalid_value())?;
    Ok(boundaries)
}

fn parse_frame_id_value(value: &Value) -> Result<FrameId, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["sourceId", "sourceSequence"])?;
    let source_id_string = expect_string(map, "sourceId")?;
    let source_id = parse_canonical_positive_u64(source_id_string)
        .map(SourceId::from_parts)
        .map_err(|()| invalid_value())?;
    let source_sequence = parse_positive_u64_field(map, "sourceSequence")?;
    Ok(FrameId::from_parts(source_id, source_sequence))
}

fn parse_region_value(value: &Value) -> Result<Region, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["x", "y", "width", "height"])?;
    let x = parse_u32_field(map, "x", false)?;
    let y = parse_u32_field(map, "y", false)?;
    let width = parse_u32_field(map, "width", true)?;
    let height = parse_u32_field(map, "height", true)?;
    Region::new(x, y, width, height).map_err(|_| invalid_value())
}

fn parse_revision_id(value: &Value) -> Result<RevisionId, DecodeError> {
    let map = as_object(value)?;
    require_keys(map, &["sessionId", "kind", "number"])?;
    let session_id = parse_session_id_field(map, "sessionId")?;
    let kind_string = expect_string(map, "kind")?;
    let kind = DeclarationKindDto::parse(kind_string).ok_or_else(invalid_request)?;
    let number = parse_positive_u64_field(map, "number")?;
    let kind = match kind {
        DeclarationKindDto::Evidence => DeclarationKind::Evidence,
        DeclarationKindDto::Orientation => DeclarationKind::Orientation,
        DeclarationKindDto::Gravity => DeclarationKind::Gravity,
        DeclarationKindDto::NominalScale => DeclarationKind::NominalScale,
        DeclarationKindDto::BodyProfile => DeclarationKind::BodyProfile,
        DeclarationKindDto::RouteBoundaries => DeclarationKind::RouteBoundaries,
    };
    RevisionId::new(session_id, kind, number).map_err(|_| invalid_value())
}

enum DecodedCommand {
    Create,
    Replace {
        session_id: SessionId,
        expected_revision: u64,
    },
    Dispose {
        session_id: SessionId,
        expected_revision: u64,
    },
    GetCurrent {
        session_id: SessionId,
    },
    GetOutput {
        session_id: SessionId,
        revision: RevisionId,
    },
    DeclareSource {
        session_id: SessionId,
        expected_revision: u64,
        kind: SourceKind,
        name: String,
    },
    RemoveSource {
        session_id: SessionId,
        expected_revision: u64,
        source_id: SourceId,
    },
    DeclareFrame {
        session_id: SessionId,
        expected_revision: u64,
        source_id: SourceId,
        source_sequence: u64,
        timestamp_microseconds: i64,
        width: u32,
        height: u32,
    },
    RemoveFrame {
        session_id: SessionId,
        expected_revision: u64,
        frame_id: FrameId,
    },
    DeclareObservation {
        session_id: SessionId,
        expected_revision: u64,
        frame_id: FrameId,
        region: Region,
    },
    RemoveObservation {
        session_id: SessionId,
        expected_revision: u64,
        observation_id: ObservationId,
    },
    SetOrientation {
        session_id: SessionId,
        expected_revision: u64,
        orientation: Orientation,
    },
    SetGravity {
        session_id: SessionId,
        expected_revision: u64,
        gravity: Gravity,
    },
    SetNominalScale {
        session_id: SessionId,
        expected_revision: u64,
        scale: NominalScale,
    },
    SetBodyProfile {
        session_id: SessionId,
        expected_revision: u64,
        profile: BodyProfile,
    },
    SetRouteBoundaries {
        session_id: SessionId,
        expected_revision: u64,
        route_boundaries: RouteBoundaries,
    },
}

impl DecodedCommand {
    fn operation(&self) -> Operation {
        match self {
            Self::Create => Operation::Create,
            Self::Replace { .. } => Operation::Replace,
            Self::Dispose { .. } => Operation::Dispose,
            Self::GetCurrent { .. } => Operation::GetCurrent,
            Self::GetOutput { .. } => Operation::GetOutput,
            Self::DeclareSource { .. } => Operation::DeclareSource,
            Self::RemoveSource { .. } => Operation::RemoveSource,
            Self::DeclareFrame { .. } => Operation::DeclareFrame,
            Self::RemoveFrame { .. } => Operation::RemoveFrame,
            Self::DeclareObservation { .. } => Operation::DeclareObservation,
            Self::RemoveObservation { .. } => Operation::RemoveObservation,
            Self::SetOrientation { .. } => Operation::SetOrientation,
            Self::SetGravity { .. } => Operation::SetGravity,
            Self::SetNominalScale { .. } => Operation::SetNominalScale,
            Self::SetBodyProfile { .. } => Operation::SetBodyProfile,
            Self::SetRouteBoundaries { .. } => Operation::SetRouteBoundaries,
        }
    }
}

fn parse_common_mutation(map: &Map<String, Value>) -> Result<(SessionId, u64), DecodeError> {
    Ok((
        parse_session_id_field(map, "sessionId")?,
        parse_positive_u64_field(map, "expectedRevision")?,
    ))
}

fn decode_command(value: &Value) -> Result<DecodedCommand, DecodeError> {
    let map = as_object(value)?;
    let operation = expect_string(map, "operation")?;
    let operation = Operation::parse(operation).ok_or_else(invalid_request)?;
    match operation {
        Operation::Create => {
            require_keys(map, &["operation"])?;
            Ok(DecodedCommand::Create)
        }
        Operation::Replace => {
            require_keys(map, &["operation", "sessionId", "expectedRevision"])?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::Replace {
                session_id,
                expected_revision,
            })
        }
        Operation::Dispose => {
            require_keys(map, &["operation", "sessionId", "expectedRevision"])?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::Dispose {
                session_id,
                expected_revision,
            })
        }
        Operation::GetCurrent => {
            require_keys(map, &["operation", "sessionId"])?;
            Ok(DecodedCommand::GetCurrent {
                session_id: parse_session_id_field(map, "sessionId")?,
            })
        }
        Operation::GetOutput => {
            require_keys(map, &["operation", "sessionId", "revision"])?;
            Ok(DecodedCommand::GetOutput {
                session_id: parse_session_id_field(map, "sessionId")?,
                revision: parse_revision_id(field(map, "revision")?)?,
            })
        }
        Operation::DeclareSource => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(input, &["kind", "name"])?;
            let kind = parse_source_kind_tag(expect_string(input, "kind")?)?;
            let name = expect_string(input, "name")?;
            if name.is_empty() || name.len() > 256 {
                return Err(invalid_value());
            }
            Ok(DecodedCommand::DeclareSource {
                session_id,
                expected_revision,
                kind,
                name: name.to_owned(),
            })
        }
        Operation::RemoveSource => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(input, &["sourceId"])?;
            let source_id = parse_source_id_field(input, "sourceId")?;
            Ok(DecodedCommand::RemoveSource {
                session_id,
                expected_revision,
                source_id,
            })
        }
        Operation::DeclareFrame => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(
                input,
                &[
                    "sourceId",
                    "sourceSequence",
                    "timestampMicroseconds",
                    "width",
                    "height",
                ],
            )?;
            Ok(DecodedCommand::DeclareFrame {
                session_id,
                expected_revision,
                source_id: parse_source_id_field(input, "sourceId")?,
                source_sequence: parse_positive_u64_field(input, "sourceSequence")?,
                timestamp_microseconds: parse_signed_i64_field(input, "timestampMicroseconds")?,
                width: parse_u32_field(input, "width", true)?,
                height: parse_u32_field(input, "height", true)?,
            })
        }
        Operation::RemoveFrame => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(input, &["frameId"])?;
            Ok(DecodedCommand::RemoveFrame {
                session_id,
                expected_revision,
                frame_id: parse_frame_id_value(field(input, "frameId")?)?,
            })
        }
        Operation::DeclareObservation => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(input, &["frameId", "region"])?;
            Ok(DecodedCommand::DeclareObservation {
                session_id,
                expected_revision,
                frame_id: parse_frame_id_value(field(input, "frameId")?)?,
                region: parse_region_value(field(input, "region")?)?,
            })
        }
        Operation::RemoveObservation => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            let input = as_object(field(map, "input")?)?;
            require_keys(input, &["observationId"])?;
            Ok(DecodedCommand::RemoveObservation {
                session_id,
                expected_revision,
                observation_id: parse_observation_id_field(input, "observationId")?,
            })
        }
        Operation::SetOrientation => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::SetOrientation {
                session_id,
                expected_revision,
                orientation: parse_orientation(field(map, "input")?)?,
            })
        }
        Operation::SetGravity => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::SetGravity {
                session_id,
                expected_revision,
                gravity: parse_gravity(field(map, "input")?)?,
            })
        }
        Operation::SetNominalScale => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::SetNominalScale {
                session_id,
                expected_revision,
                scale: parse_nominal_scale(field(map, "input")?)?,
            })
        }
        Operation::SetBodyProfile => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::SetBodyProfile {
                session_id,
                expected_revision,
                profile: parse_body_profile(field(map, "input")?)?,
            })
        }
        Operation::SetRouteBoundaries => {
            require_keys(
                map,
                &["operation", "sessionId", "expectedRevision", "input"],
            )?;
            let (session_id, expected_revision) = parse_common_mutation(map)?;
            Ok(DecodedCommand::SetRouteBoundaries {
                session_id,
                expected_revision,
                route_boundaries: parse_route_boundaries(field(map, "input")?)?,
            })
        }
    }
}

struct AcceptedBody {
    session_id: SessionId,
    session_revision: u64,
    result: ResultDto,
}

fn changed_body(outcome: crate::ChangedOutcome) -> Result<AcceptedBody, ErrorCode> {
    let snapshot = outcome.snapshot();
    Ok(AcceptedBody {
        session_id: snapshot.session_id(),
        session_revision: snapshot.session_revision(),
        result: ResultDto::Changed {
            change: DeclarationKindDto::from(outcome.change()),
            snapshot: SnapshotDto::from_domain(snapshot),
        },
    })
}

fn execute(owner: &mut SessionOwner, command: DecodedCommand) -> Result<AcceptedBody, ErrorCode> {
    match command {
        DecodedCommand::Create => {
            let snapshot = owner.create().map_err(ErrorCode::from_domain)?;
            Ok(AcceptedBody {
                session_id: snapshot.session_id(),
                session_revision: snapshot.session_revision(),
                result: ResultDto::Snapshot {
                    snapshot: SnapshotDto::from_domain(&snapshot),
                },
            })
        }
        DecodedCommand::Replace {
            session_id,
            expected_revision,
        } => {
            let outcome = owner
                .replace(session_id, expected_revision)
                .map_err(ErrorCode::from_domain)?;
            let snapshot = outcome.snapshot();
            Ok(AcceptedBody {
                session_id: snapshot.session_id(),
                session_revision: snapshot.session_revision(),
                result: ResultDto::Replaced {
                    replaced_session_id: outcome.replaced_session_id().to_string(),
                    snapshot: SnapshotDto::from_domain(snapshot),
                },
            })
        }
        DecodedCommand::Dispose {
            session_id,
            expected_revision,
        } => {
            let outcome = owner
                .dispose(session_id, expected_revision)
                .map_err(ErrorCode::from_domain)?;
            Ok(AcceptedBody {
                session_id: outcome.disposed_session_id(),
                session_revision: outcome.session_revision(),
                result: ResultDto::Disposed {
                    disposed_session_id: outcome.disposed_session_id().to_string(),
                },
            })
        }
        DecodedCommand::GetCurrent { session_id } => {
            let snapshot = owner
                .get_current(session_id)
                .map_err(ErrorCode::from_domain)?;
            Ok(AcceptedBody {
                session_id: snapshot.session_id(),
                session_revision: snapshot.session_revision(),
                result: ResultDto::Snapshot {
                    snapshot: SnapshotDto::from_domain(&snapshot),
                },
            })
        }
        DecodedCommand::GetOutput {
            session_id,
            revision,
        } => {
            let outcome = owner
                .get_output(session_id, revision)
                .map_err(ErrorCode::from_domain)?;
            let snapshot = outcome.snapshot();
            Ok(AcceptedBody {
                session_id: snapshot.session_id(),
                session_revision: snapshot.session_revision(),
                result: ResultDto::Output {
                    change: DeclarationKindDto::from(outcome.change()),
                    output: OutputDto::from_domain(outcome.output()),
                    snapshot: SnapshotDto::from_domain(snapshot),
                },
            })
        }
        DecodedCommand::DeclareSource {
            session_id,
            expected_revision,
            kind,
            name,
        } => changed_body(
            owner
                .declare_source(session_id, expected_revision, kind, &name)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::RemoveSource {
            session_id,
            expected_revision,
            source_id,
        } => changed_body(
            owner
                .remove_source(session_id, expected_revision, source_id)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::DeclareFrame {
            session_id,
            expected_revision,
            source_id,
            source_sequence,
            timestamp_microseconds,
            width,
            height,
        } => changed_body(
            owner
                .declare_frame(
                    session_id,
                    expected_revision,
                    source_id,
                    source_sequence,
                    timestamp_microseconds,
                    width,
                    height,
                )
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::RemoveFrame {
            session_id,
            expected_revision,
            frame_id,
        } => changed_body(
            owner
                .remove_frame(session_id, expected_revision, frame_id)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::DeclareObservation {
            session_id,
            expected_revision,
            frame_id,
            region,
        } => changed_body(
            owner
                .declare_observation(session_id, expected_revision, frame_id, region)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::RemoveObservation {
            session_id,
            expected_revision,
            observation_id,
        } => changed_body(
            owner
                .remove_observation(session_id, expected_revision, observation_id)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::SetOrientation {
            session_id,
            expected_revision,
            orientation,
        } => changed_body(
            owner
                .set_orientation(session_id, expected_revision, orientation)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::SetGravity {
            session_id,
            expected_revision,
            gravity,
        } => changed_body(
            owner
                .set_gravity(session_id, expected_revision, gravity)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::SetNominalScale {
            session_id,
            expected_revision,
            scale,
        } => changed_body(
            owner
                .set_nominal_scale(session_id, expected_revision, scale)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::SetBodyProfile {
            session_id,
            expected_revision,
            profile,
        } => changed_body(
            owner
                .set_body_profile(session_id, expected_revision, profile)
                .map_err(ErrorCode::from_domain)?,
        ),
        DecodedCommand::SetRouteBoundaries {
            session_id,
            expected_revision,
            route_boundaries,
        } => changed_body(
            owner
                .set_route_boundaries(session_id, expected_revision, route_boundaries)
                .map_err(ErrorCode::from_domain)?,
        ),
    }
}

impl RevisionIdDto {
    fn from_domain(revision: RevisionId) -> Self {
        Self {
            session_id: revision.session_id().to_string(),
            kind: DeclarationKindDto::from(revision.kind()),
            number: revision.number().to_string(),
        }
    }
}

impl FrameIdDto {
    fn from_domain(frame_id: FrameId) -> Self {
        Self {
            source_id: frame_id.source_id().to_string(),
            source_sequence: frame_id.source_sequence().to_string(),
        }
    }
}

impl RegionDto {
    fn from_domain(region: Region) -> Self {
        Self {
            x: region.x(),
            y: region.y(),
            width: region.width(),
            height: region.height(),
        }
    }
}

impl SceneReferenceDto {
    fn from_domain(reference: &SceneReference) -> Self {
        Self {
            binding: BindingDto::Deferred,
            scene_id: reference.scene_id().to_string(),
            revision: reference.revision().to_string(),
        }
    }
}

impl RouteReferenceDto {
    fn from_domain(reference: &RouteReference) -> Self {
        Self {
            binding: BindingDto::Deferred,
            route_id: reference.route_id().to_string(),
            revision: reference.revision().to_string(),
        }
    }
}

impl SourceDto {
    fn from_domain(source: &Source) -> Self {
        Self {
            source_id: source.source_id().to_string(),
            kind: SourceKindDto::from(source.kind()),
            name: source.name().to_owned(),
        }
    }
}

impl FrameDto {
    fn from_domain(frame: &Frame) -> Self {
        Self {
            frame_id: FrameIdDto::from_domain(frame.frame_id()),
            timestamp_microseconds: frame.timestamp_microseconds().to_string(),
            width: frame.width(),
            height: frame.height(),
        }
    }
}

impl ObservationDto {
    fn from_domain(observation: &Observation) -> Self {
        Self {
            observation_id: observation.observation_id().to_string(),
            frame_id: FrameIdDto::from_domain(observation.frame_id()),
            region: RegionDto::from_domain(observation.region()),
        }
    }
}

impl OrientationDto {
    fn from_domain(orientation: &Orientation) -> Self {
        match orientation {
            Orientation::Unknown => Self::Unknown,
            Orientation::Declared {
                scene,
                up,
                forward,
                origin,
            } => {
                let crate::Origin::UserDeclared = origin;
                Self::Declared {
                    scene: SceneReferenceDto::from_domain(scene),
                    up: *up,
                    forward: *forward,
                    origin: OriginDto::UserDeclared,
                }
            }
        }
    }
}

impl GravityDto {
    fn from_domain(gravity: &Gravity) -> Self {
        match gravity {
            Gravity::Unknown => Self::Unknown,
            Gravity::Declared {
                scene,
                down,
                origin,
            } => {
                let crate::Origin::UserDeclared = origin;
                Self::Declared {
                    scene: SceneReferenceDto::from_domain(scene),
                    down: *down,
                    origin: OriginDto::UserDeclared,
                }
            }
        }
    }
}

impl NominalScaleDto {
    fn from_domain(scale: &NominalScale) -> Self {
        match scale {
            NominalScale::Undeclared => Self::Undeclared,
            NominalScale::Declared {
                scene,
                scene_units_per_nominal_unit,
            } => Self::Declared {
                scene: SceneReferenceDto::from_domain(scene),
                scene_units_per_nominal_unit: *scene_units_per_nominal_unit,
            },
        }
    }
}

impl BodyProfileDto {
    fn from_domain(profile: &BodyProfile) -> Self {
        match profile {
            BodyProfile::Undeclared => Self::Undeclared,
            BodyProfile::Declared {
                scene,
                shoulder_width,
                hip_width,
                torso_length,
                arm_reach,
                leg_reach,
                center_of_mass_above_hip,
            } => Self::Declared {
                scene: SceneReferenceDto::from_domain(scene),
                shoulder_width: *shoulder_width,
                hip_width: *hip_width,
                torso_length: *torso_length,
                arm_reach: *arm_reach,
                leg_reach: *leg_reach,
                center_of_mass_above_hip: *center_of_mass_above_hip,
            },
        }
    }
}

impl ContactDto {
    fn from_domain(contact: &Contact) -> Self {
        match contact {
            Contact::OffWall => Self::OffWall,
            Contact::Hold(hold_id) => Self::Hold {
                hold_id: hold_id.to_string(),
            },
        }
    }
}

fn contact_set_from_domain(contacts: &[Contact]) -> Vec<ContactDto> {
    contacts.iter().map(ContactDto::from_domain).collect()
}

impl StartDto {
    fn from_domain(start: &Start) -> Self {
        match start {
            Start::Unresolved => Self::Unresolved,
            Start::Declared(limbs) => Self::Declared {
                limbs: StartLimbsDto {
                    left_hand: contact_set_from_domain(&limbs.left_hand),
                    right_hand: contact_set_from_domain(&limbs.right_hand),
                    left_foot: contact_set_from_domain(&limbs.left_foot),
                    right_foot: contact_set_from_domain(&limbs.right_foot),
                },
            },
        }
    }
}

impl GoalDto {
    fn from_domain(goal: &Goal) -> Self {
        match goal {
            Goal::Unresolved => Self::Unresolved,
            Goal::TopOut => Self::TopOut,
            Goal::RequiredSupports(limbs) => Self::RequiredSupports {
                limbs: GoalLimbsDto {
                    left_hand: limbs
                        .left_hand
                        .as_ref()
                        .map(|set| contact_set_from_domain(set)),
                    right_hand: limbs
                        .right_hand
                        .as_ref()
                        .map(|set| contact_set_from_domain(set)),
                    left_foot: limbs
                        .left_foot
                        .as_ref()
                        .map(|set| contact_set_from_domain(set)),
                    right_foot: limbs
                        .right_foot
                        .as_ref()
                        .map(|set| contact_set_from_domain(set)),
                },
            },
        }
    }
}

impl RouteBoundariesDto {
    fn from_domain(boundaries: &RouteBoundaries) -> Self {
        Self {
            route: boundaries
                .route
                .as_ref()
                .map(RouteReferenceDto::from_domain),
            start: StartDto::from_domain(&boundaries.start),
            goal: GoalDto::from_domain(&boundaries.goal),
        }
    }
}

impl DeclarationDto {
    fn from_domain(declaration: &Declaration) -> Self {
        match declaration {
            Declaration::Evidence(evidence) => Self::Evidence {
                sources: evidence
                    .sources()
                    .iter()
                    .map(SourceDto::from_domain)
                    .collect(),
                frames: evidence
                    .frames()
                    .iter()
                    .map(FrameDto::from_domain)
                    .collect(),
                observations: evidence
                    .observations()
                    .iter()
                    .map(ObservationDto::from_domain)
                    .collect(),
            },
            Declaration::Orientation(orientation) => {
                Self::Orientation(OrientationDto::from_domain(orientation))
            }
            Declaration::Gravity(gravity) => Self::Gravity(GravityDto::from_domain(gravity)),
            Declaration::NominalScale(scale) => {
                Self::NominalScale(NominalScaleDto::from_domain(scale))
            }
            Declaration::BodyProfile(profile) => {
                Self::BodyProfile(BodyProfileDto::from_domain(profile))
            }
            Declaration::RouteBoundaries(boundaries) => {
                Self::RouteBoundaries(RouteBoundariesDto::from_domain(boundaries))
            }
        }
    }
}

impl OutputDto {
    fn from_domain(output: &Output) -> Self {
        Self {
            revision: RevisionIdDto::from_domain(output.revision()),
            parent: output.parent().map(RevisionIdDto::from_domain),
            declaration: DeclarationDto::from_domain(output.declaration()),
        }
    }
}

impl SnapshotDto {
    fn from_domain(snapshot: &Snapshot) -> Self {
        Self {
            session_id: snapshot.session_id().to_string(),
            session_revision: snapshot.session_revision().to_string(),
            outputs: snapshot
                .outputs()
                .iter()
                .map(OutputDto::from_domain)
                .collect(),
        }
    }
}

impl FromStr for Operation {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or(())
    }
}

impl FromStr for ErrorCode {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(match value {
            "session-exists" => Self::SessionExists,
            "no-session" => Self::NoSession,
            "session-mismatch" => Self::SessionMismatch,
            "invalid-session-id" => Self::InvalidSessionId,
            "worker-error" => Self::WorkerError,
            "invalid-request" => Self::InvalidRequest,
            "invalid-value" => Self::InvalidValue,
            "duplicate-request" => Self::DuplicateRequest,
            "stale-request" => Self::StaleRequest,
            "stale-revision" => Self::StaleRevision,
            "duplicate-frame" => Self::DuplicateFrame,
            "stale-frame-sequence" => Self::StaleFrameSequence,
            "reference-in-use" => Self::ReferenceInUse,
            "unknown-source" => Self::UnknownSource,
            "released-source" => Self::ReleasedSource,
            "unknown-frame" => Self::UnknownFrame,
            "released-frame" => Self::ReleasedFrame,
            "unknown-observation" => Self::UnknownObservation,
            "released-observation" => Self::ReleasedObservation,
            "unknown-revision" => Self::UnknownRevision,
            "revision-released" => Self::RevisionReleased,
            "source-capacity" => Self::SourceCapacity,
            "frame-capacity" => Self::FrameCapacity,
            "observation-capacity" => Self::ObservationCapacity,
            "id-exhausted" => Self::IdExhausted,
            _ => return Err(()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_id_typed_exhaustion_and_handler_ceiling() {
        let last = RequestId::new(MAX_REQUEST_ID).expect("last valid request ID");
        assert!(last.next().is_err());
        assert_eq!(
            RequestId::new(MAX_REQUEST_ID - 1)
                .expect("previous")
                .next()
                .expect("last")
                .get(),
            MAX_REQUEST_ID
        );
        assert!(RequestId::new(0).is_err());
        assert!(RequestId::new(MAX_REQUEST_ID + 1).is_err());

        let mut handler = ProtocolHandler::new();
        handler.set_request_high_water(MAX_REQUEST_ID);
        let duplicate = format!(
            r#"{{"type":"operation","requestId":{},"command":{{"operation":"get-current","sessionId":"1"}}}}"#,
            MAX_REQUEST_ID
        );
        let response = handler.handle(&duplicate).expect("duplicate rejection");
        let rejected: RejectedResponse = serde_json::from_str(&response).expect("rejected");
        assert_eq!(rejected.code, ErrorCode::DuplicateRequest);
        let stale = format!(
            r#"{{"type":"operation","requestId":{},"command":{{"operation":"get-current","sessionId":"1"}}}}"#,
            MAX_REQUEST_ID - 1
        );
        let response = handler.handle(&stale).expect("stale rejection");
        let rejected: RejectedResponse = serde_json::from_str(&response).expect("rejected");
        assert_eq!(rejected.code, ErrorCode::StaleRequest);
        let above = format!(
            r#"{{"type":"operation","requestId":{},"command":{{"operation":"get-current","sessionId":"1"}}}}"#,
            MAX_REQUEST_ID + 1
        );
        assert!(handler.handle(&above).is_err());
        assert_eq!(handler.request_high_water, MAX_REQUEST_ID);
    }

    #[test]
    fn global_ceiling_wrong_expected_revision_consumes_request_id() {
        let mut handler = ProtocolHandler::new();
        let create = r#"{"type":"operation","requestId":1,"command":{"operation":"create"}}"#;
        assert!(handler.handle(create).is_ok());
        let session = crate::SessionId::from_parts(1);
        handler.owner.session.as_mut().expect("session").revision = u64::MAX;
        let before = handler.owner().get_current(session).expect("state");
        let max = u64::MAX.to_string();
        let wrong = format!(
            r#"{{"type":"operation","requestId":2,"command":{{"operation":"dispose","sessionId":"1","expectedRevision":"{}"}}}}"#,
            u64::MAX - 1
        );
        let response = handler.handle(&wrong).expect("identified rejection");
        let rejected: RejectedResponse = serde_json::from_str(&response).expect("rejected");
        assert_eq!(rejected.code, ErrorCode::StaleRevision);
        assert_eq!(rejected.request_id.get(), 2);
        assert_eq!(rejected.operation, Some(Operation::Dispose));
        assert_eq!(rejected.session_id.as_deref(), Some("1"));
        assert_eq!(rejected.current_revision.as_deref(), Some(max.as_str()));
        assert_eq!(handler.request_high_water, 2);
        assert_eq!(handler.owner().get_current(session).expect("state"), before);
        let duplicate: RejectedResponse =
            serde_json::from_str(&handler.handle(&wrong).expect("duplicate")).expect("rejected");
        assert_eq!(duplicate.code, ErrorCode::DuplicateRequest);
        assert_eq!(duplicate.operation, None);
        let stale = r#"{"type":"operation","requestId":1,"command":{"operation":"dispose","sessionId":"1","expectedRevision":"18446744073709551615"}}"#;
        let stale: RejectedResponse =
            serde_json::from_str(&handler.handle(stale).expect("stale")).expect("rejected");
        assert_eq!(stale.code, ErrorCode::StaleRequest);
        assert_eq!(handler.owner().get_current(session).expect("state"), before);
        let dispose = r#"{"type":"operation","requestId":3,"command":{"operation":"dispose","sessionId":"1","expectedRevision":"18446744073709551615"}}"#;
        let accepted = handler.handle(dispose).expect("accepted dispose");
        let parsed: AcceptedResponse = serde_json::from_str(&accepted).expect("accepted");
        assert_eq!(parsed.request_id.get(), 3);
        assert_eq!(parsed.session_revision, max);
        assert_eq!(
            parsed.result,
            ResultDto::Disposed {
                disposed_session_id: "1".to_owned()
            }
        );
        assert_eq!(
            handler.owner().get_current(session),
            Err(DomainError::NoActiveSession)
        );
    }

    #[test]
    fn pipelined_create_and_declare_are_authoritatively_accepted() {
        let mut handler = ProtocolHandler::new();
        let create = r#"{"type":"operation","requestId":1,"command":{"operation":"create"}}"#;
        let declare = r#"{"type":"operation","requestId":2,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"source"}}}"#;
        let create_response = handler.handle(create).expect("create accepted");
        let create_parsed: AcceptedResponse =
            serde_json::from_str(&create_response).expect("create JSON");
        assert_eq!(create_parsed.request_id.get(), 1);
        assert_eq!(create_parsed.session_revision, "1");
        let declare_response = handler.handle(declare).expect("pipelined declare accepted");
        let declare_parsed: AcceptedResponse =
            serde_json::from_str(&declare_response).expect("declare JSON");
        assert_eq!(declare_parsed.request_id.get(), 2);
        assert_eq!(declare_parsed.operation, Operation::DeclareSource);
        assert_eq!(declare_parsed.session_revision, "2");
        match declare_parsed.result {
            ResultDto::Changed { change, snapshot } => {
                assert_eq!(change, DeclarationKindDto::Evidence);
                assert_eq!(snapshot.session_revision, "2");
                assert_eq!(snapshot.outputs[0].revision.number, "2");
                assert_eq!(
                    snapshot.outputs[0].parent.as_ref().expect("parent").number,
                    "1"
                );
                match &snapshot.outputs[0].declaration {
                    DeclarationDto::Evidence { sources, .. } => {
                        assert_eq!(sources.len(), 1);
                        assert_eq!(sources[0].source_id, "1");
                        assert_eq!(sources[0].kind, SourceKindDto::Synthetic);
                        assert_eq!(sources[0].name, "source");
                    }
                    other => panic!("unexpected declaration {other:?}"),
                }
            }
            other => panic!("unexpected result {other:?}"),
        }
    }
}

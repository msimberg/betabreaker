    use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Weak};

mod domain;
pub mod protocol;

pub use protocol::{ErrorCode, ProtocolError, ProtocolHandler, RequestId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParseIdError;

impl fmt::Display for ParseIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid canonical positive u64 decimal")
    }
}

impl std::error::Error for ParseIdError {}

pub(crate) fn parse_canonical_unsigned(value: &str) -> Result<u64, ()> {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return Err(());
    }
    if value == "0" {
        return Ok(0);
    }
    if !(b'1'..=b'9').contains(&bytes[0]) || !bytes[1..].iter().all(u8::is_ascii_digit) {
        return Err(());
    }
    value.parse::<u64>().map_err(|_| ())
}

pub(crate) fn parse_canonical_positive_u64(value: &str) -> Result<u64, ()> {
    let parsed = parse_canonical_unsigned(value)?;
    if parsed == 0 { Err(()) } else { Ok(parsed) }
}

pub(crate) fn parse_canonical_signed_i64(value: &str) -> Result<i64, ()> {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return Err(());
    }
    if value == "0" {
        return Ok(0);
    }
    let digits = if bytes[0] == b'-' { &bytes[1..] } else { bytes };
    if digits.is_empty() || !(b'1'..=b'9').contains(&digits[0]) {
        return Err(());
    }
    if !digits[1..].iter().all(u8::is_ascii_digit) {
        return Err(());
    }
    value.parse::<i64>().map_err(|_| ())
}

fn valid_opaque_identifier(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 || !bytes[0].is_ascii_alphabetic() {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-'))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SessionId(u64);

impl SessionId {
    pub(crate) fn from_parts(value: u64) -> Self {
        debug_assert!(value > 0);
        Self(value)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for SessionId {
    type Err = ParseIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_canonical_positive_u64(value)
            .map(Self)
            .map_err(|()| ParseIdError)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct SourceId(u64);

impl SourceId {
    pub(crate) fn from_parts(value: u64) -> Self {
        debug_assert!(value > 0);
        Self(value)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for SourceId {
    type Err = ParseIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_canonical_positive_u64(value)
            .map(Self)
            .map_err(|()| ParseIdError)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ObservationId(u64);

impl ObservationId {
    pub(crate) fn from_parts(value: u64) -> Self {
        debug_assert!(value > 0);
        Self(value)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ObservationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for ObservationId {
    type Err = ParseIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse_canonical_positive_u64(value)
            .map(Self)
            .map_err(|()| ParseIdError)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct FrameId {
    source_id: SourceId,
    source_sequence: u64,
}

impl FrameId {
    pub fn new(source_id: SourceId, source_sequence: u64) -> Result<Self, DomainError> {
        if source_sequence == 0 {
            return Err(DomainError::InvalidValue);
        }
        Ok(Self {
            source_id,
            source_sequence,
        })
    }

    pub(crate) fn from_parts(source_id: SourceId, source_sequence: u64) -> Self {
        debug_assert!(source_sequence > 0);
        Self {
            source_id,
            source_sequence,
        }
    }

    pub fn source_id(&self) -> SourceId {
        self.source_id
    }

    pub fn source_sequence(&self) -> u64 {
        self.source_sequence
    }
}

macro_rules! opaque_identifier {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: &str) -> Result<Self, DomainError> {
                if valid_opaque_identifier(value) {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(DomainError::InvalidValue)
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

opaque_identifier!(SceneId);
opaque_identifier!(RouteId);
opaque_identifier!(HoldId);

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct DeferredRevision(String);

impl DeferredRevision {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        if valid_opaque_identifier(value) && value != "latest" {
            Ok(Self(value.to_owned()))
        } else {
            Err(DomainError::InvalidValue)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeferredRevision {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceKind {
    RecordedVideo,
    Synthetic,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Source {
    source_id: SourceId,
    kind: SourceKind,
    name: String,
}

impl Source {
    pub(crate) fn new(source_id: SourceId, kind: SourceKind, name: String) -> Self {
        Self {
            source_id,
            kind,
            name,
        }
    }

    pub fn source_id(&self) -> SourceId {
        self.source_id
    }

    pub fn kind(&self) -> SourceKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    frame_id: FrameId,
    timestamp_microseconds: i64,
    width: u32,
    height: u32,
}

impl Frame {
    pub(crate) fn new(
        frame_id: FrameId,
        timestamp_microseconds: i64,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            frame_id,
            timestamp_microseconds,
            width,
            height,
        }
    }

    pub fn frame_id(&self) -> FrameId {
        self.frame_id
    }

    pub fn timestamp_microseconds(&self) -> i64 {
        self.timestamp_microseconds
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Region {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl Region {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Result<Self, DomainError> {
        if width == 0 || height == 0 {
            return Err(DomainError::InvalidValue);
        }
        x.checked_add(width).ok_or(DomainError::InvalidValue)?;
        y.checked_add(height).ok_or(DomainError::InvalidValue)?;
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub(crate) fn right(&self) -> u32 {
        self.x
            .checked_add(self.width)
            .expect("validated region edge")
    }

    pub(crate) fn bottom(&self) -> u32 {
        self.y
            .checked_add(self.height)
            .expect("validated region edge")
    }

    pub fn x(&self) -> u32 {
        self.x
    }

    pub fn y(&self) -> u32 {
        self.y
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Observation {
    observation_id: ObservationId,
    frame_id: FrameId,
    region: Region,
}

impl Observation {
    pub(crate) fn new(observation_id: ObservationId, frame_id: FrameId, region: Region) -> Self {
        Self {
            observation_id,
            frame_id,
            region,
        }
    }

    pub fn observation_id(&self) -> ObservationId {
        self.observation_id
    }

    pub fn frame_id(&self) -> FrameId {
        self.frame_id
    }

    pub fn region(&self) -> Region {
        self.region
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SceneReference {
    scene_id: SceneId,
    revision: DeferredRevision,
}

impl SceneReference {
    pub fn new(scene_id: SceneId, revision: DeferredRevision) -> Self {
        Self { scene_id, revision }
    }

    pub fn scene_id(&self) -> &SceneId {
        &self.scene_id
    }

    pub fn revision(&self) -> &DeferredRevision {
        &self.revision
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteReference {
    route_id: RouteId,
    revision: DeferredRevision,
}

impl RouteReference {
    pub fn new(route_id: RouteId, revision: DeferredRevision) -> Self {
        Self { route_id, revision }
    }

    pub fn route_id(&self) -> &RouteId {
        &self.route_id
    }

    pub fn revision(&self) -> &DeferredRevision {
        &self.revision
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Origin {
    UserDeclared,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Orientation {
    Unknown,
    Declared {
        scene: SceneReference,
        up: [f64; 3],
        forward: [f64; 3],
        origin: Origin,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gravity {
    Unknown,
    Declared {
        scene: SceneReference,
        down: [f64; 3],
        origin: Origin,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum NominalScale {
    Undeclared,
    Declared {
        scene: SceneReference,
        scene_units_per_nominal_unit: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum BodyProfile {
    Undeclared,
    Declared {
        scene: SceneReference,
        shoulder_width: f64,
        hip_width: f64,
        torso_length: f64,
        arm_reach: f64,
        leg_reach: f64,
        center_of_mass_above_hip: f64,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum Contact {
    OffWall,
    Hold(HoldId),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartLimbs {
    pub left_hand: Vec<Contact>,
    pub right_hand: Vec<Contact>,
    pub left_foot: Vec<Contact>,
    pub right_foot: Vec<Contact>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Start {
    Unresolved,
    Declared(StartLimbs),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GoalLimbs {
    pub left_hand: Option<Vec<Contact>>,
    pub right_hand: Option<Vec<Contact>>,
    pub left_foot: Option<Vec<Contact>>,
    pub right_foot: Option<Vec<Contact>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Goal {
    Unresolved,
    TopOut,
    RequiredSupports(GoalLimbs),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteBoundaries {
    pub route: Option<RouteReference>,
    pub start: Start,
    pub goal: Goal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DeclarationKind {
    Evidence,
    Orientation,
    Gravity,
    NominalScale,
    BodyProfile,
    RouteBoundaries,
}

impl DeclarationKind {
    pub const ALL: [Self; 6] = [
        Self::Evidence,
        Self::Orientation,
        Self::Gravity,
        Self::NominalScale,
        Self::BodyProfile,
        Self::RouteBoundaries,
    ];

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Evidence => 0,
            Self::Orientation => 1,
            Self::Gravity => 2,
            Self::NominalScale => 3,
            Self::BodyProfile => 4,
            Self::RouteBoundaries => 5,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Evidence => "evidence",
            Self::Orientation => "orientation",
            Self::Gravity => "gravity",
            Self::NominalScale => "nominal-scale",
            Self::BodyProfile => "body-profile",
            Self::RouteBoundaries => "route-boundaries",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceDeclaration {
    sources: Vec<Source>,
    frames: Vec<Frame>,
    observations: Vec<Observation>,
}

impl EvidenceDeclaration {
    pub(crate) fn new(
        sources: Vec<Source>,
        frames: Vec<Frame>,
        observations: Vec<Observation>,
    ) -> Self {
        Self {
            sources,
            frames,
            observations,
        }
    }

    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn observations(&self) -> &[Observation] {
        &self.observations
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Declaration {
    Evidence(EvidenceDeclaration),
    Orientation(Orientation),
    Gravity(Gravity),
    NominalScale(NominalScale),
    BodyProfile(BodyProfile),
    RouteBoundaries(RouteBoundaries),
}

impl Declaration {
    pub fn kind(&self) -> DeclarationKind {
        match self {
            Self::Evidence(_) => DeclarationKind::Evidence,
            Self::Orientation(_) => DeclarationKind::Orientation,
            Self::Gravity(_) => DeclarationKind::Gravity,
            Self::NominalScale(_) => DeclarationKind::NominalScale,
            Self::BodyProfile(_) => DeclarationKind::BodyProfile,
            Self::RouteBoundaries(_) => DeclarationKind::RouteBoundaries,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RevisionId {
    session_id: SessionId,
    kind: DeclarationKind,
    number: u64,
}

impl RevisionId {
    pub fn new(
        session_id: SessionId,
        kind: DeclarationKind,
        number: u64,
    ) -> Result<Self, DomainError> {
        if number == 0 {
            return Err(DomainError::InvalidValue);
        }
        Ok(Self {
            session_id,
            kind,
            number,
        })
    }

    pub(crate) fn from_parts(session_id: SessionId, kind: DeclarationKind, number: u64) -> Self {
        debug_assert!(number > 0);
        Self {
            session_id,
            kind,
            number,
        }
    }

    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    pub fn kind(&self) -> DeclarationKind {
        self.kind
    }

    pub fn number(&self) -> u64 {
        self.number
    }
}

#[derive(Debug, PartialEq)]
struct OutputData {
    revision: RevisionId,
    parent: Option<RevisionId>,
    declaration: Declaration,
}

#[derive(Clone)]
pub struct Output {
    inner: Arc<OutputData>,
}

impl Output {
    pub(crate) fn new(
        revision: RevisionId,
        parent: Option<RevisionId>,
        declaration: Declaration,
    ) -> Self {
        debug_assert_eq!(revision.kind(), declaration.kind());
        Self {
            inner: Arc::new(OutputData {
                revision,
                parent,
                declaration,
            }),
        }
    }

    pub fn revision(&self) -> RevisionId {
        self.inner.revision
    }

    pub fn parent(&self) -> Option<RevisionId> {
        self.inner.parent
    }

    pub fn declaration(&self) -> &Declaration {
        &self.inner.declaration
    }

    pub fn weak(&self) -> WeakOutput {
        WeakOutput(Arc::downgrade(&self.inner))
    }
}

impl fmt::Debug for Output {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(formatter)
    }
}

impl PartialEq for Output {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

pub struct WeakOutput(Weak<OutputData>);

impl WeakOutput {
    pub fn upgrade(&self) -> Option<Output> {
        self.0.upgrade().map(|inner| Output { inner })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    session_id: SessionId,
    session_revision: u64,
    outputs: [Output; 6],
}

impl Snapshot {
    pub(crate) fn new(session_id: SessionId, session_revision: u64, outputs: [Output; 6]) -> Self {
        Self {
            session_id,
            session_revision,
            outputs,
        }
    }

    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    pub fn session_revision(&self) -> u64 {
        self.session_revision
    }

    pub fn outputs(&self) -> &[Output; 6] {
        &self.outputs
    }

    pub fn output(&self, kind: DeclarationKind) -> &Output {
        &self.outputs[kind.index()]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceOutcome {
    replaced_session_id: SessionId,
    snapshot: Snapshot,
}

impl ReplaceOutcome {
    pub(crate) fn new(replaced_session_id: SessionId, snapshot: Snapshot) -> Self {
        Self {
            replaced_session_id,
            snapshot,
        }
    }

    pub fn replaced_session_id(&self) -> SessionId {
        self.replaced_session_id
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisposeOutcome {
    disposed_session_id: SessionId,
    session_revision: u64,
}

impl DisposeOutcome {
    pub(crate) fn new(disposed_session_id: SessionId, session_revision: u64) -> Self {
        Self {
            disposed_session_id,
            session_revision,
        }
    }

    pub fn disposed_session_id(&self) -> SessionId {
        self.disposed_session_id
    }

    pub fn session_revision(&self) -> u64 {
        self.session_revision
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChangedOutcome {
    change: DeclarationKind,
    snapshot: Snapshot,
}

impl ChangedOutcome {
    pub(crate) fn new(change: DeclarationKind, snapshot: Snapshot) -> Self {
        Self { change, snapshot }
    }

    pub fn change(&self) -> DeclarationKind {
        self.change
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputOutcome {
    change: DeclarationKind,
    output: Output,
    snapshot: Snapshot,
}

impl OutputOutcome {
    pub(crate) fn new(change: DeclarationKind, output: Output, snapshot: Snapshot) -> Self {
        Self {
            change,
            output,
            snapshot,
        }
    }

    pub fn change(&self) -> DeclarationKind {
        self.change
    }

    pub fn output(&self) -> &Output {
        &self.output
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DomainError {
    ActiveSession,
    NoActiveSession,
    SessionMismatch,
    StaleRevision,
    DuplicateFrame,
    StaleFrameSequence,
    ReferenceInUse,
    UnknownSource,
    ReleasedSource,
    UnknownFrame,
    ReleasedFrame,
    UnknownObservation,
    ReleasedObservation,
    UnknownRevision,
    RevisionReleased,
    SourceCapacity,
    FrameCapacity,
    ObservationCapacity,
    IdExhausted,
    InvalidValue,
    InvalidSessionId,
}

pub struct SessionOwner {
    pub(crate) session: Option<domain::SessionState>,
    pub(crate) last_session_number: u64,
}

impl SessionOwner {
    pub fn new() -> Self {
        Self {
            session: None,
            last_session_number: 0,
        }
    }

    pub fn create(&mut self) -> Result<Snapshot, DomainError> {
        domain::create(self)
    }

    pub fn replace(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
    ) -> Result<ReplaceOutcome, DomainError> {
        domain::replace(self, session_id, expected_revision)
    }

    pub fn dispose(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
    ) -> Result<DisposeOutcome, DomainError> {
        domain::dispose(self, session_id, expected_revision)
    }

    pub fn get_current(&self, session_id: SessionId) -> Result<Snapshot, DomainError> {
        domain::get_current(self, session_id)
    }

    pub fn get_output(
        &self,
        session_id: SessionId,
        revision: RevisionId,
    ) -> Result<OutputOutcome, DomainError> {
        domain::get_output(self, session_id, revision)
    }

    pub fn declare_source(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        kind: SourceKind,
        name: &str,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::declare_source(self, session_id, expected_revision, kind, name)
    }

    pub fn remove_source(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        source_id: SourceId,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::remove_source(self, session_id, expected_revision, source_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn declare_frame(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        source_id: SourceId,
        source_sequence: u64,
        timestamp_microseconds: i64,
        width: u32,
        height: u32,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::declare_frame(
            self,
            session_id,
            expected_revision,
            source_id,
            source_sequence,
            timestamp_microseconds,
            width,
            height,
        )
    }

    pub fn remove_frame(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        frame_id: FrameId,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::remove_frame(self, session_id, expected_revision, frame_id)
    }

    pub fn declare_observation(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        frame_id: FrameId,
        region: Region,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::declare_observation(self, session_id, expected_revision, frame_id, region)
    }

    pub fn remove_observation(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        observation_id: ObservationId,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::remove_observation(self, session_id, expected_revision, observation_id)
    }

    pub fn set_orientation(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        orientation: Orientation,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::set_orientation(self, session_id, expected_revision, orientation)
    }

    pub fn set_gravity(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        gravity: Gravity,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::set_gravity(self, session_id, expected_revision, gravity)
    }

    pub fn set_nominal_scale(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        scale: NominalScale,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::set_nominal_scale(self, session_id, expected_revision, scale)
    }

    pub fn set_body_profile(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        profile: BodyProfile,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::set_body_profile(self, session_id, expected_revision, profile)
    }

    pub fn set_route_boundaries(
        &mut self,
        session_id: SessionId,
        expected_revision: u64,
        route_boundaries: RouteBoundaries,
    ) -> Result<ChangedOutcome, DomainError> {
        domain::set_route_boundaries(self, session_id, expected_revision, route_boundaries)
    }

    pub(crate) fn active_session_info(&self) -> Option<(SessionId, u64)> {
        self.session
            .as_ref()
            .map(|session| (session.id, session.revision))
    }

    #[cfg(test)]
    pub(crate) fn set_last_session_number(&mut self, value: u64) {
        self.last_session_number = value;
    }
}

impl Default for SessionOwner {
    fn default() -> Self {
        Self::new()
    }
}

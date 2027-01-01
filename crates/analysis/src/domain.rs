//! Owns mutable session state, validation, revision advancement, and bounded registries.
//! Each session has one global session revision and one output revision per kind.
//! An accepted ordinary mutation advances the global revision and affected kind once.
//! Unchanged kinds retain their outputs and revisions.
//! Disposal releases the session at the unchanged global revision.
//! Replacement allocates a fresh monotonic session ID and resets all revisions to 1.
//! Registries hold at most 8 sources, 128 frames, 512 observations, and 128 markers.
//! Source names contain 1 to 256 UTF-8 bytes.
//! Allocated source and observation IDs are monotonic and are not reused.
//! Frame source sequences are positive and source-assigned. Admission preserves gaps.
//! Removal markers use FIFO eviction. Retained markers produce `ReleasedFrame`;
//! evicted markers produce `UnknownFrame`. Source removal clears its markers.
//! Dependent records must be removed before their parent (`ReferenceInUse`).
//! A declared nominal-scale ratio must be finite and positive.
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::{
    BodyProfile, ChangedOutcome, Declaration, DeclarationKind, DisposeOutcome, DomainError,
    EvidenceDeclaration, Frame, FrameId, Goal, Gravity, NominalScale, Observation, ObservationId,
    Orientation, Output, OutputOutcome, Region, ReplaceOutcome, RevisionId, RouteBoundaries,
    SessionId, SessionOwner, Snapshot, Source, SourceId, SourceKind, Start,
};

const MAX_SOURCES: usize = 8;
const MAX_FRAMES: usize = 128;
const MAX_OBSERVATIONS: usize = 512;
const MAX_REMOVAL_MARKERS: usize = 128;
const MAX_SOURCE_NAME_BYTES: usize = 256;
const VECTOR_TOLERANCE: f64 = 1e-6;

struct SourceEntry {
    record: Arc<Source>,
    highest_frame_sequence: u64,
}

/// Mutable state for one active session and its bounded evidence registries.
pub(crate) struct SessionState {
    pub(crate) id: SessionId,
    pub(crate) revision: u64,
    last_source_id: u64,
    last_observation_id: u64,
    sources: BTreeMap<u64, SourceEntry>,
    frames: BTreeMap<FrameId, Arc<Frame>>,
    observations: BTreeMap<u64, Arc<Observation>>,
    removal_markers: VecDeque<FrameId>,
    outputs: [Output; 6],
}

impl SessionState {
    fn new(id: SessionId) -> Self {
        let mut outputs = DeclarationKind::ALL.map(|kind| {
            let declaration = match kind {
                DeclarationKind::Evidence => Declaration::Evidence(EvidenceDeclaration::new(
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )),
                DeclarationKind::Orientation => Declaration::Orientation(Orientation::Unknown),
                DeclarationKind::Gravity => Declaration::Gravity(Gravity::Unknown),
                DeclarationKind::NominalScale => {
                    Declaration::NominalScale(NominalScale::Undeclared)
                }
                DeclarationKind::BodyProfile => Declaration::BodyProfile(BodyProfile::Undeclared),
                DeclarationKind::RouteBoundaries => Declaration::RouteBoundaries(RouteBoundaries {
                    route: None,
                    start: Start::Unresolved,
                    goal: Goal::Unresolved,
                }),
            };
            Output::new(RevisionId::from_parts(id, kind, 1), None, declaration)
        });
        let _ = &mut outputs;
        Self {
            id,
            revision: 1,
            last_source_id: 0,
            last_observation_id: 0,
            sources: BTreeMap::new(),
            frames: BTreeMap::new(),
            observations: BTreeMap::new(),
            removal_markers: VecDeque::new(),
            outputs,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot::new(self.id, self.revision, self.outputs.clone())
    }

    /// Stores one changed output and the new global revision.
    /// Other kinds retain their outputs and revisions.
    fn commit_output(
        &mut self,
        kind: DeclarationKind,
        output: Output,
        new_global_revision: u64,
    ) -> Snapshot {
        debug_assert_eq!(output.revision().kind(), kind);
        self.outputs[kind.index()] = output;
        self.revision = new_global_revision;
        self.snapshot()
    }

    /// Returns the next global and same-kind revisions with the current kind as parent.
    /// Returns `IdExhausted` at either revision ceiling.
    fn next_output_revision(
        &self,
        kind: DeclarationKind,
    ) -> Result<(u64, RevisionId, Option<RevisionId>), DomainError> {
        let new_global_revision = self
            .revision
            .checked_add(1)
            .ok_or(DomainError::IdExhausted)?;
        let previous = self.outputs[kind.index()].revision();
        let next_number = previous
            .number()
            .checked_add(1)
            .ok_or(DomainError::IdExhausted)?;
        let next = RevisionId::from_parts(self.id, kind, next_number);
        Ok((new_global_revision, next, Some(previous)))
    }

    fn evidence_values(&self) -> (Vec<Source>, Vec<Frame>, Vec<Observation>) {
        let sources = self
            .sources
            .values()
            .map(|entry| entry.record.as_ref().clone())
            .collect();
        let frames = self
            .frames
            .values()
            .map(|frame| frame.as_ref().clone())
            .collect();
        let observations = self
            .observations
            .values()
            .map(|observation| observation.as_ref().clone())
            .collect();
        (sources, frames, observations)
    }

    fn evidence_output(
        &self,
        sources: Vec<Source>,
        frames: Vec<Frame>,
        observations: Vec<Observation>,
        revision: RevisionId,
        parent: Option<RevisionId>,
    ) -> Output {
        Output::new(
            revision,
            parent,
            Declaration::Evidence(EvidenceDeclaration::new(sources, frames, observations)),
        )
    }

    fn source_dependency_error(&self, source_id: SourceId) -> DomainError {
        if source_id.get() <= self.last_source_id {
            DomainError::ReleasedSource
        } else {
            DomainError::UnknownSource
        }
    }

    fn require_live_source(&self, source_id: SourceId) -> Result<(), DomainError> {
        if self.sources.contains_key(&source_id.get()) {
            Ok(())
        } else {
            Err(self.source_dependency_error(source_id))
        }
    }

    /// Returns `ReleasedFrame` while a removal marker is retained.
    /// Returns `UnknownFrame` after marker eviction.
    fn resolve_frame(&self, frame_id: FrameId) -> Result<Arc<Frame>, DomainError> {
        self.require_live_source(frame_id.source_id())?;
        if let Some(frame) = self.frames.get(&frame_id) {
            return Ok(Arc::clone(frame));
        }
        if self.removal_markers.contains(&frame_id) {
            Err(DomainError::ReleasedFrame)
        } else {
            Err(DomainError::UnknownFrame)
        }
    }

    fn resolve_observation(&self, observation_id: ObservationId) -> Result<(), DomainError> {
        if self.observations.contains_key(&observation_id.get()) {
            Ok(())
        } else if observation_id.get() <= self.last_observation_id {
            Err(DomainError::ReleasedObservation)
        } else {
            Err(DomainError::UnknownObservation)
        }
    }
}

fn validate_mutation(
    owner: &SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
) -> Result<(), DomainError> {
    let session = owner.session.as_ref().ok_or(DomainError::NoActiveSession)?;
    if session.id != session_id {
        return Err(DomainError::SessionMismatch);
    }
    if session.revision != expected_revision {
        return Err(DomainError::StaleRevision);
    }
    Ok(())
}

fn validate_query(
    owner: &SessionOwner,
    session_id: SessionId,
) -> Result<&SessionState, DomainError> {
    let session = owner.session.as_ref().ok_or(DomainError::NoActiveSession)?;
    if session.id != session_id {
        return Err(DomainError::SessionMismatch);
    }
    Ok(session)
}

/// Creates a session with a fresh monotonic ID at revision 1.
/// Returns `ActiveSession` if a session already exists.
pub(crate) fn create(owner: &mut SessionOwner) -> Result<Snapshot, DomainError> {
    if owner.session.is_some() {
        return Err(DomainError::ActiveSession);
    }
    let next_session_number = owner
        .last_session_number
        .checked_add(1)
        .ok_or(DomainError::IdExhausted)?;
    let id = SessionId::from_parts(next_session_number);
    let session = SessionState::new(id);
    let snapshot = session.snapshot();
    owner.last_session_number = next_session_number;
    owner.session = Some(session);
    Ok(snapshot)
}

/// Allocates a fresh session ID before releasing the old session.
/// The new session starts at global and output revision 1.
pub(crate) fn replace(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
) -> Result<ReplaceOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let next_session_number = owner
        .last_session_number
        .checked_add(1)
        .ok_or(DomainError::IdExhausted)?;
    let new_id = SessionId::from_parts(next_session_number);
    let new_session = SessionState::new(new_id);
    let snapshot = new_session.snapshot();
    let old_session = owner
        .session
        .replace(new_session)
        .expect("validated active session");
    owner.last_session_number = next_session_number;
    let replaced_session_id = old_session.id;
    drop(old_session);
    Ok(ReplaceOutcome::new(replaced_session_id, snapshot))
}

/// Releases the active session at its unchanged global revision.
pub(crate) fn dispose(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
) -> Result<DisposeOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let old_session = owner.session.take().expect("validated active session");
    let disposed_session_id = old_session.id;
    let session_revision = old_session.revision;
    drop(old_session);
    Ok(DisposeOutcome::new(disposed_session_id, session_revision))
}

pub(crate) fn get_current(
    owner: &SessionOwner,
    session_id: SessionId,
) -> Result<Snapshot, DomainError> {
    Ok(validate_query(owner, session_id)?.snapshot())
}

/// Returns `RevisionReleased` below the current kind number.
/// Returns `UnknownRevision` above the current kind number.
pub(crate) fn get_output(
    owner: &SessionOwner,
    session_id: SessionId,
    revision: RevisionId,
) -> Result<OutputOutcome, DomainError> {
    let session = validate_query(owner, session_id)?;
    if revision.session_id() != session.id {
        return Err(DomainError::SessionMismatch);
    }
    let output = &session.outputs[revision.kind().index()];
    let current_number = output.revision().number();
    if revision.number() > current_number {
        return Err(DomainError::UnknownRevision);
    }
    if revision.number() < current_number {
        return Err(DomainError::RevisionReleased);
    }
    let output = output.clone();
    Ok(OutputOutcome::new(
        revision.kind(),
        output,
        session.snapshot(),
    ))
}

pub(crate) fn declare_source(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    kind: SourceKind,
    name: &str,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    if name.is_empty() || name.len() > MAX_SOURCE_NAME_BYTES {
        return Err(DomainError::InvalidValue);
    }
    let session = owner.session.as_ref().expect("validated active session");
    if session.sources.len() >= MAX_SOURCES {
        return Err(DomainError::SourceCapacity);
    }
    let next_source_id = session
        .last_source_id
        .checked_add(1)
        .ok_or(DomainError::IdExhausted)?;
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let source_id = SourceId::from_parts(next_source_id);
    let record = Source::new(source_id, kind, name.to_owned());
    let (mut sources, frames, observations) = session.evidence_values();
    sources.push(record.clone());
    sources.sort_by_key(|source| source.source_id());
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session.last_source_id = next_source_id;
    session.sources.insert(
        next_source_id,
        SourceEntry {
            record: Arc::new(record),
            highest_frame_sequence: 0,
        },
    );
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

/// Returns `ReferenceInUse` while dependent frames remain.
/// Clears the removed source's frame-removal markers.
pub(crate) fn remove_source(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    source_id: SourceId,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let session = owner.session.as_ref().expect("validated active session");
    session.require_live_source(source_id)?;
    if session
        .frames
        .values()
        .any(|frame| frame.frame_id().source_id() == source_id)
    {
        return Err(DomainError::ReferenceInUse);
    }
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let (mut sources, mut frames, mut observations) = session.evidence_values();
    sources.retain(|source| source.source_id() != source_id);
    frames.retain(|frame| frame.frame_id().source_id() != source_id);
    observations.retain(|observation| observation.frame_id().source_id() != source_id);
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session.sources.remove(&source_id.get());
    session
        .removal_markers
        .retain(|marker| marker.source_id() != source_id);
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

/// Requires a positive source sequence above the source high-water mark.
/// Admission preserves gaps and never renumbers source sequences.
#[allow(clippy::too_many_arguments)]
pub(crate) fn declare_frame(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    source_id: SourceId,
    source_sequence: u64,
    timestamp_microseconds: i64,
    width: u32,
    height: u32,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    if source_sequence == 0 || width == 0 || height == 0 {
        return Err(DomainError::InvalidValue);
    }
    let session = owner.session.as_ref().expect("validated active session");
    let source_entry = session
        .sources
        .get(&source_id.get())
        .ok_or_else(|| session.source_dependency_error(source_id))?;
    let highest = source_entry.highest_frame_sequence;
    let frame_id = FrameId::from_parts(source_id, source_sequence);
    if source_sequence <= highest {
        if source_sequence == highest && session.frames.contains_key(&frame_id) {
            return Err(DomainError::DuplicateFrame);
        }
        return Err(DomainError::StaleFrameSequence);
    }
    if session.frames.len() >= MAX_FRAMES {
        return Err(DomainError::FrameCapacity);
    }
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let record = Frame::new(frame_id, timestamp_microseconds, width, height);
    let (sources, mut frames, observations) = session.evidence_values();
    frames.push(record.clone());
    frames.sort_by_key(|frame| {
        (
            frame.frame_id().source_id(),
            frame.frame_id().source_sequence(),
        )
    });
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session
        .sources
        .get_mut(&source_id.get())
        .expect("validated live source")
        .highest_frame_sequence = source_sequence;
    session.frames.insert(frame_id, Arc::new(record));
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

/// Returns `ReferenceInUse` while dependent observations remain.
/// Retains a frame-removal marker with FIFO eviction.
pub(crate) fn remove_frame(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    frame_id: FrameId,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let session = owner.session.as_ref().expect("validated active session");
    session.resolve_frame(frame_id)?;
    if session
        .observations
        .values()
        .any(|observation| observation.frame_id() == frame_id)
    {
        return Err(DomainError::ReferenceInUse);
    }
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let (sources, mut frames, observations) = session.evidence_values();
    frames.retain(|frame| frame.frame_id() != frame_id);
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session.frames.remove(&frame_id);
    if !session.removal_markers.contains(&frame_id) {
        if session.removal_markers.len() == MAX_REMOVAL_MARKERS {
            session.removal_markers.pop_front();
        }
        session.removal_markers.push_back(frame_id);
    }
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

pub(crate) fn declare_observation(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    frame_id: FrameId,
    region: Region,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let session = owner.session.as_ref().expect("validated active session");
    let frame = session.resolve_frame(frame_id)?;
    if region.right() > frame.width() || region.bottom() > frame.height() {
        return Err(DomainError::InvalidValue);
    }
    if session.observations.len() >= MAX_OBSERVATIONS {
        return Err(DomainError::ObservationCapacity);
    }
    let next_observation_id = session
        .last_observation_id
        .checked_add(1)
        .ok_or(DomainError::IdExhausted)?;
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let observation_id = ObservationId::from_parts(next_observation_id);
    let record = Observation::new(observation_id, frame_id, region);
    let (sources, frames, mut observations) = session.evidence_values();
    observations.push(record.clone());
    observations.sort_by_key(|observation| observation.observation_id());
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session.last_observation_id = next_observation_id;
    session
        .observations
        .insert(next_observation_id, Arc::new(record));
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

pub(crate) fn remove_observation(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    observation_id: ObservationId,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    let session = owner.session.as_ref().expect("validated active session");
    session.resolve_observation(observation_id)?;
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Evidence)?;
    let (sources, frames, mut observations) = session.evidence_values();
    observations.retain(|observation| observation.observation_id() != observation_id);
    let output = session.evidence_output(sources, frames, observations, revision, parent);
    let session = owner.session.as_mut().expect("validated active session");
    session.observations.remove(&observation_id.get());
    let snapshot = session.commit_output(DeclarationKind::Evidence, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Evidence, snapshot))
}

fn vector_norm(vector: &[f64; 3]) -> Option<f64> {
    if !vector.iter().all(|component| component.is_finite()) {
        return None;
    }
    let norm = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt();
    norm.is_finite().then_some(norm)
}

fn validate_unit_vector(vector: &[f64; 3]) -> Result<(), DomainError> {
    let norm = vector_norm(vector).ok_or(DomainError::InvalidValue)?;
    if (norm - 1.0).abs() <= VECTOR_TOLERANCE {
        Ok(())
    } else {
        Err(DomainError::InvalidValue)
    }
}

pub(crate) fn validate_orientation(orientation: &Orientation) -> Result<(), DomainError> {
    match orientation {
        Orientation::Unknown => Ok(()),
        Orientation::Declared { up, forward, .. } => {
            validate_unit_vector(up)?;
            validate_unit_vector(forward)?;
            let dot = up[0] * forward[0] + up[1] * forward[1] + up[2] * forward[2];
            if dot.is_finite() && dot.abs() <= VECTOR_TOLERANCE {
                Ok(())
            } else {
                Err(DomainError::InvalidValue)
            }
        }
    }
}

pub(crate) fn validate_gravity(gravity: &Gravity) -> Result<(), DomainError> {
    match gravity {
        Gravity::Unknown => Ok(()),
        Gravity::Declared { down, .. } => validate_unit_vector(down),
    }
}

/// Returns `InvalidValue` unless a declared ratio is finite and positive.
pub(crate) fn validate_nominal_scale(scale: &NominalScale) -> Result<(), DomainError> {
    match scale {
        NominalScale::Undeclared => Ok(()),
        NominalScale::Declared {
            scene_units_per_nominal_unit,
            ..
        } if scene_units_per_nominal_unit.is_finite() && *scene_units_per_nominal_unit > 0.0 => {
            Ok(())
        }
        NominalScale::Declared { .. } => Err(DomainError::InvalidValue),
    }
}

pub(crate) fn validate_body_profile(profile: &BodyProfile) -> Result<(), DomainError> {
    match profile {
        BodyProfile::Undeclared => Ok(()),
        BodyProfile::Declared {
            shoulder_width,
            hip_width,
            torso_length,
            arm_reach,
            leg_reach,
            center_of_mass_above_hip,
            ..
        } => {
            let values = [
                *shoulder_width,
                *hip_width,
                *torso_length,
                *arm_reach,
                *leg_reach,
                *center_of_mass_above_hip,
            ];
            if values.iter().all(|value| value.is_finite() && *value > 0.0) {
                Ok(())
            } else {
                Err(DomainError::InvalidValue)
            }
        }
    }
}

fn validate_contact_set(contacts: &[crate::Contact]) -> Result<(), DomainError> {
    if contacts.is_empty() {
        return Err(DomainError::InvalidValue);
    }
    let mut unique = HashSet::with_capacity(contacts.len());
    for contact in contacts {
        if !unique.insert(contact) {
            return Err(DomainError::InvalidValue);
        }
    }
    Ok(())
}

pub(crate) fn validate_route_boundaries(boundaries: &RouteBoundaries) -> Result<(), DomainError> {
    if boundaries.route.is_none()
        && (!matches!(boundaries.start, Start::Unresolved)
            || !matches!(boundaries.goal, Goal::Unresolved))
    {
        return Err(DomainError::InvalidValue);
    }
    match &boundaries.start {
        Start::Unresolved => {}
        Start::Declared(limbs) => {
            validate_contact_set(&limbs.left_hand)?;
            validate_contact_set(&limbs.right_hand)?;
            validate_contact_set(&limbs.left_foot)?;
            validate_contact_set(&limbs.right_foot)?;
        }
    }
    match &boundaries.goal {
        Goal::Unresolved | Goal::TopOut => {}
        Goal::RequiredSupports(limbs) => {
            let sets = [
                limbs.left_hand.as_deref(),
                limbs.right_hand.as_deref(),
                limbs.left_foot.as_deref(),
                limbs.right_foot.as_deref(),
            ];
            if sets.iter().all(Option::is_none) {
                return Err(DomainError::InvalidValue);
            }
            for contacts in sets.into_iter().flatten() {
                validate_contact_set(contacts)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn set_orientation(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    orientation: Orientation,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    validate_orientation(&orientation)?;
    let session = owner.session.as_ref().expect("validated active session");
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Orientation)?;
    let output = Output::new(revision, parent, Declaration::Orientation(orientation));
    let session = owner.session.as_mut().expect("validated active session");
    let snapshot = session.commit_output(DeclarationKind::Orientation, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Orientation, snapshot))
}

pub(crate) fn set_gravity(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    gravity: Gravity,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    validate_gravity(&gravity)?;
    let session = owner.session.as_ref().expect("validated active session");
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::Gravity)?;
    let output = Output::new(revision, parent, Declaration::Gravity(gravity));
    let session = owner.session.as_mut().expect("validated active session");
    let snapshot = session.commit_output(DeclarationKind::Gravity, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::Gravity, snapshot))
}

pub(crate) fn set_nominal_scale(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    scale: NominalScale,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    validate_nominal_scale(&scale)?;
    let session = owner.session.as_ref().expect("validated active session");
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::NominalScale)?;
    let output = Output::new(revision, parent, Declaration::NominalScale(scale));
    let session = owner.session.as_mut().expect("validated active session");
    let snapshot =
        session.commit_output(DeclarationKind::NominalScale, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::NominalScale, snapshot))
}

pub(crate) fn set_body_profile(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    profile: BodyProfile,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    validate_body_profile(&profile)?;
    let session = owner.session.as_ref().expect("validated active session");
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::BodyProfile)?;
    let output = Output::new(revision, parent, Declaration::BodyProfile(profile));
    let session = owner.session.as_mut().expect("validated active session");
    let snapshot = session.commit_output(DeclarationKind::BodyProfile, output, new_global_revision);
    Ok(ChangedOutcome::new(DeclarationKind::BodyProfile, snapshot))
}

pub(crate) fn set_route_boundaries(
    owner: &mut SessionOwner,
    session_id: SessionId,
    expected_revision: u64,
    route_boundaries: RouteBoundaries,
) -> Result<ChangedOutcome, DomainError> {
    validate_mutation(owner, session_id, expected_revision)?;
    validate_route_boundaries(&route_boundaries)?;
    let session = owner.session.as_ref().expect("validated active session");
    let (new_global_revision, revision, parent) =
        session.next_output_revision(DeclarationKind::RouteBoundaries)?;
    let output = Output::new(
        revision,
        parent,
        Declaration::RouteBoundaries(route_boundaries),
    );
    let session = owner.session.as_mut().expect("validated active session");
    let snapshot = session.commit_output(
        DeclarationKind::RouteBoundaries,
        output,
        new_global_revision,
    );
    Ok(ChangedOutcome::new(
        DeclarationKind::RouteBoundaries,
        snapshot,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_identifier_ceiling_and_replacement_allocation() {
        let mut owner = SessionOwner::new();
        owner.set_last_session_number(u64::MAX - 1);
        let created = owner.create().expect("last valid session ID");
        let session = created.session_id();
        assert_eq!(session.get(), u64::MAX);
        assert_eq!(owner.create(), Err(DomainError::ActiveSession));
        assert_eq!(owner.replace(session, 1), Err(DomainError::IdExhausted));
        assert_eq!(
            owner.get_current(session).expect("old state remains"),
            created
        );
        let disposed = owner
            .dispose(session, 1)
            .expect("dispose at max session ID");
        assert_eq!(disposed.session_revision(), 1);
        assert_eq!(owner.create(), Err(DomainError::IdExhausted));
    }

    #[test]
    fn source_and_observation_identifier_ceilings() {
        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        owner.session.as_mut().expect("session").last_source_id = u64::MAX - 1;
        let changed = owner
            .declare_source(session, 1, SourceKind::Synthetic, "last")
            .expect("last valid source ID");
        assert_eq!(
            changed
                .snapshot()
                .output(DeclarationKind::Evidence)
                .declaration(),
            changed
                .snapshot()
                .output(DeclarationKind::Evidence)
                .declaration()
        );
        let source = match changed
            .snapshot()
            .output(DeclarationKind::Evidence)
            .declaration()
        {
            Declaration::Evidence(evidence) => evidence.sources()[0].source_id(),
            _ => panic!("evidence"),
        };
        assert_eq!(source.get(), u64::MAX);
        let before = owner.get_current(session).expect("current");
        assert_eq!(
            owner.declare_source(session, 2, SourceKind::Synthetic, "next"),
            Err(DomainError::IdExhausted)
        );
        assert_eq!(owner.get_current(session).expect("current"), before);
        assert_eq!(
            owner.session.as_ref().expect("session").last_source_id,
            u64::MAX
        );

        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        let declared = owner
            .declare_source(session, 1, SourceKind::Synthetic, "source")
            .expect("source")
            .snapshot()
            .clone();
        let source_id = match declared.output(DeclarationKind::Evidence).declaration() {
            Declaration::Evidence(evidence) => evidence.sources()[0].source_id(),
            _ => panic!("evidence"),
        };
        owner
            .declare_frame(session, 2, source_id, 1, 0, 4, 3)
            .expect("frame");
        owner.session.as_mut().expect("session").last_observation_id = u64::MAX - 1;
        let frame_id = FrameId::from_parts(source_id, 1);
        let last_observation = owner
            .declare_observation(
                session,
                3,
                frame_id,
                Region::new(0, 0, 1, 1).expect("region"),
            )
            .expect("last valid observation ID")
            .snapshot()
            .clone();
        let observation_id = match last_observation
            .output(DeclarationKind::Evidence)
            .declaration()
        {
            Declaration::Evidence(evidence) => evidence.observations()[0].observation_id(),
            _ => panic!("evidence"),
        };
        assert_eq!(observation_id.get(), u64::MAX);
        let before = owner.get_current(session).expect("current");
        assert_eq!(
            owner.declare_observation(
                session,
                4,
                frame_id,
                Region::new(0, 0, 1, 1).expect("region")
            ),
            Err(DomainError::IdExhausted)
        );
        assert_eq!(owner.get_current(session).expect("current"), before);
        assert_eq!(
            owner.session.as_ref().expect("session").last_observation_id,
            u64::MAX
        );
    }

    #[test]
    fn global_revision_ceiling_and_disposal_replacement_exceptions() {
        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        owner.session.as_mut().expect("session").revision = u64::MAX;
        let before = owner.get_current(session).expect("current");
        assert_eq!(
            owner.set_orientation(session, u64::MAX, Orientation::Unknown),
            Err(DomainError::IdExhausted)
        );
        assert_eq!(owner.get_current(session).expect("current"), before);
        let disposed = owner
            .dispose(session, u64::MAX)
            .expect("disposal at global ceiling");
        assert_eq!(disposed.disposed_session_id(), session);
        assert_eq!(disposed.session_revision(), u64::MAX);

        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        owner.session.as_mut().expect("session").revision = u64::MAX;
        let before = owner.get_current(session).expect("current");
        let replaced = owner
            .replace(session, u64::MAX)
            .expect("replacement at global ceiling");
        assert_eq!(replaced.replaced_session_id(), session);
        assert_eq!(replaced.snapshot().session_revision(), 1);
        let before_snapshot = before.clone();
        drop(before_snapshot);

        let mut owner = SessionOwner::new();
        owner.set_last_session_number(u64::MAX - 1);
        let created = owner.create().expect("last valid session ID");
        let session = created.session_id();
        owner.session.as_mut().expect("session").revision = u64::MAX;
        let before = owner.get_current(session).expect("current");
        assert_eq!(
            owner.replace(session, u64::MAX),
            Err(DomainError::IdExhausted)
        );
        assert_eq!(
            owner.get_current(session).expect("old state remains"),
            before
        );
        assert_eq!(
            owner
                .dispose(session, u64::MAX)
                .expect("dispose")
                .session_revision(),
            u64::MAX
        );
    }

    #[test]
    fn affected_kind_ceiling_preserves_unrelated_kind_mutation() {
        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        let session_state = owner.session.as_mut().expect("session");
        let exhausted = Output::new(
            RevisionId::from_parts(session, DeclarationKind::Orientation, u64::MAX),
            Some(RevisionId::from_parts(
                session,
                DeclarationKind::Orientation,
                u64::MAX - 1,
            )),
            Declaration::Orientation(Orientation::Unknown),
        );
        session_state.outputs[DeclarationKind::Orientation.index()] = exhausted;
        session_state.revision = 5;
        let before = owner.get_current(session).expect("current");
        assert_eq!(
            owner.set_orientation(session, 5, Orientation::Unknown),
            Err(DomainError::IdExhausted)
        );
        assert_eq!(owner.get_current(session).expect("current"), before);
        let after_gravity = owner
            .set_gravity(session, 5, Gravity::Unknown)
            .expect("unrelated kind still advances")
            .snapshot()
            .clone();
        assert_eq!(after_gravity.session_revision(), 6);
        assert_eq!(
            after_gravity
                .output(DeclarationKind::Gravity)
                .revision()
                .number(),
            2
        );
        assert_eq!(
            after_gravity
                .output(DeclarationKind::Orientation)
                .revision()
                .number(),
            u64::MAX
        );
        assert_eq!(
            owner.set_orientation(session, 6, Orientation::Unknown),
            Err(DomainError::IdExhausted)
        );
    }

    #[test]
    fn registry_allocations_release_after_removal_disposal_and_replacement() {
        let mut owner = SessionOwner::new();
        let created = owner.create().expect("create");
        let session = created.session_id();
        let declared = owner
            .declare_source(session, 1, SourceKind::Synthetic, "source")
            .expect("source")
            .snapshot()
            .clone();
        let source_id = match declared.output(DeclarationKind::Evidence).declaration() {
            Declaration::Evidence(evidence) => evidence.sources()[0].source_id(),
            _ => panic!("evidence"),
        };
        owner
            .declare_frame(session, 2, source_id, 1, 0, 4, 3)
            .expect("frame");
        let frame_id = FrameId::from_parts(source_id, 1);
        owner
            .declare_observation(
                session,
                3,
                frame_id,
                Region::new(0, 0, 1, 1).expect("region"),
            )
            .expect("observation");
        let weak_source = Arc::downgrade(
            &owner
                .session
                .as_ref()
                .expect("session")
                .sources
                .get(&source_id.get())
                .expect("source entry")
                .record,
        );
        let weak_frame = Arc::downgrade(
            owner
                .session
                .as_ref()
                .expect("session")
                .frames
                .get(&frame_id)
                .expect("frame entry"),
        );
        let weak_observation = Arc::downgrade(
            owner
                .session
                .as_ref()
                .expect("session")
                .observations
                .get(&1)
                .expect("observation entry"),
        );
        let removed_observation = owner
            .remove_observation(session, 4, ObservationId::from_parts(1))
            .expect("remove observation");
        assert!(weak_observation.upgrade().is_none());
        assert!(weak_frame.upgrade().is_some());
        assert!(weak_source.upgrade().is_some());
        drop(removed_observation);
        let removed_frame = owner
            .remove_frame(session, 5, frame_id)
            .expect("remove frame");
        assert!(weak_frame.upgrade().is_none());
        assert!(weak_source.upgrade().is_some());
        drop(removed_frame);
        let removed_source = owner
            .remove_source(session, 6, source_id)
            .expect("remove source");
        assert!(weak_source.upgrade().is_none());
        drop(removed_source);

        let declared = owner
            .declare_source(session, 7, SourceKind::Synthetic, "replacement-source")
            .expect("source")
            .snapshot()
            .clone();
        let source_id = match declared.output(DeclarationKind::Evidence).declaration() {
            Declaration::Evidence(evidence) => evidence.sources()[0].source_id(),
            _ => panic!("evidence"),
        };
        owner
            .declare_frame(session, 8, source_id, 1, 0, 4, 3)
            .expect("frame");
        let frame_id = FrameId::from_parts(source_id, 1);
        owner
            .declare_observation(
                session,
                9,
                frame_id,
                Region::new(0, 0, 1, 1).expect("region"),
            )
            .expect("observation");
        let weak_source = Arc::downgrade(
            &owner
                .session
                .as_ref()
                .expect("session")
                .sources
                .get(&source_id.get())
                .expect("source entry")
                .record,
        );
        let weak_frame = Arc::downgrade(
            owner
                .session
                .as_ref()
                .expect("session")
                .frames
                .get(&frame_id)
                .expect("frame entry"),
        );
        let weak_observation = Arc::downgrade(
            owner
                .session
                .as_ref()
                .expect("session")
                .observations
                .get(&2)
                .expect("observation entry"),
        );
        let replaced = owner.replace(session, 10).expect("replace");
        assert!(weak_source.upgrade().is_none());
        assert!(weak_frame.upgrade().is_none());
        assert!(weak_observation.upgrade().is_none());
        let new_session = replaced.snapshot().session_id();
        drop(replaced);
        let declared = owner
            .declare_source(new_session, 1, SourceKind::Synthetic, "disposable-source")
            .expect("source")
            .snapshot()
            .clone();
        let source_id = match declared.output(DeclarationKind::Evidence).declaration() {
            Declaration::Evidence(evidence) => evidence.sources()[0].source_id(),
            _ => panic!("evidence"),
        };
        let weak_source = Arc::downgrade(
            &owner
                .session
                .as_ref()
                .expect("session")
                .sources
                .get(&source_id.get())
                .expect("source entry")
                .record,
        );
        let _disposed = owner.dispose(new_session, 2).expect("dispose");
        assert!(weak_source.upgrade().is_none());
    }
}

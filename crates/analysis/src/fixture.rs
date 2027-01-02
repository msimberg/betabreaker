//! Defines synthetic fixture manifests, byte verification, and planning replay.
//! Manifest text is limited to 1,048,576 bytes. Width and height fields are
//! limited to 4096 pixels, and native media reads are limited to 67,108,864
//! bytes per file. Byte sizes, timestamps, source sequences, and revisions use
//! canonical decimal strings. Unsigned forms reject leading zeros, plus signs,
//! fractions, exponents, and whitespace; positive forms also reject zero.
//! Signed forms reject `-0`. Fixtures are explicit test input, not automatic
//! session input or decoded display results.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::protocol::ProtocolHandler;
use crate::protocol::{
    AcceptedResponse, BindingDto, BodyProfileDto, CommandDto, ContactDto, DeclarationDto,
    DeclareFrameInputDto, DeclareObservationInputDto, DeclareSourceInputDto, ErrorCode, FrameIdDto,
    GoalDto, GoalLimbsDto, GravityDto, OperationRequest, OrientationDto, OriginDto, RegionDto,
    RejectedResponse, ResultDto, RouteBoundariesDto, RouteReferenceDto, SceneReferenceDto,
    SourceKindDto, StartDto, StartLimbsDto,
};
use crate::{
    BodyProfile, Contact, Declaration, DeclarationKind, DeferredRevision, DomainError, FrameId,
    Goal, GoalLimbs, Gravity, HoldId, NominalScale, Orientation, Origin, Region, RequestId,
    RouteBoundaries, RouteId, RouteReference, SceneId, SceneReference, SessionOwner, Snapshot,
    SourceId, SourceKind, Start, StartLimbs, parse_canonical_positive_u64,
    parse_canonical_signed_i64,
};

/// Fixture manifest format version, currently 1.
pub const FIXTURE_FORMAT: u32 = 1;
/// Maximum manifest text size of 1,048,576 bytes, inclusive.
pub const MAX_MANIFEST_BYTES: usize = 1_048_576;
/// Maximum width or height of 4096 pixels, inclusive.
pub const MAX_FIXTURE_DIMENSION: u32 = 4096;
/// Maximum native media file size of 67,108,864 bytes, inclusive.
pub const MAX_FIXTURE_FILE_BYTES: u64 = 67_108_864;

const ROOT_KEYS: [&str; 4] = ["format", "videos", "rgbaFrames", "planningFixtures"];
const VIDEO_KEYS: [&str; 13] = [
    "file",
    "containerFormat",
    "videoCodec",
    "rotationDegrees",
    "width",
    "height",
    "displayWidth",
    "displayHeight",
    "tkhdMatrix",
    "byteSize",
    "sha256",
    "timescale",
    "frames",
];
const FRAME_KEYS: [&str; 5] = [
    "index",
    "timestampMicroseconds",
    "durationMicroseconds",
    "sampleType",
    "expectedPanels",
];
const PANEL_KEYS: [&str; 3] = ["sampleRegion", "rgba", "rgbaTolerance"];
const REGION_KEYS: [&str; 4] = ["x", "y", "width", "height"];
const TOLERANCE_KEYS: [&str; 4] = ["r", "g", "b", "a"];
const RGBA_KEYS: [&str; 11] = [
    "file",
    "width",
    "height",
    "byteStride",
    "pixelFormat",
    "rowOrder",
    "alphaSemantics",
    "timestampMicroseconds",
    "sourceSequence",
    "byteSize",
    "sha256",
];
const PLAN_KEYS: [&str; 2] = ["name", "operations"];
const IDENTITY_MATRIX: [i32; 9] = [65536, 0, 0, 0, 65536, 0, 0, 0, 1_073_741_824];
const ROTATION_90_MATRIX: [i32; 9] = [0, 65536, 0, -65536, 0, 0, 0, 0, 1_073_741_824];
const ROTATION_270_MATRIX: [i32; 9] = [0, -65536, 0, 65536, 0, 0, 0, 0, 1_073_741_824];

/// Reports fixture validation, I/O, integrity, domain, and protocol failures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureError {
    InvalidJson,
    InvalidFormat,
    UnsupportedFormat,
    UnknownField,
    MissingField,
    InvalidField,
    InvalidPath,
    InvalidDecimal,
    NegativeTimestamp,
    SizeLimit,
    Unavailable,
    IntegrityMismatch,
    Domain(DomainError),
    Rejected(ErrorCode),
}

impl FixtureError {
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
            Self::SizeLimit => "size-limit",
            Self::Unavailable => "unavailable",
            Self::IntegrityMismatch => "integrity-mismatch",
            Self::Domain(_) => "domain-rejected",
            Self::Rejected(code) => code.name(),
        }
    }
}

impl fmt::Display for FixtureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Domain(error) => write!(formatter, "domain-rejected: {error:?}"),
            Self::Rejected(code) => formatter.write_str(code.name()),
            _ => formatter.write_str(self.code()),
        }
    }
}

impl std::error::Error for FixtureError {}

impl From<DomainError> for FixtureError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}

/// Defines versioned video, literal RGBA, and planning fixture input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureManifest {
    pub format: u32,
    pub videos: Vec<VideoFixture>,
    #[serde(rename = "rgbaFrames")]
    pub rgba_frames: Vec<RgbaFixture>,
    #[serde(rename = "planningFixtures")]
    pub planning_fixtures: Vec<PlanningFixture>,
}

impl FixtureManifest {
    /// Parses and validates manifest text up to `MAX_MANIFEST_BYTES`.
    /// Returns `FixtureError` with `size-limit`, `invalid-json`, or the applicable
    /// validation code. Accepted integer fields contain canonical integers.
    pub fn from_json(text: &str) -> Result<Self, FixtureError> {
        if text.len() > MAX_MANIFEST_BYTES {
            return Err(FixtureError::SizeLimit);
        }
        let mut value: Value = serde_json::from_str(text).map_err(|_| FixtureError::InvalidJson)?;
        validate_manifest_value(&value)?;
        normalize_json_integers(&mut value);
        serde_json::from_value(value).map_err(|_| FixtureError::InvalidField)
    }

    /// Decodes UTF-8 manifest bytes with the same cap and validation as `from_json`.
    /// Invalid UTF-8 returns `invalid-json`; oversized input returns `size-limit`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FixtureError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(FixtureError::SizeLimit);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| FixtureError::InvalidJson)?;
        Self::from_json(text)
    }

    /// Serializes compact manifest JSON. Returns `invalid-format` if serialization fails.
    pub fn to_json(&self) -> Result<String, FixtureError> {
        serde_json::to_string(self).map_err(|_| FixtureError::InvalidFormat)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoFixture {
    pub file: String,
    #[serde(rename = "containerFormat")]
    pub container_format: String,
    #[serde(rename = "videoCodec")]
    pub video_codec: String,
    #[serde(rename = "rotationDegrees")]
    pub rotation_degrees: u32,
    pub width: u32,
    pub height: u32,
    #[serde(rename = "displayWidth")]
    pub display_width: u32,
    #[serde(rename = "displayHeight")]
    pub display_height: u32,
    #[serde(rename = "tkhdMatrix")]
    pub tkhd_matrix: [i32; 9],
    #[serde(rename = "byteSize")]
    pub byte_size: String,
    pub sha256: String,
    pub timescale: u32,
    pub frames: Vec<VideoFrameExpectation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoFrameExpectation {
    pub index: u32,
    #[serde(rename = "timestampMicroseconds")]
    pub timestamp_microseconds: String,
    #[serde(rename = "durationMicroseconds")]
    pub duration_microseconds: String,
    #[serde(rename = "sampleType")]
    pub sample_type: SampleType,
    #[serde(rename = "expectedPanels")]
    pub expected_panels: Vec<PanelExpectation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SampleType {
    Key,
    Delta,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelExpectation {
    #[serde(rename = "sampleRegion")]
    pub sample_region: RegionDto,
    pub rgba: [u8; 4],
    #[serde(rename = "rgbaTolerance")]
    pub rgba_tolerance: RgbaTolerance,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RgbaTolerance {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RgbaFixture {
    pub file: String,
    pub width: u32,
    pub height: u32,
    #[serde(rename = "byteStride")]
    pub byte_stride: u32,
    #[serde(rename = "pixelFormat")]
    pub pixel_format: String,
    #[serde(rename = "rowOrder")]
    pub row_order: String,
    #[serde(rename = "alphaSemantics")]
    pub alpha_semantics: String,
    #[serde(rename = "timestampMicroseconds")]
    pub timestamp_microseconds: String,
    #[serde(rename = "sourceSequence")]
    pub source_sequence: String,
    #[serde(rename = "byteSize")]
    pub byte_size: String,
    pub sha256: String,
}

/// Defines explicit synthetic operations applied in array order.
/// Source indexes refer to earlier `declare-source` operations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanningFixture {
    pub name: String,
    pub operations: Vec<PlanningStep>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PlanningStep {
    DeclareSource {
        name: String,
    },
    DeclareFrame {
        #[serde(rename = "sourceIndex")]
        source_index: u32,
        #[serde(rename = "sourceSequence")]
        source_sequence: String,
        #[serde(rename = "timestampMicroseconds")]
        timestamp_microseconds: String,
        width: u32,
        height: u32,
    },
    DeclareObservation {
        #[serde(rename = "sourceIndex")]
        source_index: u32,
        #[serde(rename = "sourceSequence")]
        source_sequence: String,
        region: RegionDto,
    },
    SetOrientation {
        #[serde(rename = "sceneId")]
        scene_id: String,
        revision: String,
        up: [f64; 3],
        forward: [f64; 3],
    },
    SetGravity {
        #[serde(rename = "sceneId")]
        scene_id: String,
        revision: String,
        down: [f64; 3],
    },
    SetNominalScale {
        #[serde(rename = "sceneId")]
        scene_id: String,
        revision: String,
        #[serde(rename = "sceneUnitsPerNominalUnit")]
        scene_units_per_nominal_unit: f64,
    },
    SetBodyProfile {
        #[serde(rename = "sceneId")]
        scene_id: String,
        revision: String,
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
    SetRouteBoundaries {
        route: Option<RouteInput>,
        start: StartInput,
        goal: GoalInput,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteInput {
    #[serde(rename = "routeId")]
    pub route_id: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case", deny_unknown_fields)]
pub enum StartInput {
    Unresolved,
    Declared { limbs: StartLimbsInput },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartLimbsInput {
    #[serde(rename = "leftHand")]
    pub left_hand: Vec<ContactInput>,
    #[serde(rename = "rightHand")]
    pub right_hand: Vec<ContactInput>,
    #[serde(rename = "leftFoot")]
    pub left_foot: Vec<ContactInput>,
    #[serde(rename = "rightFoot")]
    pub right_foot: Vec<ContactInput>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GoalInput {
    Unresolved,
    TopOut,
    RequiredSupports { limbs: GoalLimbsInput },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalLimbsInput {
    #[serde(rename = "leftHand")]
    pub left_hand: Option<Vec<ContactInput>>,
    #[serde(rename = "rightHand")]
    pub right_hand: Option<Vec<ContactInput>>,
    #[serde(rename = "leftFoot")]
    pub left_foot: Option<Vec<ContactInput>>,
    #[serde(rename = "rightFoot")]
    pub right_foot: Option<Vec<ContactInput>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ContactInput {
    OffWall,
    Hold {
        #[serde(rename = "holdId")]
        hold_id: String,
    },
}

#[derive(Clone, Debug)]
pub struct PlanningOutcome {
    snapshots: Vec<Snapshot>,
}

impl PlanningOutcome {
    /// Borrows snapshots owned by this outcome. The first follows creation, and
    /// each later snapshot follows one accepted operation.
    pub fn snapshots(&self) -> &[Snapshot] {
        &self.snapshots
    }
}

/// Validates RGBA dimensions, stride, canonical byte size, length, and SHA-256.
/// Returns an owned copy of `bytes`. Failures use `invalid-field`, `size-limit`,
/// `invalid-decimal`, or `integrity-mismatch` codes.
pub fn load_rgba_bytes(entry: &RgbaFixture, bytes: &[u8]) -> Result<Vec<u8>, FixtureError> {
    validate_dimension(entry.width)?;
    validate_dimension(entry.height)?;
    let expected_stride = entry
        .width
        .checked_mul(4)
        .ok_or(FixtureError::InvalidField)?;
    if entry.byte_stride != expected_stride {
        return Err(FixtureError::InvalidField);
    }
    let expected_size = expected_len(entry.width, entry.height)?;
    let byte_size = parse_canonical_positive_u64(&entry.byte_size)
        .map_err(|()| FixtureError::InvalidDecimal)?;
    if byte_size != expected_size {
        return Err(FixtureError::InvalidField);
    }
    if bytes.len() as u64 != expected_size || sha256_hex(bytes) != entry.sha256 {
        return Err(FixtureError::IntegrityMismatch);
    }
    Ok(bytes.to_vec())
}

/// Checks canonical byte size, input length, and SHA-256 without decoding video.
/// Failures use `invalid-decimal` or `integrity-mismatch` codes.
pub fn verify_video_bytes(entry: &VideoFixture, bytes: &[u8]) -> Result<(), FixtureError> {
    let byte_size = parse_canonical_positive_u64(&entry.byte_size)
        .map_err(|()| FixtureError::InvalidDecimal)?;
    if byte_size != bytes.len() as u64 || sha256_hex(bytes) != entry.sha256 {
        return Err(FixtureError::IntegrityMismatch);
    }
    Ok(())
}

fn expected_len(width: u32, height: u32) -> Result<u64, FixtureError> {
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|value| value.checked_mul(4))
        .ok_or(FixtureError::InvalidField)
}

fn validate_dimension(value: u32) -> Result<(), FixtureError> {
    if value == 0 {
        return Err(FixtureError::InvalidField);
    }
    if value > MAX_FIXTURE_DIMENSION {
        return Err(FixtureError::SizeLimit);
    }
    Ok(())
}

/// Loads a manifest from a native regular file with a 1,048,576-byte cap.
/// I/O failures return `unavailable`, symlinks and other file types return
/// `invalid-path`, and oversized input returns `size-limit`. JSON failures use
/// their validation codes. Metadata checks do not provide atomic O_NOFOLLOW
/// semantics.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_fixture_manifest(path: &std::path::Path) -> Result<FixtureManifest, FixtureError> {
    let bytes = read_file_bounded(path, MAX_MANIFEST_BYTES as u64, None)?;
    FixtureManifest::from_bytes(&bytes)
}

/// Owns a validated manifest and canonical directory for native fixture reads.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct FixtureSet {
    manifest: FixtureManifest,
    root: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl FixtureSet {
    /// Loads `manifest.json` and eagerly verifies every referenced media file.
    /// The directory must be a non-symlink native directory. Failures use
    /// `unavailable`, `invalid-path`, `size-limit`, and the applicable manifest
    /// or media loader codes.
    pub fn load(dir: &std::path::Path) -> Result<Self, FixtureError> {
        use std::fs;

        let metadata = fs::symlink_metadata(dir).map_err(|_| FixtureError::Unavailable)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(FixtureError::InvalidPath);
        }
        let root = fs::canonicalize(dir).map_err(|_| FixtureError::Unavailable)?;
        let manifest = load_fixture_manifest(&dir.join("manifest.json"))?;
        let set = Self { manifest, root };
        for entry in &set.manifest.videos {
            set.load_video(entry)?;
        }
        for entry in &set.manifest.rgba_frames {
            set.load_rgba(entry)?;
        }
        Ok(set)
    }

    pub fn manifest(&self) -> &FixtureManifest {
        &self.manifest
    }

    /// Reads and verifies one video below this set's root. Returns an owned byte vector.
    /// Failures use `invalid-path`, `unavailable`, `size-limit`, `invalid-decimal`,
    /// or `integrity-mismatch`. Metadata checks do not provide atomic O_NOFOLLOW
    /// semantics.
    pub fn load_video(&self, entry: &VideoFixture) -> Result<Vec<u8>, FixtureError> {
        let bytes = self.read_entry(&entry.file)?;
        verify_video_bytes(entry, &bytes)?;
        Ok(bytes)
    }

    /// Reads and verifies one RGBA file below this set's root. Returns an owned byte vector.
    /// Failures use `invalid-path`, `unavailable`, `size-limit`, `invalid-field`,
    /// `invalid-decimal`, or `integrity-mismatch`. Metadata checks do not provide
    /// atomic O_NOFOLLOW semantics.
    pub fn load_rgba(&self, entry: &RgbaFixture) -> Result<Vec<u8>, FixtureError> {
        let bytes = self.read_entry(&entry.file)?;
        load_rgba_bytes(entry, &bytes)
    }

    fn read_entry(&self, file: &str) -> Result<Vec<u8>, FixtureError> {
        validate_bare_filename(file)?;
        let path = self.root.join(file);
        read_file_bounded(&path, MAX_FIXTURE_FILE_BYTES, Some(&self.root))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_file_bounded(
    path: &std::path::Path,
    cap: u64,
    containment_root: Option<&std::path::Path>,
) -> Result<Vec<u8>, FixtureError> {
    use std::fs;
    use std::io::Read;

    let metadata = fs::symlink_metadata(path).map_err(|_| FixtureError::Unavailable)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(FixtureError::InvalidPath);
    }
    if let Some(root) = containment_root {
        let canonical = fs::canonicalize(path).map_err(|_| FixtureError::Unavailable)?;
        if !canonical.starts_with(root) {
            return Err(FixtureError::InvalidPath);
        }
    }
    if metadata.len() > cap {
        return Err(FixtureError::SizeLimit);
    }
    let file = fs::File::open(path).map_err(|_| FixtureError::Unavailable)?;
    let mut bytes = Vec::new();
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FixtureError::Unavailable)?;
    if bytes.len() as u64 > cap {
        return Err(FixtureError::SizeLimit);
    }
    Ok(bytes)
}

fn validate_bare_filename(value: &str) -> Result<(), FixtureError> {
    let bytes = value.as_bytes();
    if bytes.is_empty()
        || bytes.len() > 128
        || !bytes[0].is_ascii_alphanumeric()
        || !bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(FixtureError::InvalidPath);
    }
    Ok(())
}

fn validate_manifest_value(value: &Value) -> Result<(), FixtureError> {
    let root = value.as_object().ok_or(FixtureError::InvalidFormat)?;
    check_keys(root, &ROOT_KEYS, &ROOT_KEYS)?;
    let format = number_field(root, "format")?;
    if format.fract() != 0.0 {
        return Err(FixtureError::InvalidField);
    }
    if format != f64::from(FIXTURE_FORMAT) {
        return Err(FixtureError::UnsupportedFormat);
    }

    let videos = array_field(root, "videos")?;
    validate_array_len(videos, 16, true)?;
    for video in videos {
        validate_video_fields(video)?;
    }

    let rgba_frames = array_field(root, "rgbaFrames")?;
    validate_array_len(rgba_frames, 16, true)?;
    for rgba in rgba_frames {
        validate_rgba_fields(rgba)?;
    }

    let plans = array_field(root, "planningFixtures")?;
    validate_array_len(plans, 64, true)?;
    for plan in plans {
        validate_plan(plan)?;
    }

    validate_manifest_cross_fields(root)
}

fn validate_video_fields(value: &Value) -> Result<(), FixtureError> {
    let video = nested_object(value)?;
    check_keys(video, &VIDEO_KEYS, &VIDEO_KEYS)?;
    validate_file_field(video, "file", ".mp4")?;
    if string_field(video, "containerFormat")? != "mp4" {
        return Err(FixtureError::InvalidField);
    }
    let codec = string_field(video, "videoCodec")?;
    if !(3..=32).contains(&codec.len())
        || !codec
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
    {
        return Err(FixtureError::InvalidField);
    }
    let rotation = u32_field(video, "rotationDegrees")?;
    if !matches!(rotation, 0 | 90 | 270) {
        return Err(FixtureError::InvalidField);
    }
    validate_dimension(u32_field(video, "width")?)?;
    validate_dimension(u32_field(video, "height")?)?;
    if u32_field(video, "displayWidth")? == 0 || u32_field(video, "displayHeight")? == 0 {
        return Err(FixtureError::InvalidField);
    }
    let matrix = array_field(video, "tkhdMatrix")?;
    if matrix.len() != 9 {
        return Err(FixtureError::InvalidField);
    }
    for value in matrix {
        i32_value(value)?;
    }
    positive_decimal_field(video, "byteSize")?;
    validate_sha_field(video)?;
    if u32_field(video, "timescale")? != 1_000_000 {
        return Err(FixtureError::InvalidField);
    }
    let frames = array_field(video, "frames")?;
    validate_array_len(frames, 1024, true)?;
    for frame in frames {
        validate_frame_fields(frame)?;
    }
    Ok(())
}

fn validate_frame_fields(value: &Value) -> Result<(), FixtureError> {
    let frame = nested_object(value)?;
    check_keys(frame, &FRAME_KEYS, &FRAME_KEYS)?;
    if u32_field(frame, "index")? > 1023 {
        return Err(FixtureError::InvalidField);
    }
    non_negative_timestamp_field(frame, "timestampMicroseconds")?;
    positive_decimal_field(frame, "durationMicroseconds")?;
    if !matches!(string_field(frame, "sampleType")?, "key" | "delta") {
        return Err(FixtureError::InvalidField);
    }
    let panels = array_field(frame, "expectedPanels")?;
    if panels.len() != 4 {
        return Err(FixtureError::InvalidField);
    }
    for panel in panels {
        validate_panel(panel)?;
    }
    Ok(())
}

fn validate_panel(value: &Value) -> Result<(), FixtureError> {
    let panel = nested_object(value)?;
    check_keys(panel, &PANEL_KEYS, &PANEL_KEYS)?;
    validate_region(
        panel
            .get("sampleRegion")
            .ok_or(FixtureError::MissingField)?,
    )?;
    validate_byte_array(panel.get("rgba").ok_or(FixtureError::MissingField)?)?;
    let tolerance = nested_object(
        panel
            .get("rgbaTolerance")
            .ok_or(FixtureError::MissingField)?,
    )?;
    check_keys(tolerance, &TOLERANCE_KEYS, &TOLERANCE_KEYS)?;
    for key in TOLERANCE_KEYS {
        byte_value(tolerance.get(key).ok_or(FixtureError::MissingField)?)?;
    }
    Ok(())
}

fn validate_rgba_fields(value: &Value) -> Result<(), FixtureError> {
    let rgba = nested_object(value)?;
    check_keys(rgba, &RGBA_KEYS, &RGBA_KEYS)?;
    validate_file_field(rgba, "file", ".rgba")?;
    let width = u32_field(rgba, "width")?;
    validate_dimension(width)?;
    validate_dimension(u32_field(rgba, "height")?)?;
    if u32_field(rgba, "byteStride")? != width.checked_mul(4).ok_or(FixtureError::InvalidField)? {
        return Err(FixtureError::InvalidField);
    }
    if string_field(rgba, "pixelFormat")? != "rgba8"
        || string_field(rgba, "rowOrder")? != "top-to-bottom"
        || string_field(rgba, "alphaSemantics")? != "source-alpha-exact"
    {
        return Err(FixtureError::InvalidField);
    }
    non_negative_timestamp_field(rgba, "timestampMicroseconds")?;
    positive_decimal_field(rgba, "sourceSequence")?;
    positive_decimal_field(rgba, "byteSize")?;
    validate_sha_field(rgba)
}

fn validate_plan(value: &Value) -> Result<(), FixtureError> {
    let plan = nested_object(value)?;
    check_keys(plan, &PLAN_KEYS, &PLAN_KEYS)?;
    let name = string_field(plan, "name")?;
    if name.is_empty() || name.len() > 128 {
        return Err(FixtureError::InvalidField);
    }
    let operations = array_field(plan, "operations")?;
    validate_array_len(operations, 512, true)?;
    for operation in operations {
        validate_planning_step_fields(operation)?;
    }
    let mut source_count = 0_u32;
    for operation in operations {
        let object = nested_object(operation)?;
        match string_field(object, "operation")? {
            "declare-source" => {
                source_count = source_count
                    .checked_add(1)
                    .ok_or(FixtureError::InvalidField)?;
            }
            "declare-frame" | "declare-observation"
                if u32_field(object, "sourceIndex")? >= source_count =>
            {
                return Err(FixtureError::InvalidField);
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_planning_step_fields(value: &Value) -> Result<(), FixtureError> {
    let step = nested_object(value)?;
    let operation = string_field(step, "operation")?;
    let keys: &[&str] = match operation {
        "declare-source" => &["operation", "name"],
        "declare-frame" => &[
            "operation",
            "sourceIndex",
            "sourceSequence",
            "timestampMicroseconds",
            "width",
            "height",
        ],
        "declare-observation" => &["operation", "sourceIndex", "sourceSequence", "region"],
        "set-orientation" => &["operation", "sceneId", "revision", "up", "forward"],
        "set-gravity" => &["operation", "sceneId", "revision", "down"],
        "set-nominal-scale" => &[
            "operation",
            "sceneId",
            "revision",
            "sceneUnitsPerNominalUnit",
        ],
        "set-body-profile" => &[
            "operation",
            "sceneId",
            "revision",
            "shoulderWidth",
            "hipWidth",
            "torsoLength",
            "armReach",
            "legReach",
            "centerOfMassAboveHip",
        ],
        "set-route-boundaries" => &["operation", "route", "start", "goal"],
        _ => return Err(FixtureError::InvalidField),
    };
    check_keys(step, keys, keys)?;
    match operation {
        "declare-source" => {
            let name = string_field(step, "name")?;
            if name.is_empty() || name.len() > 256 {
                return Err(FixtureError::InvalidField);
            }
        }
        "declare-frame" => {
            u32_field(step, "sourceIndex")?;
            positive_decimal_field(step, "sourceSequence")?;
            signed_decimal_field(step, "timestampMicroseconds")?;
            validate_dimension(u32_field(step, "width")?)?;
            validate_dimension(u32_field(step, "height")?)?;
        }
        "declare-observation" => {
            u32_field(step, "sourceIndex")?;
            positive_decimal_field(step, "sourceSequence")?;
            validate_region(step.get("region").ok_or(FixtureError::MissingField)?)?;
        }
        "set-orientation" => {
            validate_scene_fields(step)?;
            validate_vector(step.get("up").ok_or(FixtureError::MissingField)?)?;
            validate_vector(step.get("forward").ok_or(FixtureError::MissingField)?)?;
        }
        "set-gravity" => {
            validate_scene_fields(step)?;
            validate_vector(step.get("down").ok_or(FixtureError::MissingField)?)?;
        }
        "set-nominal-scale" => {
            validate_scene_fields(step)?;
            finite_float_field(step, "sceneUnitsPerNominalUnit")?;
        }
        "set-body-profile" => {
            validate_scene_fields(step)?;
            for key in [
                "shoulderWidth",
                "hipWidth",
                "torsoLength",
                "armReach",
                "legReach",
                "centerOfMassAboveHip",
            ] {
                finite_float_field(step, key)?;
            }
        }
        "set-route-boundaries" => {
            validate_route_input(step.get("route").ok_or(FixtureError::MissingField)?)?;
            validate_start_input(step.get("start").ok_or(FixtureError::MissingField)?)?;
            validate_goal_input(step.get("goal").ok_or(FixtureError::MissingField)?)?;
        }
        _ => return Err(FixtureError::InvalidField),
    }
    Ok(())
}

fn validate_scene_fields(step: &Map<String, Value>) -> Result<(), FixtureError> {
    validate_opaque_field(step, "sceneId")?;
    validate_deferred_revision_field(step, "revision")
}

fn validate_route_input(value: &Value) -> Result<(), FixtureError> {
    if value.is_null() {
        return Ok(());
    }
    let route = nested_object(value)?;
    const KEYS: [&str; 2] = ["routeId", "revision"];
    check_keys(route, &KEYS, &KEYS)?;
    validate_opaque_field(route, "routeId")?;
    validate_deferred_revision_field(route, "revision")
}

fn validate_start_input(value: &Value) -> Result<(), FixtureError> {
    let start = nested_object(value)?;
    match string_field(start, "status")? {
        "unresolved" => check_keys(start, &["status"], &["status"]),
        "declared" => {
            const KEYS: [&str; 2] = ["status", "limbs"];
            check_keys(start, &KEYS, &KEYS)?;
            validate_start_limbs(start.get("limbs").ok_or(FixtureError::MissingField)?)
        }
        _ => Err(FixtureError::InvalidField),
    }
}

fn validate_start_limbs(value: &Value) -> Result<(), FixtureError> {
    let limbs = nested_object(value)?;
    const KEYS: [&str; 4] = ["leftHand", "rightHand", "leftFoot", "rightFoot"];
    check_keys(limbs, &KEYS, &KEYS)?;
    for key in KEYS {
        validate_contacts(limbs.get(key).ok_or(FixtureError::MissingField)?, false)?;
    }
    Ok(())
}

fn validate_goal_input(value: &Value) -> Result<(), FixtureError> {
    let goal = nested_object(value)?;
    match string_field(goal, "status")? {
        "unresolved" | "top-out" => check_keys(goal, &["status"], &["status"]),
        "required-supports" => {
            const KEYS: [&str; 2] = ["status", "limbs"];
            check_keys(goal, &KEYS, &KEYS)?;
            validate_goal_limbs(goal.get("limbs").ok_or(FixtureError::MissingField)?)
        }
        _ => Err(FixtureError::InvalidField),
    }
}

fn validate_goal_limbs(value: &Value) -> Result<(), FixtureError> {
    let limbs = nested_object(value)?;
    const KEYS: [&str; 4] = ["leftHand", "rightHand", "leftFoot", "rightFoot"];
    check_keys(limbs, &KEYS, &KEYS)?;
    for key in KEYS {
        validate_contacts(limbs.get(key).ok_or(FixtureError::MissingField)?, true)?;
    }
    Ok(())
}

fn validate_contacts(value: &Value, nullable: bool) -> Result<(), FixtureError> {
    if nullable && value.is_null() {
        return Ok(());
    }
    let contacts = value.as_array().ok_or(FixtureError::InvalidField)?;
    for contact in contacts {
        let contact = nested_object(contact)?;
        match string_field(contact, "kind")? {
            "off-wall" => check_keys(contact, &["kind"], &["kind"])?,
            "hold" => {
                const KEYS: [&str; 2] = ["kind", "holdId"];
                check_keys(contact, &KEYS, &KEYS)?;
                validate_opaque_field(contact, "holdId")?;
            }
            _ => return Err(FixtureError::InvalidField),
        }
    }
    Ok(())
}

fn validate_manifest_cross_fields(root: &Map<String, Value>) -> Result<(), FixtureError> {
    let mut files = std::collections::BTreeSet::new();
    for value in array_field(root, "videos")? {
        let video = nested_object(value)?;
        let file = string_field(video, "file")?;
        if !files.insert(file) {
            return Err(FixtureError::InvalidField);
        }
        validate_video_cross_fields(video)?;
    }
    for value in array_field(root, "rgbaFrames")? {
        let rgba = nested_object(value)?;
        let file = string_field(rgba, "file")?;
        if !files.insert(file) {
            return Err(FixtureError::InvalidField);
        }
        let expected = expected_len(u32_field(rgba, "width")?, u32_field(rgba, "height")?)?;
        let actual = parse_canonical_positive_u64(string_field(rgba, "byteSize")?)
            .map_err(|()| FixtureError::InvalidDecimal)?;
        if actual != expected {
            return Err(FixtureError::InvalidField);
        }
    }
    let mut names = std::collections::BTreeSet::new();
    for value in array_field(root, "planningFixtures")? {
        let name = string_field(nested_object(value)?, "name")?;
        if !names.insert(name) {
            return Err(FixtureError::InvalidField);
        }
    }
    Ok(())
}

fn validate_video_cross_fields(video: &Map<String, Value>) -> Result<(), FixtureError> {
    let width = u32_field(video, "width")?;
    let height = u32_field(video, "height")?;
    let rotation = u32_field(video, "rotationDegrees")?;
    let (expected_width, expected_height, expected_matrix) = match rotation {
        0 => (width, height, IDENTITY_MATRIX),
        90 => (height, width, ROTATION_90_MATRIX),
        270 => (height, width, ROTATION_270_MATRIX),
        _ => return Err(FixtureError::InvalidField),
    };
    if u32_field(video, "displayWidth")? != expected_width
        || u32_field(video, "displayHeight")? != expected_height
    {
        return Err(FixtureError::InvalidField);
    }
    let matrix = array_field(video, "tkhdMatrix")?
        .iter()
        .map(i32_value)
        .collect::<Result<Vec<_>, _>>()?;
    if matrix.as_slice() != expected_matrix {
        return Err(FixtureError::InvalidField);
    }
    for (index, value) in array_field(video, "frames")?.iter().enumerate() {
        let frame = nested_object(value)?;
        if u32_field(frame, "index")? != index as u32 {
            return Err(FixtureError::InvalidField);
        }
        for panel in array_field(frame, "expectedPanels")? {
            let panel = nested_object(panel)?;
            let region = validate_region(
                panel
                    .get("sampleRegion")
                    .ok_or(FixtureError::MissingField)?,
            )?;
            if region
                .x
                .checked_add(region.width)
                .ok_or(FixtureError::InvalidField)?
                > expected_width
                || region
                    .y
                    .checked_add(region.height)
                    .ok_or(FixtureError::InvalidField)?
                    > expected_height
            {
                return Err(FixtureError::InvalidField);
            }
        }
    }
    Ok(())
}

fn validate_region(value: &Value) -> Result<RegionDto, FixtureError> {
    let region = nested_object(value)?;
    check_keys(region, &REGION_KEYS, &REGION_KEYS)?;
    let parsed = RegionDto {
        x: u32_field(region, "x")?,
        y: u32_field(region, "y")?,
        width: u32_field(region, "width")?,
        height: u32_field(region, "height")?,
    };
    if parsed.width == 0 || parsed.height == 0 {
        return Err(FixtureError::InvalidField);
    }
    parsed
        .x
        .checked_add(parsed.width)
        .ok_or(FixtureError::InvalidField)?;
    parsed
        .y
        .checked_add(parsed.height)
        .ok_or(FixtureError::InvalidField)?;
    Ok(parsed)
}

fn validate_byte_array(value: &Value) -> Result<(), FixtureError> {
    let values = value.as_array().ok_or(FixtureError::InvalidField)?;
    if values.len() != 4 {
        return Err(FixtureError::InvalidField);
    }
    for value in values {
        byte_value(value)?;
    }
    Ok(())
}

fn validate_vector(value: &Value) -> Result<(), FixtureError> {
    let values = value.as_array().ok_or(FixtureError::InvalidField)?;
    if values.len() != 3 {
        return Err(FixtureError::InvalidField);
    }
    for value in values {
        finite_float(value)?;
    }
    Ok(())
}

fn validate_file_field(
    object: &Map<String, Value>,
    key: &str,
    suffix: &str,
) -> Result<(), FixtureError> {
    let value = string_field(object, key)?;
    validate_bare_filename(value)?;
    if !value.ends_with(suffix) {
        return Err(FixtureError::InvalidField);
    }
    Ok(())
}

fn validate_sha_field(object: &Map<String, Value>) -> Result<(), FixtureError> {
    let value = string_field(object, "sha256")?;
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(FixtureError::InvalidField);
    }
    Ok(())
}

fn validate_opaque_field(object: &Map<String, Value>, key: &str) -> Result<(), FixtureError> {
    if crate::valid_opaque_identifier(string_field(object, key)?) {
        Ok(())
    } else {
        Err(FixtureError::InvalidField)
    }
}

fn validate_deferred_revision_field(
    object: &Map<String, Value>,
    key: &str,
) -> Result<(), FixtureError> {
    let value = string_field(object, key)?;
    if crate::valid_opaque_identifier(value) && value != "latest" {
        Ok(())
    } else {
        Err(FixtureError::InvalidField)
    }
}

fn non_negative_timestamp_field(
    object: &Map<String, Value>,
    key: &str,
) -> Result<(), FixtureError> {
    let value = parse_canonical_signed_i64(string_field(object, key)?)
        .map_err(|()| FixtureError::InvalidDecimal)?;
    if value < 0 {
        return Err(FixtureError::NegativeTimestamp);
    }
    Ok(())
}

fn positive_decimal_field(object: &Map<String, Value>, key: &str) -> Result<u64, FixtureError> {
    parse_canonical_positive_u64(string_field(object, key)?)
        .map_err(|()| FixtureError::InvalidDecimal)
}

fn signed_decimal_field(object: &Map<String, Value>, key: &str) -> Result<i64, FixtureError> {
    parse_canonical_signed_i64(string_field(object, key)?)
        .map_err(|()| FixtureError::InvalidDecimal)
}

fn finite_float_field(object: &Map<String, Value>, key: &str) -> Result<f64, FixtureError> {
    finite_float(object.get(key).ok_or(FixtureError::MissingField)?)
}

fn finite_float(value: &Value) -> Result<f64, FixtureError> {
    let number = value.as_f64().ok_or(FixtureError::InvalidField)?;
    if number.is_finite() {
        Ok(number)
    } else {
        Err(FixtureError::InvalidField)
    }
}

fn number_field(object: &Map<String, Value>, key: &str) -> Result<f64, FixtureError> {
    finite_float(object.get(key).ok_or(FixtureError::MissingField)?)
}

fn u32_field(object: &Map<String, Value>, key: &str) -> Result<u32, FixtureError> {
    let value = number_field(object, key)?;
    if value.fract() != 0.0 || !(0.0..=4_294_967_295.0).contains(&value) {
        return Err(FixtureError::InvalidField);
    }
    Ok(value as u32)
}

fn i32_value(value: &Value) -> Result<i32, FixtureError> {
    let number = finite_float(value)?;
    if number.fract() != 0.0 || !(-2_147_483_648.0..=2_147_483_647.0).contains(&number) {
        return Err(FixtureError::InvalidField);
    }
    Ok(number as i32)
}

fn byte_value(value: &Value) -> Result<u8, FixtureError> {
    let number = finite_float(value)?;
    if number.fract() != 0.0 || !(0.0..=255.0).contains(&number) {
        return Err(FixtureError::InvalidField);
    }
    Ok(number as u8)
}

fn string_field<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a str, FixtureError> {
    object
        .get(key)
        .ok_or(FixtureError::MissingField)?
        .as_str()
        .ok_or(FixtureError::InvalidField)
}

fn array_field<'a>(
    object: &'a Map<String, Value>,
    key: &str,
) -> Result<&'a Vec<Value>, FixtureError> {
    object
        .get(key)
        .ok_or(FixtureError::MissingField)?
        .as_array()
        .ok_or(FixtureError::InvalidField)
}

fn nested_object(value: &Value) -> Result<&Map<String, Value>, FixtureError> {
    value.as_object().ok_or(FixtureError::InvalidField)
}

fn validate_array_len(
    values: &[Value],
    maximum: usize,
    non_empty: bool,
) -> Result<(), FixtureError> {
    if values.len() > maximum {
        return Err(FixtureError::SizeLimit);
    }
    if non_empty && values.is_empty() {
        return Err(FixtureError::InvalidField);
    }
    Ok(())
}

fn check_keys(
    object: &Map<String, Value>,
    allowed: &[&str],
    required: &[&str],
) -> Result<(), FixtureError> {
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(FixtureError::UnknownField);
    }
    if required.iter().any(|key| !object.contains_key(*key)) {
        return Err(FixtureError::MissingField);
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
            } else if let Some(float) = number.as_f64()
                && float.is_finite()
                && float.fract() == 0.0
                && (-2_147_483_648.0..0.0).contains(&float)
            {
                *value = Value::from(float as i64);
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

#[allow(clippy::large_enum_variant)]
enum PreparedInput {
    DeclareSource {
        name: String,
        dto: DeclareSourceInputDto,
    },
    DeclareFrame {
        source_id: SourceId,
        source_sequence: u64,
        timestamp_microseconds: i64,
        width: u32,
        height: u32,
        dto: DeclareFrameInputDto,
    },
    DeclareObservation {
        frame_id: FrameId,
        region: Region,
        dto: DeclareObservationInputDto,
    },
    SetOrientation {
        value: Orientation,
        dto: OrientationDto,
    },
    SetGravity {
        value: Gravity,
        dto: GravityDto,
    },
    SetNominalScale {
        value: NominalScale,
        dto: crate::protocol::NominalScaleDto,
    },
    SetBodyProfile {
        value: BodyProfile,
        dto: BodyProfileDto,
    },
    SetRouteBoundaries {
        value: RouteBoundaries,
        dto: RouteBoundariesDto,
    },
}

impl PlanningFixture {
    /// Creates a session on a fresh owner and applies synthetic operations in order.
    /// An active owner returns `domain-rejected`. Earlier accepted steps remain
    /// applied when a later step fails; the failing domain mutation is atomic.
    /// The outcome contains snapshots for creation and each accepted operation.
    pub fn apply_to_session(
        &self,
        owner: &mut SessionOwner,
    ) -> Result<PlanningOutcome, FixtureError> {
        let created = owner.create()?;
        let session_id = created.session_id();
        let mut expected_revision = created.session_revision();
        let mut snapshots = vec![created];
        let mut source_ids = Vec::new();
        let mut source_id_texts = Vec::new();

        for step in &self.operations {
            let prepared = prepare_input(step, &source_ids, &source_id_texts)?;
            let declares_source = matches!(step, PlanningStep::DeclareSource { .. });
            let outcome = match prepared {
                PreparedInput::DeclareSource { name, .. } => owner.declare_source(
                    session_id,
                    expected_revision,
                    SourceKind::Synthetic,
                    &name,
                )?,
                PreparedInput::DeclareFrame {
                    source_id,
                    source_sequence,
                    timestamp_microseconds,
                    width,
                    height,
                    ..
                } => owner.declare_frame(
                    session_id,
                    expected_revision,
                    source_id,
                    source_sequence,
                    timestamp_microseconds,
                    width,
                    height,
                )?,
                PreparedInput::DeclareObservation {
                    frame_id, region, ..
                } => owner.declare_observation(session_id, expected_revision, frame_id, region)?,
                PreparedInput::SetOrientation { value, .. } => {
                    owner.set_orientation(session_id, expected_revision, value)?
                }
                PreparedInput::SetGravity { value, .. } => {
                    owner.set_gravity(session_id, expected_revision, value)?
                }
                PreparedInput::SetNominalScale { value, .. } => {
                    owner.set_nominal_scale(session_id, expected_revision, value)?
                }
                PreparedInput::SetBodyProfile { value, .. } => {
                    owner.set_body_profile(session_id, expected_revision, value)?
                }
                PreparedInput::SetRouteBoundaries { value, .. } => {
                    owner.set_route_boundaries(session_id, expected_revision, value)?
                }
            };
            if declares_source {
                let source_id = latest_native_source(outcome.snapshot())?;
                source_ids.push(source_id);
                source_id_texts.push(source_id.to_string());
            }
            expected_revision = outcome.snapshot().session_revision();
            snapshots.push(outcome.snapshot().clone());
        }
        Ok(PlanningOutcome { snapshots })
    }

    /// Applies operations through a fresh protocol handler, starting with create.
    /// On success, returns request and response text for create and each operation.
    /// Rejected responses return `FixtureError::Rejected` with the protocol code;
    /// malformed transport returns `invalid-format`. Earlier accepted handler
    /// changes are not rolled back after a later failure.
    pub fn apply_to_protocol(
        &self,
        handler: &mut ProtocolHandler,
    ) -> Result<Vec<(String, String)>, FixtureError> {
        let mut next_request_id = 1_u64;
        let (create_request, create_response, created) =
            dispatch(handler, CommandDto::Create, &mut next_request_id)?;
        let created_snapshot = match &created.result {
            ResultDto::Snapshot { snapshot } => snapshot,
            _ => return Err(FixtureError::InvalidFormat),
        };
        if created_snapshot.session_id != created.session_id
            || created_snapshot.session_revision != created.session_revision
        {
            return Err(FixtureError::InvalidFormat);
        }
        let mut pairs = vec![(create_request, create_response)];
        let mut session_id = created.session_id.clone();
        let mut expected_revision = created.session_revision.clone();
        let mut source_ids = Vec::new();
        let mut source_id_texts = Vec::new();

        for step in &self.operations {
            let prepared = prepare_input(step, &source_ids, &source_id_texts)?;
            let declares_source = matches!(step, PlanningStep::DeclareSource { .. });
            let command = match prepared {
                PreparedInput::DeclareSource { dto, .. } => CommandDto::DeclareSource {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::DeclareFrame { dto, .. } => CommandDto::DeclareFrame {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::DeclareObservation { dto, .. } => CommandDto::DeclareObservation {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::SetOrientation { dto, .. } => CommandDto::SetOrientation {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::SetGravity { dto, .. } => CommandDto::SetGravity {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::SetNominalScale { dto, .. } => CommandDto::SetNominalScale {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::SetBodyProfile { dto, .. } => CommandDto::SetBodyProfile {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
                PreparedInput::SetRouteBoundaries { dto, .. } => CommandDto::SetRouteBoundaries {
                    session_id: session_id.clone(),
                    expected_revision: expected_revision.clone(),
                    input: dto,
                },
            };
            let (request_text, response_text, accepted) =
                dispatch(handler, command, &mut next_request_id)?;
            let snapshot = accepted_snapshot(&accepted)?;
            if snapshot.session_id != accepted.session_id
                || snapshot.session_revision != accepted.session_revision
            {
                return Err(FixtureError::InvalidFormat);
            }
            if declares_source {
                let source_id = latest_protocol_source(snapshot)?;
                let parsed = source_id
                    .parse::<SourceId>()
                    .map_err(|_| FixtureError::InvalidFormat)?;
                source_ids.push(parsed);
                source_id_texts.push(source_id);
            }
            session_id = accepted.session_id.clone();
            expected_revision = accepted.session_revision.clone();
            pairs.push((request_text, response_text));
        }
        Ok(pairs)
    }
}

fn prepare_input(
    step: &PlanningStep,
    source_ids: &[SourceId],
    source_id_texts: &[String],
) -> Result<PreparedInput, FixtureError> {
    match step {
        PlanningStep::DeclareSource { name } => Ok(PreparedInput::DeclareSource {
            name: name.clone(),
            dto: DeclareSourceInputDto {
                kind: SourceKindDto::Synthetic,
                name: name.clone(),
            },
        }),
        PlanningStep::DeclareFrame {
            source_index,
            source_sequence,
            timestamp_microseconds,
            width,
            height,
        } => {
            let (source_id, source_id_text) =
                resolve_source(*source_index, source_ids, source_id_texts)?;
            let sequence = parse_canonical_positive_u64(source_sequence)
                .map_err(|()| FixtureError::InvalidDecimal)?;
            let timestamp = parse_canonical_signed_i64(timestamp_microseconds)
                .map_err(|()| FixtureError::InvalidDecimal)?;
            Ok(PreparedInput::DeclareFrame {
                source_id,
                source_sequence: sequence,
                timestamp_microseconds: timestamp,
                width: *width,
                height: *height,
                dto: DeclareFrameInputDto {
                    source_id: source_id_text,
                    source_sequence: source_sequence.clone(),
                    timestamp_microseconds: timestamp_microseconds.clone(),
                    width: *width,
                    height: *height,
                },
            })
        }
        PlanningStep::DeclareObservation {
            source_index,
            source_sequence,
            region,
        } => {
            let (source_id, source_id_text) =
                resolve_source(*source_index, source_ids, source_id_texts)?;
            let sequence = parse_canonical_positive_u64(source_sequence)
                .map_err(|()| FixtureError::InvalidDecimal)?;
            let frame_id = FrameId::new(source_id, sequence)?;
            let native_region = Region::new(region.x, region.y, region.width, region.height)?;
            Ok(PreparedInput::DeclareObservation {
                frame_id,
                region: native_region,
                dto: DeclareObservationInputDto {
                    frame_id: FrameIdDto {
                        source_id: source_id_text,
                        source_sequence: source_sequence.clone(),
                    },
                    region: *region,
                },
            })
        }
        PlanningStep::SetOrientation {
            scene_id,
            revision,
            up,
            forward,
        } => {
            let (scene, scene_dto) = scene_reference(scene_id, revision)?;
            Ok(PreparedInput::SetOrientation {
                value: Orientation::Declared {
                    scene,
                    up: *up,
                    forward: *forward,
                    origin: Origin::UserDeclared,
                },
                dto: OrientationDto::Declared {
                    scene: scene_dto,
                    up: *up,
                    forward: *forward,
                    origin: OriginDto::UserDeclared,
                },
            })
        }
        PlanningStep::SetGravity {
            scene_id,
            revision,
            down,
        } => {
            let (scene, scene_dto) = scene_reference(scene_id, revision)?;
            Ok(PreparedInput::SetGravity {
                value: Gravity::Declared {
                    scene,
                    down: *down,
                    origin: Origin::UserDeclared,
                },
                dto: GravityDto::Declared {
                    scene: scene_dto,
                    down: *down,
                    origin: OriginDto::UserDeclared,
                },
            })
        }
        PlanningStep::SetNominalScale {
            scene_id,
            revision,
            scene_units_per_nominal_unit,
        } => {
            let (scene, scene_dto) = scene_reference(scene_id, revision)?;
            Ok(PreparedInput::SetNominalScale {
                value: NominalScale::Declared {
                    scene,
                    scene_units_per_nominal_unit: *scene_units_per_nominal_unit,
                },
                dto: crate::protocol::NominalScaleDto::Declared {
                    scene: scene_dto,
                    scene_units_per_nominal_unit: *scene_units_per_nominal_unit,
                },
            })
        }
        PlanningStep::SetBodyProfile {
            scene_id,
            revision,
            shoulder_width,
            hip_width,
            torso_length,
            arm_reach,
            leg_reach,
            center_of_mass_above_hip,
        } => {
            let (scene, scene_dto) = scene_reference(scene_id, revision)?;
            Ok(PreparedInput::SetBodyProfile {
                value: BodyProfile::Declared {
                    scene,
                    shoulder_width: *shoulder_width,
                    hip_width: *hip_width,
                    torso_length: *torso_length,
                    arm_reach: *arm_reach,
                    leg_reach: *leg_reach,
                    center_of_mass_above_hip: *center_of_mass_above_hip,
                },
                dto: BodyProfileDto::Declared {
                    scene: scene_dto,
                    shoulder_width: *shoulder_width,
                    hip_width: *hip_width,
                    torso_length: *torso_length,
                    arm_reach: *arm_reach,
                    leg_reach: *leg_reach,
                    center_of_mass_above_hip: *center_of_mass_above_hip,
                },
            })
        }
        PlanningStep::SetRouteBoundaries { route, start, goal } => {
            let (route, route_dto) = match route {
                Some(route) => {
                    let route_id = RouteId::parse(&route.route_id)?;
                    let revision = DeferredRevision::parse(&route.revision)?;
                    (
                        Some(RouteReference::new(route_id, revision)),
                        Some(RouteReferenceDto {
                            binding: BindingDto::Deferred,
                            route_id: route.route_id.clone(),
                            revision: route.revision.clone(),
                        }),
                    )
                }
                None => (None, None),
            };
            let (start, start_dto) = prepare_start(start)?;
            let (goal, goal_dto) = prepare_goal(goal)?;
            Ok(PreparedInput::SetRouteBoundaries {
                value: RouteBoundaries { route, start, goal },
                dto: RouteBoundariesDto {
                    route: route_dto,
                    start: start_dto,
                    goal: goal_dto,
                },
            })
        }
    }
}

fn resolve_source(
    source_index: u32,
    source_ids: &[SourceId],
    source_id_texts: &[String],
) -> Result<(SourceId, String), FixtureError> {
    let index = usize::try_from(source_index).map_err(|_| FixtureError::InvalidField)?;
    let source_id = source_ids
        .get(index)
        .copied()
        .ok_or(FixtureError::InvalidField)?;
    let text = source_id_texts
        .get(index)
        .cloned()
        .ok_or(FixtureError::InvalidField)?;
    Ok((source_id, text))
}

fn scene_reference(
    scene_id: &str,
    revision: &str,
) -> Result<(SceneReference, SceneReferenceDto), FixtureError> {
    Ok((
        SceneReference::new(
            SceneId::parse(scene_id)?,
            DeferredRevision::parse(revision)?,
        ),
        SceneReferenceDto {
            binding: BindingDto::Deferred,
            scene_id: scene_id.to_owned(),
            revision: revision.to_owned(),
        },
    ))
}

fn prepare_start(input: &StartInput) -> Result<(Start, StartDto), FixtureError> {
    match input {
        StartInput::Unresolved => Ok((Start::Unresolved, StartDto::Unresolved)),
        StartInput::Declared { limbs } => {
            let (left_hand, left_hand_dto) = prepare_contacts(&limbs.left_hand)?;
            let (right_hand, right_hand_dto) = prepare_contacts(&limbs.right_hand)?;
            let (left_foot, left_foot_dto) = prepare_contacts(&limbs.left_foot)?;
            let (right_foot, right_foot_dto) = prepare_contacts(&limbs.right_foot)?;
            Ok((
                Start::Declared(StartLimbs {
                    left_hand,
                    right_hand,
                    left_foot,
                    right_foot,
                }),
                StartDto::Declared {
                    limbs: StartLimbsDto {
                        left_hand: left_hand_dto,
                        right_hand: right_hand_dto,
                        left_foot: left_foot_dto,
                        right_foot: right_foot_dto,
                    },
                },
            ))
        }
    }
}

fn prepare_goal(input: &GoalInput) -> Result<(Goal, GoalDto), FixtureError> {
    match input {
        GoalInput::Unresolved => Ok((Goal::Unresolved, GoalDto::Unresolved)),
        GoalInput::TopOut => Ok((Goal::TopOut, GoalDto::TopOut)),
        GoalInput::RequiredSupports { limbs } => {
            let (left_hand, left_hand_dto) = prepare_optional_contacts(limbs.left_hand.as_deref())?;
            let (right_hand, right_hand_dto) =
                prepare_optional_contacts(limbs.right_hand.as_deref())?;
            let (left_foot, left_foot_dto) = prepare_optional_contacts(limbs.left_foot.as_deref())?;
            let (right_foot, right_foot_dto) =
                prepare_optional_contacts(limbs.right_foot.as_deref())?;
            Ok((
                Goal::RequiredSupports(GoalLimbs {
                    left_hand,
                    right_hand,
                    left_foot,
                    right_foot,
                }),
                GoalDto::RequiredSupports {
                    limbs: GoalLimbsDto {
                        left_hand: left_hand_dto,
                        right_hand: right_hand_dto,
                        left_foot: left_foot_dto,
                        right_foot: right_foot_dto,
                    },
                },
            ))
        }
    }
}

type OptionalContacts = (Option<Vec<Contact>>, Option<Vec<ContactDto>>);

fn prepare_optional_contacts(
    inputs: Option<&[ContactInput]>,
) -> Result<OptionalContacts, FixtureError> {
    match inputs {
        Some(inputs) => {
            let (contacts, dtos) = prepare_contacts(inputs)?;
            Ok((Some(contacts), Some(dtos)))
        }
        None => Ok((None, None)),
    }
}

fn prepare_contacts(
    inputs: &[ContactInput],
) -> Result<(Vec<Contact>, Vec<ContactDto>), FixtureError> {
    let mut contacts = Vec::with_capacity(inputs.len());
    let mut dtos = Vec::with_capacity(inputs.len());
    for input in inputs {
        match input {
            ContactInput::OffWall => {
                contacts.push(Contact::OffWall);
                dtos.push(ContactDto::OffWall);
            }
            ContactInput::Hold { hold_id } => {
                contacts.push(Contact::Hold(HoldId::parse(hold_id)?));
                dtos.push(ContactDto::Hold {
                    hold_id: hold_id.clone(),
                });
            }
        }
    }
    Ok((contacts, dtos))
}

fn latest_native_source(snapshot: &Snapshot) -> Result<SourceId, FixtureError> {
    match snapshot.output(DeclarationKind::Evidence).declaration() {
        Declaration::Evidence(evidence) => evidence
            .sources()
            .iter()
            .map(|source| source.source_id())
            .max()
            .ok_or(FixtureError::Domain(DomainError::InvalidValue)),
        _ => Err(FixtureError::Domain(DomainError::InvalidValue)),
    }
}

fn latest_protocol_source(snapshot: &crate::protocol::SnapshotDto) -> Result<String, FixtureError> {
    for output in &snapshot.outputs {
        if let DeclarationDto::Evidence { sources, .. } = &output.declaration {
            let mut latest: Option<(u64, String)> = None;
            for source in sources {
                let number = parse_canonical_positive_u64(&source.source_id)
                    .map_err(|()| FixtureError::InvalidFormat)?;
                if latest.as_ref().is_none_or(|(current, _)| number > *current) {
                    latest = Some((number, source.source_id.clone()));
                }
            }
            return latest
                .map(|(_, source_id)| source_id)
                .ok_or(FixtureError::InvalidFormat);
        }
    }
    Err(FixtureError::InvalidFormat)
}

fn accepted_snapshot(
    accepted: &AcceptedResponse,
) -> Result<&crate::protocol::SnapshotDto, FixtureError> {
    match &accepted.result {
        ResultDto::Snapshot { snapshot }
        | ResultDto::Replaced { snapshot, .. }
        | ResultDto::Changed { snapshot, .. }
        | ResultDto::Output { snapshot, .. } => Ok(snapshot),
        ResultDto::Disposed { .. } => Err(FixtureError::InvalidFormat),
    }
}

fn dispatch(
    handler: &mut ProtocolHandler,
    command: CommandDto,
    next_request_id: &mut u64,
) -> Result<(String, String, AcceptedResponse), FixtureError> {
    let request_id = RequestId::new(*next_request_id).map_err(|_| FixtureError::InvalidField)?;
    *next_request_id = next_request_id
        .checked_add(1)
        .ok_or(FixtureError::InvalidField)?;
    let request_text = serde_json::to_string(&OperationRequest::new(request_id, command))
        .map_err(|_| FixtureError::InvalidFormat)?;
    let response_text = handler
        .handle(&request_text)
        .map_err(|_| FixtureError::InvalidFormat)?;
    let value: Value =
        serde_json::from_str(&response_text).map_err(|_| FixtureError::InvalidFormat)?;
    match value.get("type").and_then(Value::as_str) {
        Some("rejected") => {
            let rejected: RejectedResponse =
                serde_json::from_value(value).map_err(|_| FixtureError::InvalidFormat)?;
            Err(FixtureError::Rejected(rejected.code))
        }
        Some("accepted") => {
            let accepted: AcceptedResponse =
                serde_json::from_value(value).map_err(|_| FixtureError::InvalidFormat)?;
            Ok((request_text, response_text, accepted))
        }
        _ => Err(FixtureError::InvalidFormat),
    }
}

/// Returns the SHA-256 digest of `bytes` as 64 lowercase hexadecimal characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.finish_hex()
}

struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            block: [0; 64],
            block_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut bytes: &[u8]) {
        self.total_len = self.total_len.wrapping_add(bytes.len() as u64);
        if self.block_len > 0 {
            let needed = 64 - self.block_len;
            let taken = needed.min(bytes.len());
            self.block[self.block_len..self.block_len + taken].copy_from_slice(&bytes[..taken]);
            self.block_len += taken;
            bytes = &bytes[taken..];
            if self.block_len == 64 {
                let block = self.block;
                self.compress(&block);
                self.block_len = 0;
            }
        }
        while bytes.len() >= 64 {
            let mut block = [0_u8; 64];
            block.copy_from_slice(&bytes[..64]);
            self.compress(&block);
            bytes = &bytes[64..];
        }
        if !bytes.is_empty() {
            self.block[..bytes.len()].copy_from_slice(bytes);
            self.block_len = bytes.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.block_len != 56 {
            self.update(&[0]);
        }
        self.block[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.block;
        self.compress(&block);
        let mut output = String::with_capacity(64);
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for word in self.state {
            for byte in word.to_be_bytes() {
                output.push(HEX[usize::from(byte >> 4)] as char);
                output.push(HEX[usize::from(byte & 0x0f)] as char);
            }
        }
        output
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut schedule = [0_u32; 64];
        for (index, word) in schedule.iter_mut().take(16).enumerate() {
            let offset = index * 4;
            *word = u32::from_be_bytes([
                block[offset],
                block[offset + 1],
                block[offset + 2],
                block[offset + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = schedule[index - 15].rotate_right(7)
                ^ schedule[index - 15].rotate_right(18)
                ^ (schedule[index - 15] >> 3);
            let s1 = schedule[index - 2].rotate_right(17)
                ^ schedule[index - 2].rotate_right(19)
                ^ (schedule[index - 2] >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[index])
                .wrapping_add(schedule[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (state, value) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *state = state.wrapping_add(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_known_answers() {
        let cases: &[(&[u8], &str)] = &[
            (
                b"",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                b"abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                &[b'a'; 55],
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                &[b'a'; 56],
                "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
            ),
            (
                &[b'a'; 63],
                "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34",
            ),
            (
                &[b'a'; 64],
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(sha256_hex(input), *expected);
        }
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
}

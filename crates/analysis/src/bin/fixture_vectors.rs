//! Builds deterministic synthetic fixtures from Chromium encoded chunks.
//! Accepts at most 16 MiB of JSON on stdin and writes only below `build/fixtures`.
//! Verifies generated content before writing, writes `manifest.json` last, and
//! reloads the completed set. This native binary is not linked into WASM.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use analysis::fixture::{
    ContactInput, FIXTURE_FORMAT, FixtureManifest, FixtureSet, GoalInput, MAX_FIXTURE_DIMENSION,
    PanelExpectation, PlanningFixture, PlanningStep, RgbaFixture, RgbaTolerance, RouteInput,
    SampleType, StartInput, StartLimbsInput, VideoFixture, VideoFrameExpectation, load_rgba_bytes,
    sha256_hex, verify_video_bytes,
};
use analysis::protocol::{DeclarationKindDto, ProtocolHandler, RegionDto, RevisionIdDto};
use analysis::trace::{MAX_TRACE_BYTES, TraceCounters, TraceEvent, TraceEventKind, TraceLog};
use analysis::{Declaration, DeclarationKind, SessionOwner};
use serde::Deserialize;
use serde_json::{Value, json};

const INPUT_CAP: usize = 16 * 1024 * 1024;
const TIMESCALE: u32 = 1_000_000;
const CODED_WIDTH: u32 = 64;
const CODED_HEIGHT: u32 = 48;
const IDENTITY_MATRIX: [i32; 9] = [65536, 0, 0, 0, 65536, 0, 0, 0, 1_073_741_824];
const ROTATION_90_MATRIX: [i32; 9] = [0, 65536, 0, -65536, 0, 0, 0, 0, 1_073_741_824];
const ROTATION_270_MATRIX: [i32; 9] = [0, -65536, 0, 65536, 0, 0, 0, 0, 1_073_741_824];
const PALETTE: [[u8; 4]; 4] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [255, 255, 0, 255],
];
const PANEL_CENTERS: [(u32, u32); 4] = [(14, 12), (50, 12), (14, 36), (50, 36)];
static TEMP_NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EncodePayload {
    timescale: u32,
    #[serde(rename = "codedWidth")]
    coded_width: u32,
    #[serde(rename = "codedHeight")]
    coded_height: u32,
    #[serde(rename = "videoCodec")]
    video_codec: String,
    #[serde(rename = "avcC")]
    avcc_hex: String,
    chunks: Vec<EncodedChunk>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EncodedChunk {
    #[serde(rename = "type")]
    sample_type: SampleType,
    timestamp: u64,
    duration: u64,
    #[serde(rename = "data")]
    data_hex: String,
}

#[derive(Debug)]
struct VerifiedPayload {
    timescale: u32,
    coded_width: u32,
    coded_height: u32,
    video_codec: String,
    avcc: Vec<u8>,
    chunks: Vec<VerifiedChunk>,
    total_duration: u32,
}

#[derive(Debug)]
struct VerifiedChunk {
    sample_type: SampleType,
    timestamp: u64,
    duration: u32,
    data: Vec<u8>,
}

fn verify_payload(payload: EncodePayload) -> Result<VerifiedPayload, String> {
    if payload.timescale != TIMESCALE {
        return Err("fixture timescale must be 1000000".to_owned());
    }
    validate_dimension(payload.coded_width)?;
    validate_dimension(payload.coded_height)?;
    if payload.video_codec != "avc1.42001f" {
        return Err("unsupported fixture video codec".to_owned());
    }
    if payload.chunks.is_empty() || payload.chunks.len() > 64 {
        return Err("fixture chunk count must be in 1..=64".to_owned());
    }
    let avcc = decode_hex(&payload.avcc_hex)?;
    if avcc.is_empty() {
        return Err("avcC description is empty".to_owned());
    }
    let mut chunks = Vec::with_capacity(payload.chunks.len());
    let mut cumulative = 0_u64;
    for (index, chunk) in payload.chunks.into_iter().enumerate() {
        if chunk.timestamp != cumulative {
            return Err(format!(
                "chunk {index} timestamp does not equal prior durations"
            ));
        }
        if index > 0
            && chunk.timestamp
                <= chunks
                    .last()
                    .map(|chunk: &VerifiedChunk| chunk.timestamp)
                    .unwrap_or(0)
        {
            return Err(format!("chunk {index} timestamp is not increasing"));
        }
        if chunk.duration == 0 || chunk.duration > u64::from(u32::MAX) {
            return Err(format!(
                "chunk {index} duration is outside the MP4 v0 range"
            ));
        }
        let data = decode_hex(&chunk.data_hex)?;
        if data.is_empty() {
            return Err(format!("chunk {index} data is empty"));
        }
        cumulative = cumulative
            .checked_add(chunk.duration)
            .ok_or_else(|| "fixture duration overflow".to_owned())?;
        if cumulative > u64::from(u32::MAX) {
            return Err("fixture duration exceeds the MP4 v0 range".to_owned());
        }
        chunks.push(VerifiedChunk {
            sample_type: chunk.sample_type,
            timestamp: chunk.timestamp,
            duration: chunk.duration as u32,
            data,
        });
    }
    if !chunks
        .iter()
        .any(|chunk| chunk.sample_type == SampleType::Key)
    {
        return Err("fixture needs at least one key chunk".to_owned());
    }
    Ok(VerifiedPayload {
        timescale: payload.timescale,
        coded_width: payload.coded_width,
        coded_height: payload.coded_height,
        video_codec: payload.video_codec,
        avcc,
        chunks,
        total_duration: cumulative as u32,
    })
}

fn validate_dimension(value: u32) -> Result<(), String> {
    if value == 0 || value > MAX_FIXTURE_DIMENSION {
        return Err(format!("invalid coded dimension {value}"));
    }
    Ok(())
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("hex input has odd length".to_owned());
    }
    let mut bytes = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let high = hex_digit(pair[0])?;
        let low = hex_digit(pair[1])?;
        bytes.push((high << 4) | low);
    }
    Ok(bytes)
}

fn hex_digit(byte: u8) -> Result<u8, String> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err("hex input contains a non-lowercase-hex byte".to_owned()),
    }
}

fn make_box(kind: &[u8; 4], payload: Vec<u8>) -> Result<Vec<u8>, String> {
    let size = payload
        .len()
        .checked_add(8)
        .ok_or_else(|| "MP4 box size overflow".to_owned())?;
    let size = u32::try_from(size).map_err(|_| "MP4 box exceeds u32 size".to_owned())?;
    let mut bytes = Vec::with_capacity(payload.len() + 8);
    bytes.extend_from_slice(&size.to_be_bytes());
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

fn full_payload(version: u8, flags: u32, body: Vec<u8>) -> Vec<u8> {
    let mut payload = Vec::with_capacity(body.len() + 4);
    payload.push(version);
    payload.extend_from_slice(&flags.to_be_bytes()[1..]);
    payload.extend_from_slice(&body);
    payload
}

fn container(kind: &[u8; 4], children: Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
    let payload = children.concat();
    make_box(kind, payload)
}

fn push_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push_i32(bytes: &mut Vec<u8>, value: i32) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push_matrix(bytes: &mut Vec<u8>, matrix: &[i32; 9]) {
    for value in matrix {
        push_i32(bytes, *value);
    }
}

fn rotation_matrix(rotation: u32) -> Result<[i32; 9], String> {
    match rotation {
        0 => Ok(IDENTITY_MATRIX),
        90 => Ok(ROTATION_90_MATRIX),
        270 => Ok(ROTATION_270_MATRIX),
        _ => Err(format!("unsupported fixture rotation {rotation}")),
    }
}

fn mux_mp4(payload: &VerifiedPayload, rotation: u32) -> Result<Vec<u8>, String> {
    let matrix = rotation_matrix(rotation)?;
    let ftyp = make_box(
        b"ftyp",
        [
            b"isom".as_slice(),
            &0_u32.to_be_bytes(),
            b"isom",
            b"iso2",
            b"avc1",
        ]
        .concat(),
    )?;
    if ftyp.len() != 28 {
        return Err("unexpected ftyp size".to_owned());
    }
    let chunk_offset =
        u32::try_from(ftyp.len() + 8).map_err(|_| "chunk offset overflow".to_owned())?;
    let mdat = make_box(
        b"mdat",
        payload
            .chunks
            .iter()
            .flat_map(|chunk| chunk.data.iter().copied())
            .collect(),
    )?;

    let mut mvhd_body = Vec::new();
    push_u32(&mut mvhd_body, 0);
    push_u32(&mut mvhd_body, 0);
    push_u32(&mut mvhd_body, payload.timescale);
    push_u32(&mut mvhd_body, payload.total_duration);
    push_u32(&mut mvhd_body, 0x0001_0000);
    push_u16(&mut mvhd_body, 0x0100);
    push_u16(&mut mvhd_body, 0);
    push_u32(&mut mvhd_body, 0);
    push_u32(&mut mvhd_body, 0);
    push_matrix(&mut mvhd_body, &IDENTITY_MATRIX);
    for _ in 0..6 {
        push_u32(&mut mvhd_body, 0);
    }
    push_u32(&mut mvhd_body, 2);
    let mvhd = make_box(b"mvhd", full_payload(0, 0, mvhd_body))?;

    let mut tkhd_body = Vec::new();
    push_u32(&mut tkhd_body, 0);
    push_u32(&mut tkhd_body, 0);
    push_u32(&mut tkhd_body, 1);
    push_u32(&mut tkhd_body, 0);
    push_u32(&mut tkhd_body, payload.total_duration);
    push_u32(&mut tkhd_body, 0);
    push_u32(&mut tkhd_body, 0);
    push_u16(&mut tkhd_body, 0);
    push_u16(&mut tkhd_body, 0);
    push_u16(&mut tkhd_body, 0);
    push_u16(&mut tkhd_body, 0);
    push_matrix(&mut tkhd_body, &matrix);
    push_u32(
        &mut tkhd_body,
        payload
            .coded_width
            .checked_mul(65536)
            .ok_or_else(|| "tkhd width overflow".to_owned())?,
    );
    push_u32(
        &mut tkhd_body,
        payload
            .coded_height
            .checked_mul(65536)
            .ok_or_else(|| "tkhd height overflow".to_owned())?,
    );
    let tkhd = make_box(b"tkhd", full_payload(0, 3, tkhd_body))?;

    let mut mdhd_body = Vec::new();
    push_u32(&mut mdhd_body, 0);
    push_u32(&mut mdhd_body, 0);
    push_u32(&mut mdhd_body, payload.timescale);
    push_u32(&mut mdhd_body, payload.total_duration);
    push_u16(&mut mdhd_body, 0x55c4);
    push_u16(&mut mdhd_body, 0);
    let mdhd = make_box(b"mdhd", full_payload(0, 0, mdhd_body))?;

    let mut hdlr_body = Vec::new();
    push_u32(&mut hdlr_body, 0);
    hdlr_body.extend_from_slice(b"vide");
    for _ in 0..3 {
        push_u32(&mut hdlr_body, 0);
    }
    hdlr_body.extend_from_slice(b"VideoHandler\0");
    let hdlr = make_box(b"hdlr", full_payload(0, 0, hdlr_body))?;

    let mut vmhd_body = Vec::new();
    for _ in 0..4 {
        push_u16(&mut vmhd_body, 0);
    }
    let vmhd = make_box(b"vmhd", full_payload(0, 1, vmhd_body))?;
    let url = make_box(b"url ", full_payload(0, 1, Vec::new()))?;
    let mut dref_body = Vec::new();
    push_u32(&mut dref_body, 1);
    dref_body.extend_from_slice(&url);
    let dref = make_box(b"dref", full_payload(0, 0, dref_body))?;
    let dinf = container(b"dinf", vec![dref])?;

    let avcc_box = make_box(b"avcC", payload.avcc.clone())?;
    let mut avc1_payload = Vec::new();
    avc1_payload.extend_from_slice(&[0; 6]);
    push_u16(&mut avc1_payload, 1);
    push_u16(&mut avc1_payload, 0);
    push_u16(&mut avc1_payload, 0);
    for _ in 0..3 {
        push_u32(&mut avc1_payload, 0);
    }
    push_u16(
        &mut avc1_payload,
        u16::try_from(payload.coded_width).map_err(|_| "avc1 width exceeds u16".to_owned())?,
    );
    push_u16(
        &mut avc1_payload,
        u16::try_from(payload.coded_height).map_err(|_| "avc1 height exceeds u16".to_owned())?,
    );
    push_u32(&mut avc1_payload, 0x0048_0000);
    push_u32(&mut avc1_payload, 0x0048_0000);
    push_u32(&mut avc1_payload, 0);
    push_u16(&mut avc1_payload, 1);
    avc1_payload.extend_from_slice(&[0; 32]);
    push_u16(&mut avc1_payload, 0x0018);
    push_u16(&mut avc1_payload, 0xffff);
    avc1_payload.extend_from_slice(&avcc_box);
    let avc1 = make_box(b"avc1", avc1_payload)?;
    let mut stsd_body = Vec::new();
    push_u32(&mut stsd_body, 1);
    stsd_body.extend_from_slice(&avc1);
    let stsd = make_box(b"stsd", full_payload(0, 0, stsd_body))?;

    let durations: Vec<u32> = payload.chunks.iter().map(|chunk| chunk.duration).collect();
    let stts_entries = run_length_deltas(&durations);
    let mut stts_body = Vec::new();
    push_u32(
        &mut stts_body,
        u32::try_from(stts_entries.len()).map_err(|_| "stts entry count overflow".to_owned())?,
    );
    for (count, delta) in stts_entries {
        push_u32(&mut stts_body, count);
        push_u32(&mut stts_body, delta);
    }
    let stts = make_box(b"stts", full_payload(0, 0, stts_body))?;

    let key_samples: Vec<u32> = payload
        .chunks
        .iter()
        .enumerate()
        .filter(|(_, chunk)| chunk.sample_type == SampleType::Key)
        .map(|(index, _)| index as u32 + 1)
        .collect();
    let mut stss_body = Vec::new();
    push_u32(
        &mut stss_body,
        u32::try_from(key_samples.len()).map_err(|_| "stss entry count overflow".to_owned())?,
    );
    for sample in key_samples {
        push_u32(&mut stss_body, sample);
    }
    let stss = make_box(b"stss", full_payload(0, 0, stss_body))?;

    let mut stsc_body = Vec::new();
    push_u32(&mut stsc_body, 1);
    push_u32(&mut stsc_body, 1);
    push_u32(
        &mut stsc_body,
        u32::try_from(payload.chunks.len()).map_err(|_| "stsc sample count overflow".to_owned())?,
    );
    push_u32(&mut stsc_body, 1);
    let stsc = make_box(b"stsc", full_payload(0, 0, stsc_body))?;

    let mut stsz_body = Vec::new();
    push_u32(&mut stsz_body, 0);
    push_u32(
        &mut stsz_body,
        u32::try_from(payload.chunks.len()).map_err(|_| "stsz sample count overflow".to_owned())?,
    );
    for chunk in &payload.chunks {
        push_u32(
            &mut stsz_body,
            u32::try_from(chunk.data.len()).map_err(|_| "sample size exceeds u32".to_owned())?,
        );
    }
    let stsz = make_box(b"stsz", full_payload(0, 0, stsz_body))?;

    let mut stco_body = Vec::new();
    push_u32(&mut stco_body, 1);
    push_u32(&mut stco_body, chunk_offset);
    let stco = make_box(b"stco", full_payload(0, 0, stco_body))?;

    let stbl = container(b"stbl", vec![stsd, stts, stss, stsc, stsz, stco])?;
    let minf = container(b"minf", vec![vmhd, dinf, stbl])?;
    let mdia = container(b"mdia", vec![mdhd, hdlr, minf])?;
    let trak = container(b"trak", vec![tkhd, mdia])?;
    let moov = container(b"moov", vec![mvhd, trak])?;
    Ok([ftyp, mdat, moov].concat())
}

fn run_length_deltas(durations: &[u32]) -> Vec<(u32, u32)> {
    let mut entries: Vec<(u32, u32)> = Vec::new();
    for duration in durations {
        if let Some((count, delta)) = entries.last_mut()
            && *delta == *duration
        {
            *count += 1;
        } else {
            entries.push((1, *duration));
        }
    }
    entries
}

fn display_panel(
    coded: (u32, u32),
    rotation: u32,
    width: u32,
    height: u32,
) -> Result<(u32, u32), String> {
    let (x, y) = coded;
    match rotation {
        0 => Ok((x, y)),
        90 => Ok((
            height
                .checked_sub(1 + y)
                .ok_or_else(|| "panel y is outside the coded image".to_owned())?,
            x,
        )),
        270 => Ok((
            y,
            width
                .checked_sub(1 + x)
                .ok_or_else(|| "panel x is outside the coded image".to_owned())?,
        )),
        _ => Err(format!("unsupported fixture rotation {rotation}")),
    }
}

fn video_fixture(
    payload: &VerifiedPayload,
    rotation: u32,
    file: &'static str,
    bytes: &[u8],
) -> Result<VideoFixture, String> {
    let (display_width, display_height) = match rotation {
        0 => (payload.coded_width, payload.coded_height),
        90 | 270 => (payload.coded_height, payload.coded_width),
        _ => return Err(format!("unsupported fixture rotation {rotation}")),
    };
    let mut frames = Vec::with_capacity(payload.chunks.len());
    for (index, chunk) in payload.chunks.iter().enumerate() {
        let mut expected_panels = Vec::with_capacity(4);
        for (panel_index, center) in PANEL_CENTERS.into_iter().enumerate() {
            let (x, y) =
                display_panel(center, rotation, payload.coded_width, payload.coded_height)?;
            if x >= display_width || y >= display_height {
                return Err("panel sample lies outside display dimensions".to_owned());
            }
            expected_panels.push(PanelExpectation {
                sample_region: RegionDto {
                    x,
                    y,
                    width: 1,
                    height: 1,
                },
                rgba: PALETTE[(panel_index + index) % 4],
                rgba_tolerance: RgbaTolerance {
                    r: 8,
                    g: 8,
                    b: 8,
                    a: 0,
                },
            });
        }
        frames.push(VideoFrameExpectation {
            index: u32::try_from(index).map_err(|_| "frame index overflow".to_owned())?,
            timestamp_microseconds: chunk.timestamp.to_string(),
            duration_microseconds: chunk.duration.to_string(),
            sample_type: chunk.sample_type,
            expected_panels,
        });
    }
    Ok(VideoFixture {
        file: file.to_owned(),
        container_format: "mp4".to_owned(),
        video_codec: payload.video_codec.clone(),
        rotation_degrees: rotation,
        width: payload.coded_width,
        height: payload.coded_height,
        display_width,
        display_height,
        tkhd_matrix: rotation_matrix(rotation)?,
        byte_size: bytes.len().to_string(),
        sha256: sha256_hex(bytes),
        timescale: payload.timescale,
        frames,
    })
}

fn literal_rgba(width: u32, height: u32, variant: u32) -> Vec<u8> {
    let mut bytes = vec![0_u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) * 4) as usize;
            bytes[offset] = ((x * 37 + y * 11 + 13 + variant * 17) % 256) as u8;
            bytes[offset + 1] = ((x * 19 + y * 53 + 7 + variant * 29) % 256) as u8;
            bytes[offset + 2] = ((x * 97 + y * 23 + 41 + variant * 31) % 256) as u8;
            bytes[offset + 3] = ((x * 7 + y * 29 + variant * 61) % 256) as u8;
        }
    }
    bytes
}

fn rgba_fixture(
    file: &'static str,
    width: u32,
    height: u32,
    timestamp: &str,
    source_sequence: &str,
    bytes: &[u8],
) -> RgbaFixture {
    RgbaFixture {
        file: file.to_owned(),
        width,
        height,
        byte_stride: width * 4,
        pixel_format: "rgba8".to_owned(),
        row_order: "top-to-bottom".to_owned(),
        alpha_semantics: "source-alpha-exact".to_owned(),
        timestamp_microseconds: timestamp.to_owned(),
        source_sequence: source_sequence.to_owned(),
        byte_size: bytes.len().to_string(),
        sha256: sha256_hex(bytes),
    }
}

fn planning_fixtures() -> Vec<PlanningFixture> {
    let scene_id = "scene-synthetic-1".to_owned();
    let scene_revision = "rev-scene-1".to_owned();
    vec![
        PlanningFixture {
            name: "synthetic-wall-plan".to_owned(),
            operations: vec![
                PlanningStep::DeclareSource {
                    name: "synthetic-source-a".to_owned(),
                },
                PlanningStep::DeclareSource {
                    name: "synthetic-source-b".to_owned(),
                },
                PlanningStep::DeclareFrame {
                    source_index: 0,
                    source_sequence: "1".to_owned(),
                    timestamp_microseconds: "0".to_owned(),
                    width: 64,
                    height: 48,
                },
                PlanningStep::DeclareFrame {
                    source_index: 0,
                    source_sequence: "3".to_owned(),
                    timestamp_microseconds: "40000".to_owned(),
                    width: 64,
                    height: 48,
                },
                PlanningStep::DeclareFrame {
                    source_index: 1,
                    source_sequence: "1".to_owned(),
                    timestamp_microseconds: "123456".to_owned(),
                    width: 64,
                    height: 48,
                },
                PlanningStep::DeclareObservation {
                    source_index: 0,
                    source_sequence: "1".to_owned(),
                    region: RegionDto {
                        x: 2,
                        y: 4,
                        width: 12,
                        height: 10,
                    },
                },
                PlanningStep::DeclareObservation {
                    source_index: 0,
                    source_sequence: "3".to_owned(),
                    region: RegionDto {
                        x: 20,
                        y: 10,
                        width: 8,
                        height: 8,
                    },
                },
                PlanningStep::SetOrientation {
                    scene_id: scene_id.clone(),
                    revision: scene_revision.clone(),
                    up: [0.0, 1.0, 0.0],
                    forward: [0.0, 0.0, 1.0],
                },
                PlanningStep::SetGravity {
                    scene_id: scene_id.clone(),
                    revision: scene_revision.clone(),
                    down: [0.0, -1.0, 0.0],
                },
                PlanningStep::SetNominalScale {
                    scene_id: scene_id.clone(),
                    revision: scene_revision.clone(),
                    scene_units_per_nominal_unit: 0.25,
                },
                PlanningStep::SetBodyProfile {
                    scene_id: scene_id.clone(),
                    revision: scene_revision.clone(),
                    shoulder_width: 0.4,
                    hip_width: 0.3,
                    torso_length: 0.55,
                    arm_reach: 0.7,
                    leg_reach: 0.9,
                    center_of_mass_above_hip: 0.12,
                },
                PlanningStep::SetRouteBoundaries {
                    route: Some(RouteInput {
                        route_id: "route-synthetic-1".to_owned(),
                        revision: "rev-route-1".to_owned(),
                    }),
                    start: StartInput::Declared {
                        limbs: StartLimbsInput {
                            left_hand: vec![ContactInput::Hold {
                                hold_id: "hold-s1".to_owned(),
                            }],
                            right_hand: vec![ContactInput::OffWall],
                            left_foot: vec![ContactInput::Hold {
                                hold_id: "hold-s2".to_owned(),
                            }],
                            right_foot: vec![ContactInput::Hold {
                                hold_id: "hold-s3".to_owned(),
                            }],
                        },
                    },
                    goal: GoalInput::TopOut,
                },
            ],
        },
        PlanningFixture {
            name: "minimal-synthetic-plan".to_owned(),
            operations: vec![
                PlanningStep::DeclareSource {
                    name: "synthetic-minimal".to_owned(),
                },
                PlanningStep::DeclareFrame {
                    source_index: 0,
                    source_sequence: "5".to_owned(),
                    timestamp_microseconds: "1000".to_owned(),
                    width: 8,
                    height: 6,
                },
                PlanningStep::SetRouteBoundaries {
                    route: None,
                    start: StartInput::Unresolved,
                    goal: GoalInput::Unresolved,
                },
            ],
        },
    ]
}

fn verify_plan(plan: &PlanningFixture) -> Result<Vec<(String, String)>, String> {
    let mut owner = SessionOwner::new();
    let outcome = plan
        .apply_to_session(&mut owner)
        .map_err(|error| format!("native plan {} failed: {error}", plan.name))?;
    if outcome.snapshots().len() != plan.operations.len() + 1 {
        return Err(format!(
            "native plan {} returned wrong snapshot count",
            plan.name
        ));
    }
    let mut handler = ProtocolHandler::new();
    let pairs = plan
        .apply_to_protocol(&mut handler)
        .map_err(|error| format!("protocol plan {} failed: {error}", plan.name))?;
    if pairs.len() != outcome.snapshots().len() {
        return Err(format!(
            "protocol plan {} returned wrong pair count",
            plan.name
        ));
    }
    for (index, (_, response_text)) in pairs.iter().enumerate() {
        let response: Value = serde_json::from_str(response_text)
            .map_err(|error| format!("plan response is not JSON: {error}"))?;
        let snapshot = &response["result"]["snapshot"];
        let native = &outcome.snapshots()[index];
        if snapshot["sessionId"].as_str() != Some(native.session_id().to_string().as_str())
            || snapshot["sessionRevision"].as_str()
                != Some(native.session_revision().to_string().as_str())
        {
            return Err(format!(
                "plan {} snapshot identity differs at {index}",
                plan.name
            ));
        }
        let Declaration::Evidence(evidence) =
            native.output(DeclarationKind::Evidence).declaration()
        else {
            return Err("native evidence output has the wrong kind".to_owned());
        };
        let outputs = snapshot["outputs"]
            .as_array()
            .ok_or_else(|| "protocol snapshot outputs are not an array".to_owned())?;
        let wire_evidence = outputs
            .iter()
            .find(|output| output["declaration"]["kind"].as_str() == Some("evidence"))
            .ok_or_else(|| "protocol snapshot has no evidence output".to_owned())?;
        for (key, expected) in [
            ("sources", evidence.sources().len()),
            ("frames", evidence.frames().len()),
            ("observations", evidence.observations().len()),
        ] {
            let actual = wire_evidence["declaration"][key]
                .as_array()
                .ok_or_else(|| format!("protocol evidence {key} is not an array"))?
                .len();
            if actual != expected {
                return Err(format!(
                    "plan {} evidence {key} differs at snapshot {index}",
                    plan.name
                ));
            }
        }
    }
    Ok(pairs)
}

fn planning_golden(plans: &[PlanningFixture]) -> Result<Value, String> {
    let mut golden_plans = Vec::with_capacity(plans.len());
    for plan in plans {
        let pairs = verify_plan(plan)?;
        let steps: Vec<Value> = pairs
            .into_iter()
            .map(|(request_text, response_text)| {
                json!({"requestText": request_text, "responseText": response_text})
            })
            .collect();
        golden_plans.push(json!({"name": plan.name, "steps": steps}));
    }
    Ok(json!({"format": FIXTURE_FORMAT, "plans": golden_plans}))
}

fn trace_event(kind: TraceEventKind, timestamp: &str) -> TraceEvent {
    TraceEvent {
        kind,
        timestamp_microseconds: timestamp.to_owned(),
        session_revision: None,
        revision: None,
        source_sequence: None,
        counters: None,
    }
}

fn revision(kind: DeclarationKindDto, number: &str) -> RevisionIdDto {
    RevisionIdDto {
        session_id: "1".to_owned(),
        kind,
        number: number.to_owned(),
    }
}

fn measurement_trace() -> Result<TraceLog, String> {
    let mut log = TraceLog::new(1).map_err(|error| error.to_string())?;
    let kinds = [
        TraceEventKind::SourceDeclared,
        TraceEventKind::FrameDeclared,
        TraceEventKind::FrameDeclared,
        TraceEventKind::ObservationDeclared,
        TraceEventKind::ObservationDeclared,
        TraceEventKind::DeclarationChanged,
        TraceEventKind::DeclarationChanged,
        TraceEventKind::FrameRemoved,
    ];
    let timestamps = [
        "0", "0", "40000", "40000", "90000", "90000", "123456", "163456",
    ];
    for (index, (kind, timestamp)) in kinds.into_iter().zip(timestamps).enumerate() {
        let mut event = trace_event(kind, timestamp);
        match index {
            0 => {
                event.session_revision = Some("2".to_owned());
                event.revision = Some(revision(DeclarationKindDto::Evidence, "2"));
                event.source_sequence = Some("1".to_owned());
                event.counters = Some(TraceCounters {
                    admitted_frames: Some("4".to_owned()),
                    dropped_frames: Some("1".to_owned()),
                    queued_frames: Some("0".to_owned()),
                    superseded_outputs: Some("0".to_owned()),
                });
            }
            1 => {
                event.session_revision = Some("3".to_owned());
                event.source_sequence = Some("3".to_owned());
            }
            2 => event.revision = Some(revision(DeclarationKindDto::Orientation, "2")),
            3 => {
                event.source_sequence = Some("5".to_owned());
                event.counters = Some(TraceCounters {
                    admitted_frames: None,
                    dropped_frames: Some("0".to_owned()),
                    queued_frames: None,
                    superseded_outputs: None,
                });
            }
            4 => {
                event.session_revision = Some("4".to_owned());
                event.revision = Some(revision(DeclarationKindDto::Gravity, "2"));
            }
            5 => {
                event.revision = Some(revision(DeclarationKindDto::RouteBoundaries, "3"));
                event.counters = Some(TraceCounters {
                    admitted_frames: None,
                    dropped_frames: None,
                    queued_frames: None,
                    superseded_outputs: Some("2".to_owned()),
                });
            }
            6 => event.session_revision = Some("5".to_owned()),
            7 => {
                event.counters = Some(TraceCounters {
                    admitted_frames: Some("5".to_owned()),
                    dropped_frames: None,
                    queued_frames: Some("1".to_owned()),
                    superseded_outputs: None,
                });
            }
            _ => return Err("unexpected measurement event index".to_owned()),
        }
        log.push_event(event).map_err(|error| error.to_string())?;
    }
    Ok(log)
}

fn positive_traces() -> Result<Vec<(&'static str, String)>, String> {
    let empty = TraceLog::new(7).map_err(|error| error.to_string())?;
    let measurement = measurement_trace()?;
    let mut maximum = TraceLog::new(1).map_err(|error| error.to_string())?;
    let mut event = trace_event(TraceEventKind::DeclarationChanged, "9223372036854775807");
    event.session_revision = Some("18446744073709551615".to_owned());
    event.source_sequence = Some("18446744073709551615".to_owned());
    event.counters = Some(TraceCounters {
        admitted_frames: Some("18446744073709551615".to_owned()),
        dropped_frames: Some("18446744073709551615".to_owned()),
        queued_frames: Some("18446744073709551615".to_owned()),
        superseded_outputs: Some("18446744073709551615".to_owned()),
    });
    maximum
        .push_event(event)
        .map_err(|error| error.to_string())?;
    let mut positives = Vec::new();
    for (name, log) in [
        ("empty-trace-session-7", empty),
        ("measurement-events-session-1", measurement),
        ("max-decimal-bounds", maximum),
    ] {
        let text = log.to_json().map_err(|error| error.to_string())?;
        let round_trip = TraceLog::from_json(&text).map_err(|error| error.to_string())?;
        if round_trip.to_json().map_err(|error| error.to_string())? != text {
            return Err(format!("positive trace {name} does not round-trip"));
        }
        positives.push((name, text));
    }
    Ok(positives)
}

fn add_negative(negatives: &mut Vec<Value>, name: &str, input: String) -> Result<(), String> {
    let error = match TraceLog::from_json(&input) {
        Ok(_) => return Err(format!("negative trace vector {name} was accepted")),
        Err(error) => error,
    };
    negatives.push(json!({
        "name": name,
        "input": input,
        "expectedCode": error.code(),
    }));
    Ok(())
}

fn negative_traces(base: &Value) -> Result<Vec<Value>, String> {
    let mut negatives = Vec::new();
    add_negative(&mut negatives, "invalid-json", "{".to_owned())?;
    add_negative(&mut negatives, "invalid-format", "[]".to_owned())?;

    let mut value = base.clone();
    value["format"] = json!(2);
    add_negative(
        &mut negatives,
        "unsupported-format",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["extra"] = json!(true);
    add_negative(
        &mut negatives,
        "unknown-root-field",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value
        .as_object_mut()
        .ok_or_else(|| "trace root is not an object".to_owned())?
        .remove("events");
    add_negative(
        &mut negatives,
        "missing-events",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["kind"] = json!("unknown");
    add_negative(
        &mut negatives,
        "invalid-event-kind",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["sessionId"] = json!("01");
    add_negative(
        &mut negatives,
        "invalid-session-decimal",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["timestampMicroseconds"] = json!("-1");
    add_negative(
        &mut negatives,
        "negative-timestamp",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][3]["timestampMicroseconds"] = json!("1");
    add_negative(
        &mut negatives,
        "non-monotonic-timestamp",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["revision"]["sessionId"] = json!("2");
    add_negative(
        &mut negatives,
        "session-mismatch",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;

    let mut value = base.clone();
    value["events"][0]["counters"]["admittedFrames"] = json!("01");
    add_negative(
        &mut negatives,
        "invalid-counter-decimal",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["counters"] = Value::Null;
    add_negative(
        &mut negatives,
        "null-counters",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["counters"]["extra"] = json!("0");
    add_negative(
        &mut negatives,
        "unknown-counter",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]
        .as_object_mut()
        .ok_or_else(|| "event is not an object".to_owned())?
        .remove("timestampMicroseconds");
    add_negative(
        &mut negatives,
        "missing-timestamp",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["revision"]["kind"] = json!("unknown");
    add_negative(
        &mut negatives,
        "invalid-revision-kind",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["revision"]["number"] = json!("18446744073709551616");
    add_negative(
        &mut negatives,
        "revision-overflow",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["timestampMicroseconds"] = json!("-0");
    add_negative(
        &mut negatives,
        "negative-zero-timestamp",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["sourceSequence"] = json!("0");
    add_negative(
        &mut negatives,
        "zero-source-sequence",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["sessionRevision"] = json!("0");
    add_negative(
        &mut negatives,
        "zero-session-revision",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["format"] = json!(1.5);
    add_negative(
        &mut negatives,
        "fractional-format",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"] = json!({});
    add_negative(
        &mut negatives,
        "events-not-array",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0] = Value::Null;
    add_negative(
        &mut negatives,
        "null-event",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["revision"] = Value::Null;
    add_negative(
        &mut negatives,
        "null-revision",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["sessionRevision"] = json!("18446744073709551616");
    add_negative(
        &mut negatives,
        "session-revision-overflow",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;
    let mut value = base.clone();
    value["events"][0]["counters"]["queuedFrames"] = json!(0);
    add_negative(
        &mut negatives,
        "numeric-counter",
        serde_json::to_string(&value).map_err(|e| e.to_string())?,
    )?;

    let required: std::collections::BTreeSet<&str> = [
        "invalid-json",
        "invalid-format",
        "unsupported-format",
        "unknown-field",
        "missing-field",
        "invalid-field",
        "invalid-decimal",
        "negative-timestamp",
        "non-monotonic-timestamp",
        "session-mismatch",
    ]
    .into_iter()
    .collect();
    let actual: std::collections::BTreeSet<&str> = negatives
        .iter()
        .filter_map(|entry| entry["expectedCode"].as_str())
        .collect();
    if !required.is_subset(&actual) {
        return Err(format!("negative trace coverage is incomplete: {actual:?}"));
    }
    let size_error = match TraceLog::from_json(&" ".repeat(MAX_TRACE_BYTES + 1)) {
        Ok(_) => return Err("oversized trace was accepted".to_owned()),
        Err(error) => error,
    };
    if size_error.code() != "size-limit" {
        return Err("trace size cap returned the wrong error".to_owned());
    }
    Ok(negatives)
}

fn trace_vectors() -> Result<Value, String> {
    let positives = positive_traces()?;
    let measurement_text = positives
        .iter()
        .find(|(name, _)| *name == "measurement-events-session-1")
        .map(|(_, text)| text.clone())
        .ok_or_else(|| "measurement trace is missing".to_owned())?;
    let base: Value = serde_json::from_str(&measurement_text).map_err(|error| error.to_string())?;
    let positive_values: Vec<Value> = positives
        .into_iter()
        .map(|(name, text)| json!({"name": name, "text": text}))
        .collect();
    Ok(json!({
        "format": FIXTURE_FORMAT,
        "positive": positive_values,
        "negative": negative_traces(&base)?,
    }))
}

struct Generated {
    media: Vec<(&'static str, Vec<u8>)>,
    planning_text: String,
    trace_text: String,
    manifest_text: String,
}

fn build_generated(payload: &VerifiedPayload) -> Result<Generated, String> {
    if payload.coded_width != CODED_WIDTH || payload.coded_height != CODED_HEIGHT {
        return Err("the synthetic panel generator requires coded dimensions 64x48".to_owned());
    }
    let mut media: Vec<(&'static str, Vec<u8>)> = Vec::new();
    let mut videos = Vec::new();
    for (rotation, file) in [
        (0, "color-panel-0.mp4"),
        (90, "color-panel-90.mp4"),
        (270, "color-panel-270.mp4"),
    ] {
        let bytes = mux_mp4(payload, rotation)?;
        videos.push(video_fixture(payload, rotation, file, &bytes)?);
        media.push((file, bytes));
    }
    let mut rgba_frames = Vec::new();
    for (file, width, height, variant, timestamp, sequence) in [
        ("literal-4x4.rgba", 4, 4, 0, "0", "1"),
        ("literal-8x3.rgba", 8, 3, 1, "40000", "2"),
    ] {
        let bytes = literal_rgba(width, height, variant);
        rgba_frames.push(rgba_fixture(
            file, width, height, timestamp, sequence, &bytes,
        ));
        media.push((file, bytes));
    }
    let plans = planning_fixtures();
    let planning = planning_golden(&plans)?;
    let traces = trace_vectors()?;
    let manifest = FixtureManifest {
        format: FIXTURE_FORMAT,
        videos,
        rgba_frames,
        planning_fixtures: plans,
    };
    let manifest_text =
        serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())? + "\n";
    let parsed = FixtureManifest::from_json(&manifest_text)
        .map_err(|error| format!("generated manifest does not parse: {error}"))?;
    if parsed != manifest {
        return Err("generated manifest does not round-trip".to_owned());
    }
    for entry in &manifest.videos {
        let bytes = media
            .iter()
            .find(|(name, _)| *name == entry.file)
            .map(|(_, bytes)| bytes)
            .ok_or_else(|| format!("missing generated video {}", entry.file))?;
        verify_video_bytes(entry, bytes).map_err(|error| error.to_string())?;
    }
    for entry in &manifest.rgba_frames {
        let bytes = media
            .iter()
            .find(|(name, _)| *name == entry.file)
            .map(|(_, bytes)| bytes)
            .ok_or_else(|| format!("missing generated RGBA file {}", entry.file))?;
        load_rgba_bytes(entry, bytes).map_err(|error| error.to_string())?;
    }
    if media.len() != 5 {
        return Err("generated media count is not five".to_owned());
    }
    Ok(Generated {
        media,
        planning_text: serde_json::to_string_pretty(&planning).map_err(|e| e.to_string())? + "\n",
        trace_text: serde_json::to_string_pretty(&traces).map_err(|e| e.to_string())? + "\n",
        manifest_text,
    })
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if !manifest_dir.is_absolute() {
        return Err("CARGO_MANIFEST_DIR is not absolute".to_owned());
    }
    let candidate = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "cannot derive workspace root".to_owned())?;
    let root = fs::canonicalize(candidate).map_err(|error| error.to_string())?;
    let metadata = fs::symlink_metadata(&root).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("workspace root is not a real directory".to_owned());
    }
    let manifest = root.join("Cargo.toml");
    let metadata = fs::symlink_metadata(manifest).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("workspace Cargo.toml is not a regular file".to_owned());
    }
    Ok(root)
}

fn validate_output_argument(arg: &str) -> Result<(PathBuf, usize), String> {
    if arg.is_empty() {
        return Err("fixture output path is empty".to_owned());
    }
    let path = Path::new(arg);
    let mut components = Vec::new();
    for component in path.components() {
        let Component::Normal(part) = component else {
            return Err("fixture output path contains an unsafe component".to_owned());
        };
        let text = part
            .to_str()
            .ok_or_else(|| "fixture output path is not UTF-8".to_owned())?;
        if text.is_empty() {
            return Err("fixture output path contains an empty component".to_owned());
        }
        components.push(text);
    }
    if components.len() < 2
        || components.len() > 3
        || components[0] != "build"
        || components[1] != "fixtures"
    {
        return Err("fixture output must be build/fixtures or one direct child".to_owned());
    }
    if components.len() == 3 {
        let child = components[2].as_bytes();
        if child.is_empty()
            || child.len() > 64
            || !child[0].is_ascii_alphanumeric()
            || !child[1..]
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return Err("fixture output child has an invalid filename".to_owned());
        }
    }
    let mut relative = PathBuf::new();
    for component in &components {
        relative.push(component);
    }
    Ok((relative, components.len()))
}

fn prepare_output_dir_at(root: &Path, arg: &str) -> Result<PathBuf, String> {
    let (relative, component_count) = validate_output_argument(arg)?;
    let root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let metadata = fs::symlink_metadata(&root).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("workspace root is not a real directory".to_owned());
    }
    let requested = root.join(&relative);
    let mut cursor = root.clone();
    let mut nearest = root.clone();
    let mut missing = false;
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err("fixture output path contains an unsafe component".to_owned());
        };
        if missing {
            break;
        }
        cursor.push(part);
        match fs::symlink_metadata(&cursor) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(format!(
                        "fixture output refuses symlink {}",
                        cursor.display()
                    ));
                }
                if !metadata.is_dir() {
                    return Err(format!(
                        "fixture output component {} is not a directory",
                        cursor.display()
                    ));
                }
                nearest = cursor.clone();
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => missing = true,
            Err(error) => return Err(error.to_string()),
        }
    }
    if !fs::canonicalize(&nearest)
        .map_err(|error| error.to_string())?
        .starts_with(&root)
    {
        return Err("fixture output escapes the workspace".to_owned());
    }
    fs::create_dir_all(&requested).map_err(|error| error.to_string())?;
    let permitted =
        fs::canonicalize(root.join("build").join("fixtures")).map_err(|error| error.to_string())?;
    let requested = fs::canonicalize(&requested).map_err(|error| error.to_string())?;
    let contained = if component_count == 2 {
        requested == permitted
    } else {
        requested.parent() == Some(permitted.as_path())
    };
    if !permitted.starts_with(&root) || !contained || !requested.starts_with(&permitted) {
        return Err("fixture output is outside build/fixtures".to_owned());
    }
    let metadata = fs::symlink_metadata(&requested).map_err(|error| error.to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("fixture output is not a real directory".to_owned());
    }
    Ok(requested)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(format!(
                    "refusing to replace non-regular file {}",
                    path.display()
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "output filename is not UTF-8".to_owned())?;
    let sequence = TEMP_NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_file_name(format!(
        ".{file_name}.{}.{sequence}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| error.to_string())?;
        file.write_all(bytes).map_err(|error| error.to_string())?;
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        match fs::rename(&temporary, path) {
            Ok(()) => Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
                if metadata.file_type().is_symlink() || !metadata.is_file() {
                    return Err("rename target is not a regular file".to_owned());
                }
                fs::remove_file(path).map_err(|error| error.to_string())?;
                fs::rename(&temporary, path).map_err(|error| error.to_string())
            }
            Err(error) => Err(error.to_string()),
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn write_generated(output: &Path, generated: &Generated) -> Result<(), String> {
    for (name, bytes) in &generated.media {
        write_atomic(&output.join(name), bytes)?;
    }
    write_atomic(
        &output.join("planning-golden.json"),
        generated.planning_text.as_bytes(),
    )?;
    write_atomic(
        &output.join("trace-vectors.json"),
        generated.trace_text.as_bytes(),
    )?;
    write_atomic(
        &output.join("manifest.json"),
        generated.manifest_text.as_bytes(),
    )?;
    FixtureSet::load(output)
        .map_err(|error| format!("written fixture set failed to load: {error}"))?;
    Ok(())
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.len() > 1 {
        return Err("fixture_vectors accepts at most one output directory".to_owned());
    }
    let output_arg = arguments
        .first()
        .map(String::as_str)
        .unwrap_or("build/fixtures");
    let mut input = Vec::new();
    std::io::stdin()
        .take(INPUT_CAP as u64 + 1)
        .read_to_end(&mut input)
        .map_err(|error| format!("cannot read encoder payload: {error}"))?;
    if input.len() > INPUT_CAP {
        return Err("encoder payload exceeds 16 MiB".to_owned());
    }
    let payload: EncodePayload = serde_json::from_slice(&input)
        .map_err(|error| format!("invalid encoder payload: {error}"))?;
    let payload = verify_payload(payload)?;
    let generated = build_generated(&payload)?;
    let root = workspace_root()?;
    let output = prepare_output_dir_at(&root, output_arg)?;
    write_generated(&output, &generated)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("fixture_vectors: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_payload() -> VerifiedPayload {
        let durations = [40000, 50000, 33456, 40000];
        let timestamps = [0, 40000, 90000, 123456];
        let chunks = durations
            .into_iter()
            .zip(timestamps)
            .enumerate()
            .map(|(index, (duration, timestamp))| VerifiedChunk {
                sample_type: if index == 0 {
                    SampleType::Key
                } else {
                    SampleType::Delta
                },
                timestamp,
                duration,
                data: vec![index as u8 + 1; index + 3],
            })
            .collect();
        VerifiedPayload {
            timescale: TIMESCALE,
            coded_width: CODED_WIDTH,
            coded_height: CODED_HEIGHT,
            video_codec: "avc1.42001f".to_owned(),
            avcc: vec![1, 2, 3, 4],
            chunks,
            total_duration: 163456,
        }
    }

    fn read_u32(bytes: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("four bytes"))
    }

    fn read_u16(bytes: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes(bytes[offset..offset + 2].try_into().expect("two bytes"))
    }

    fn read_i32(bytes: &[u8], offset: usize) -> i32 {
        i32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("four bytes"))
    }

    fn box_range(bytes: &[u8], kind: &[u8; 4]) -> (usize, usize) {
        let type_offset = bytes
            .windows(4)
            .rposition(|window| window == kind)
            .expect("box type exists");
        let start = type_offset - 4;
        let size = read_u32(bytes, start) as usize;
        (start, size)
    }

    fn validate_sizes(bytes: &[u8], start: usize, end: usize, depth: usize) {
        assert!(depth <= 8);
        let mut position = start;
        while position < end {
            assert!(end - position >= 8);
            let size = read_u32(bytes, position) as usize;
            assert!(size >= 8 && position + size <= end);
            let kind = &bytes[position + 4..position + 8];
            if matches!(
                kind,
                b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"dinf"
            ) {
                validate_sizes(bytes, position + 8, position + size, depth + 1);
            }
            if kind == b"stsd" {
                validate_sizes(bytes, position + 16, position + size, depth + 1);
            }
            position += size;
        }
        assert_eq!(position, end);
    }

    #[test]
    fn mp4_box_layout_offsets_and_matrices_match_contract() {
        let payload = fake_payload();
        for rotation in [0, 90, 270] {
            let bytes = mux_mp4(&payload, rotation).expect("mux");
            validate_sizes(&bytes, 0, bytes.len(), 0);
            let (ftyp, ftyp_size) = box_range(&bytes, b"ftyp");
            assert_eq!((ftyp, ftyp_size), (0, 28));
            assert_eq!(&bytes[4..8], b"ftyp");
            let (mdat, _) = box_range(&bytes, b"mdat");
            assert_eq!(mdat, 28);
            let (stco, stco_size) = box_range(&bytes, b"stco");
            assert_eq!(stco_size, 20);
            assert_eq!(read_u32(&bytes, stco + 16), 36);
            assert_eq!(mdat + 8, 36);
            let (stsc, stsc_size) = box_range(&bytes, b"stsc");
            assert_eq!(stsc_size, 28);
            assert_eq!(read_u32(&bytes, stsc + 12), 1);
            assert_eq!(read_u32(&bytes, stsc + 16), 1);

            let (tkhd, tkhd_size) = box_range(&bytes, b"tkhd");
            assert_eq!(tkhd_size, 92);
            assert_eq!(bytes[tkhd + 8], 0);
            assert_eq!(&bytes[tkhd + 9..tkhd + 12], &[0, 0, 3]);
            let matrix = rotation_matrix(rotation).expect("matrix");
            for (index, expected) in matrix.into_iter().enumerate() {
                assert_eq!(read_i32(&bytes, tkhd + 48 + index * 4), expected);
            }
            assert_eq!(read_u32(&bytes, tkhd + 84), 64 * 65536);
            assert_eq!(read_u32(&bytes, tkhd + 88), 48 * 65536);

            for kind in [b"mvhd", b"mdhd"] {
                let (start, _) = box_range(&bytes, kind);
                assert_eq!(read_u32(&bytes, start + 20), 1_000_000);
                assert_eq!(read_u32(&bytes, start + 24), 163456);
            }
            let (avc1, _) = box_range(&bytes, b"avc1");
            assert_eq!(read_u16(&bytes, avc1 + 32), 64);
            assert_eq!(read_u16(&bytes, avc1 + 34), 48);
            let (avcc, avcc_size) = box_range(&bytes, b"avcC");
            assert_eq!(avcc_size, 12);
            assert_eq!(&bytes[avcc + 8..avcc + avcc_size], payload.avcc);
            let (stss, _) = box_range(&bytes, b"stss");
            assert_eq!(read_u32(&bytes, stss + 12), 1);
            assert_eq!(read_u32(&bytes, stss + 16), 1);
        }
    }

    #[test]
    fn stts_merges_only_adjacent_equal_durations() {
        assert_eq!(
            run_length_deltas(&[1000, 1000, 2000, 1000]),
            vec![(2, 1000), (1, 2000), (1, 1000)]
        );
    }

    #[test]
    fn generated_bundle_round_trips_in_memory() {
        let generated = build_generated(&fake_payload()).expect("generated bundle");
        assert_eq!(generated.media.len(), 5);
        let manifest = FixtureManifest::from_json(&generated.manifest_text).expect("manifest");
        assert_eq!(manifest.videos.len(), 3);
        assert_eq!(manifest.rgba_frames.len(), 2);
        assert_eq!(manifest.planning_fixtures.len(), 2);
        let traces: Value = serde_json::from_str(&generated.trace_text).expect("trace vectors");
        assert_eq!(traces["positive"].as_array().map(Vec::len), Some(3));
        assert!(
            traces["negative"]
                .as_array()
                .is_some_and(|entries| entries.len() >= 24)
        );
    }
}

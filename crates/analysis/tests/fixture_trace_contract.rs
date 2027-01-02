use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use analysis::fixture::{
    FixtureError, FixtureManifest, FixtureSet, GoalInput, MAX_FIXTURE_FILE_BYTES,
    MAX_MANIFEST_BYTES, PlanningFixture, PlanningStep, RouteInput, StartInput,
    load_fixture_manifest, load_rgba_bytes, sha256_hex, verify_video_bytes,
};
use analysis::protocol::{
    DeclarationKindDto, ErrorCode, ProtocolHandler, RegionDto, RevisionIdDto,
};
use analysis::trace::{
    MAX_TRACE_BYTES, MAX_TRACE_EVENTS, TraceCounters, TraceError, TraceEvent, TraceEventKind,
    TraceLog, load_trace_log,
};
use analysis::{Declaration, DeclarationKind, DomainError, Gravity, SessionOwner, SourceKind};
use serde_json::{Value, json};

fn base_manifest_value() -> Value {
    json!({
        "format": 1,
        "videos": [{
            "file": "sample-0.mp4",
            "containerFormat": "mp4",
            "videoCodec": "avc1.42001f",
            "rotationDegrees": 0,
            "width": 64,
            "height": 48,
            "displayWidth": 64,
            "displayHeight": 48,
            "tkhdMatrix": [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824],
            "byteSize": "100",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "timescale": 1000000,
            "frames": [{
                "index": 0,
                "timestampMicroseconds": "0",
                "durationMicroseconds": "40000",
                "sampleType": "key",
                "expectedPanels": [
                    {
                        "sampleRegion": {"x": 14, "y": 12, "width": 1, "height": 1},
                        "rgba": [255, 0, 0, 255],
                        "rgbaTolerance": {"r": 8, "g": 8, "b": 8, "a": 0}
                    },
                    {
                        "sampleRegion": {"x": 50, "y": 12, "width": 1, "height": 1},
                        "rgba": [0, 255, 0, 255],
                        "rgbaTolerance": {"r": 8, "g": 8, "b": 8, "a": 0}
                    },
                    {
                        "sampleRegion": {"x": 14, "y": 36, "width": 1, "height": 1},
                        "rgba": [0, 0, 255, 255],
                        "rgbaTolerance": {"r": 8, "g": 8, "b": 8, "a": 0}
                    },
                    {
                        "sampleRegion": {"x": 50, "y": 36, "width": 1, "height": 1},
                        "rgba": [255, 255, 0, 255],
                        "rgbaTolerance": {"r": 8, "g": 8, "b": 8, "a": 0}
                    }
                ]
            }]
        }],
        "rgbaFrames": [{
            "file": "sample.rgba",
            "width": 4,
            "height": 4,
            "byteStride": 16,
            "pixelFormat": "rgba8",
            "rowOrder": "top-to-bottom",
            "alphaSemantics": "source-alpha-exact",
            "timestampMicroseconds": "0",
            "sourceSequence": "1",
            "byteSize": "64",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
        }],
        "planningFixtures": [{
            "name": "plan-a",
            "operations": [{"operation": "declare-source", "name": "src-a"}]
        }]
    })
}

fn base_manifest_text() -> String {
    let manifest: FixtureManifest =
        serde_json::from_value(base_manifest_value()).expect("base manifest deserializes");
    manifest.to_json().expect("base manifest serializes")
}

fn manifest_error(value: Value) -> FixtureError {
    FixtureManifest::from_json(&serde_json::to_string(&value).expect("vector serializes"))
        .expect_err("negative manifest accepted")
}

#[test]
fn manifest_negative_vectors_share_stable_codes() {
    assert_eq!(
        FixtureManifest::from_json("{").expect_err("syntax").code(),
        "invalid-json"
    );
    assert_eq!(
        FixtureManifest::from_json("").expect_err("empty").code(),
        "invalid-json"
    );
    assert_eq!(
        FixtureManifest::from_json("[]").expect_err("root").code(),
        "invalid-format"
    );

    let mut value = base_manifest_value();
    value["format"] = json!(2);
    assert_eq!(manifest_error(value).code(), "unsupported-format");
    let text = base_manifest_text().replacen("\"format\":1,", "\"format\":2.0,", 1);
    assert_eq!(
        FixtureManifest::from_json(&text)
            .expect_err("float format")
            .code(),
        "unsupported-format"
    );

    let mut value = base_manifest_value();
    value["extra"] = json!(true);
    assert_eq!(manifest_error(value).code(), "unknown-field");
    let mut value = base_manifest_value();
    value.as_object_mut().expect("root").remove("videos");
    assert_eq!(manifest_error(value).code(), "missing-field");

    for mutate in [
        (|value: &mut Value| value["videos"][0]["width"] = json!(0)) as fn(&mut Value),
        (|value: &mut Value| value["videos"][0]["tkhdMatrix"][1] = json!(1)),
        (|value: &mut Value| value["planningFixtures"][0]["name"] = json!("")),
        (|value: &mut Value| value["planningFixtures"][0]["name"] = json!("a".repeat(129))),
        (|value: &mut Value| value["planningFixtures"][0]["operations"] = json!([])),
    ] {
        let mut value = base_manifest_value();
        mutate(&mut value);
        assert_eq!(manifest_error(value).code(), "invalid-field");
    }

    let mut value = base_manifest_value();
    value["videos"][0]["file"] = json!("../a.mp4");
    assert_eq!(manifest_error(value).code(), "invalid-path");
    for decimal in ["01", "0"] {
        let mut value = base_manifest_value();
        value["videos"][0]["byteSize"] = json!(decimal);
        assert_eq!(manifest_error(value).code(), "invalid-decimal");
    }
    let mut value = base_manifest_value();
    value["videos"][0]["frames"][0]["timestampMicroseconds"] = json!("-1");
    assert_eq!(manifest_error(value).code(), "negative-timestamp");
    let mut value = base_manifest_value();
    value["rgbaFrames"][0]["timestampMicroseconds"] = json!("-1");
    assert_eq!(manifest_error(value).code(), "negative-timestamp");

    assert_eq!(
        FixtureManifest::from_json(&" ".repeat(MAX_MANIFEST_BYTES + 1))
            .expect_err("oversized")
            .code(),
        "size-limit"
    );
    let mut value = base_manifest_value();
    let video = value["videos"][0].clone();
    value["videos"] = Value::Array((0..17).map(|_| video.clone()).collect());
    assert_eq!(manifest_error(value).code(), "size-limit");
    let mut value = base_manifest_value();
    value["videos"][0]["width"] = json!(4097);
    assert_eq!(manifest_error(value).code(), "size-limit");
    let base = base_manifest_text();
    for bad in [
        base.replacen("\"name\":\"plan-a\"", "\"name\":\"\\ud800\"", 1),
        base.replacen("\"name\":\"plan-a\"", "\"\\ud800\":\"plan-a\"", 1),
    ] {
        assert_ne!(bad, base);
        assert_eq!(
            FixtureManifest::from_json(&bad)
                .expect_err("unpaired surrogate")
                .code(),
            "invalid-json"
        );
    }
    let good = base.replacen("\"name\":\"plan-a\"", "\"name\":\"\\ud83d\\ude00\"", 1);
    assert_ne!(good, base);
    assert!(FixtureManifest::from_json(&good).is_ok());
}

#[test]
fn manifest_accepts_integer_valued_float_numbers() {
    for text in [
        base_manifest_text().replacen("\"format\":1,", "\"format\":1.0,", 1),
        base_manifest_text().replacen("\"width\":64,", "\"width\":64.0,", 1),
    ] {
        let parsed = FixtureManifest::from_json(&text).expect("integer float accepted");
        let expected: FixtureManifest =
            serde_json::from_value(base_manifest_value()).expect("base typed value");
        assert_eq!(parsed, expected);
    }
    let mut value = base_manifest_value();
    value["videos"][0]["frames"][0]["expectedPanels"][0]["sampleRegion"]["x"] = json!(-0.0);
    let parsed = FixtureManifest::from_json(&serde_json::to_string(&value).expect("serialize"))
        .expect("negative zero accepted");
    assert_eq!(
        parsed.videos[0].frames[0].expected_panels[0]
            .sample_region
            .x,
        0
    );

    let mut rotated = base_manifest_value();
    rotated["videos"][0]["rotationDegrees"] = json!(90);
    rotated["videos"][0]["displayWidth"] = json!(48);
    rotated["videos"][0]["displayHeight"] = json!(64);
    rotated["videos"][0]["tkhdMatrix"] = json!([
        0.0,
        65536.0,
        0.0,
        -65536.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1073741824.0
    ]);
    for index in [1, 3] {
        rotated["videos"][0]["frames"][0]["expectedPanels"][index]["sampleRegion"]["x"] = json!(47);
    }
    let rotated_text = serde_json::to_string(&rotated).expect("rotated manifest serializes");
    assert!(rotated_text.contains("-65536.0"));
    let parsed = FixtureManifest::from_json(&rotated_text).expect("negative matrix float accepted");
    let mut expected_value = rotated.clone();
    expected_value["videos"][0]["tkhdMatrix"] =
        json!([0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824]);
    let expected: FixtureManifest =
        serde_json::from_value(expected_value).expect("rotated typed value");
    assert_eq!(parsed, expected);
}

fn full_plan() -> PlanningFixture {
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
                scene_id: "scene-synthetic-1".to_owned(),
                revision: "rev-scene-1".to_owned(),
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
            },
            PlanningStep::SetGravity {
                scene_id: "scene-synthetic-1".to_owned(),
                revision: "rev-scene-1".to_owned(),
                down: [0.0, -1.0, 0.0],
            },
            PlanningStep::SetNominalScale {
                scene_id: "scene-synthetic-1".to_owned(),
                revision: "rev-scene-1".to_owned(),
                scene_units_per_nominal_unit: 0.25,
            },
            PlanningStep::SetBodyProfile {
                scene_id: "scene-synthetic-1".to_owned(),
                revision: "rev-scene-1".to_owned(),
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
                start: StartInput::Unresolved,
                goal: GoalInput::TopOut,
            },
        ],
    }
}

fn invalid_gravity_plan() -> PlanningFixture {
    PlanningFixture {
        name: "invalid-gravity".to_owned(),
        operations: vec![PlanningStep::SetGravity {
            scene_id: "scene-1".to_owned(),
            revision: "rev-1".to_owned(),
            down: [0.0, 0.0, 0.0],
        }],
    }
}

#[test]
fn planning_application_uses_real_domain_and_protocol_revisions() {
    let plan = full_plan();
    let mut owner = SessionOwner::new();
    let outcome = plan.apply_to_session(&mut owner).expect("native plan");
    assert_eq!(outcome.snapshots().len(), plan.operations.len() + 1);
    assert_eq!(outcome.snapshots()[0].session_id().to_string(), "1");
    assert_eq!(outcome.snapshots()[0].session_revision(), 1);
    let final_snapshot = outcome.snapshots().last().expect("final snapshot");
    assert_eq!(final_snapshot.session_revision(), 13);
    for kind in DeclarationKind::ALL {
        let expected = if kind == DeclarationKind::Evidence {
            8
        } else {
            2
        };
        assert_eq!(final_snapshot.output(kind).revision().number(), expected);
    }
    let Declaration::Evidence(evidence) = final_snapshot
        .output(DeclarationKind::Evidence)
        .declaration()
    else {
        panic!("evidence output");
    };
    assert_eq!(evidence.sources().len(), 2);
    assert_eq!(evidence.frames().len(), 3);
    assert_eq!(evidence.observations().len(), 2);
    assert!(
        evidence
            .sources()
            .iter()
            .all(|source| source.kind() == SourceKind::Synthetic)
    );
    assert_eq!(evidence.frames()[0].frame_id().source_sequence(), 1);
    assert_eq!(evidence.frames()[1].frame_id().source_sequence(), 3);

    let mut handler = ProtocolHandler::new();
    let pairs = plan.apply_to_protocol(&mut handler).expect("protocol plan");
    assert_eq!(pairs.len(), outcome.snapshots().len());
    for (index, (_, response)) in pairs.iter().enumerate() {
        let response: Value = serde_json::from_str(response).expect("response JSON");
        assert_eq!(
            response["result"]["snapshot"]["sessionRevision"].as_str(),
            Some(
                outcome.snapshots()[index]
                    .session_revision()
                    .to_string()
                    .as_str()
            )
        );
    }
}

#[test]
fn planning_rejections_preserve_domain_state_and_map_protocol_codes() {
    let plan = full_plan();
    let mut owner = SessionOwner::new();
    let created = owner.create().expect("create");
    owner
        .declare_source(created.session_id(), 1, SourceKind::Synthetic, "existing")
        .expect("existing source");
    let before = owner.get_current(created.session_id()).expect("current");
    assert_eq!(
        plan.apply_to_session(&mut owner)
            .expect_err("active session"),
        FixtureError::Domain(DomainError::ActiveSession)
    );
    assert_eq!(
        owner.get_current(created.session_id()).expect("current"),
        before
    );

    let mut owner = SessionOwner::new();
    assert_eq!(
        invalid_gravity_plan()
            .apply_to_session(&mut owner)
            .expect_err("invalid gravity"),
        FixtureError::Domain(DomainError::InvalidValue)
    );
    let current = owner
        .get_current("1".parse::<analysis::SessionId>().expect("session"))
        .expect("current");
    assert_eq!(current.session_revision(), 1);
    assert!(matches!(
        current.output(DeclarationKind::Gravity).declaration(),
        Declaration::Gravity(Gravity::Unknown)
    ));

    let mut handler = ProtocolHandler::new();
    let error = invalid_gravity_plan()
        .apply_to_protocol(&mut handler)
        .expect_err("invalid gravity rejected");
    assert_eq!(error, FixtureError::Rejected(ErrorCode::InvalidValue));
    assert_eq!(error.code(), "invalid-value");
}

fn event(kind: TraceEventKind, timestamp: &str) -> TraceEvent {
    TraceEvent {
        kind,
        timestamp_microseconds: timestamp.to_owned(),
        session_revision: None,
        revision: None,
        source_sequence: None,
        counters: None,
    }
}

fn trace_with_events(count: usize) -> TraceLog {
    let mut log = TraceLog::new(1).expect("session");
    for _ in 0..count {
        log.push_event(event(TraceEventKind::FrameDeclared, "0"))
            .expect("event");
    }
    log
}

#[test]
fn trace_serialization_enforces_byte_cap() {
    let mut low = 0_usize;
    let mut high = MAX_TRACE_EVENTS;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        if trace_with_events(middle).to_json().is_ok() {
            low = middle;
        } else {
            high = middle - 1;
        }
    }

    let log = trace_with_events(low);
    let text = log.to_json().expect("under cap");
    assert!(text.len() <= MAX_TRACE_BYTES);
    assert_eq!(TraceLog::from_json(&text).expect("round trip"), log);
    assert!(low + 1 < MAX_TRACE_EVENTS);
    let error = trace_with_events(low + 1).to_json().expect_err("over cap");
    assert_eq!(error.code(), "size-limit");
}

#[test]
fn trace_public_round_trip_covers_kinds_options_and_decimal_bounds() {
    let empty = TraceLog::new(7).expect("empty log");
    assert_eq!(
        TraceLog::from_bytes(empty.to_json().expect("JSON").as_bytes()).expect("bytes"),
        empty
    );
    assert_eq!(
        TraceLog::new(0).expect_err("zero session"),
        TraceError::InvalidDecimal
    );

    let kinds = [
        TraceEventKind::SourceDeclared,
        TraceEventKind::FrameDeclared,
        TraceEventKind::ObservationDeclared,
        TraceEventKind::DeclarationChanged,
        TraceEventKind::FrameRemoved,
    ];
    let mut log = TraceLog::new(1).expect("log");
    for (index, kind) in kinds.into_iter().enumerate() {
        let mut event = event(kind, if index <= 1 { "0" } else { "40000" });
        if index == 0 {
            event.session_revision = Some("2".to_owned());
            event.revision = Some(RevisionIdDto {
                session_id: "1".to_owned(),
                kind: DeclarationKindDto::Evidence,
                number: "2".to_owned(),
            });
            event.source_sequence = Some("1".to_owned());
            event.counters = Some(TraceCounters {
                admitted_frames: Some("0".to_owned()),
                dropped_frames: None,
                queued_frames: Some("18446744073709551615".to_owned()),
                superseded_outputs: None,
            });
        }
        log.push_event(event).expect("valid event");
    }
    let mut maximum = event(TraceEventKind::DeclarationChanged, "9223372036854775807");
    maximum.session_revision = Some("18446744073709551615".to_owned());
    maximum.source_sequence = Some("18446744073709551615".to_owned());
    maximum.counters = Some(TraceCounters {
        admitted_frames: Some("18446744073709551615".to_owned()),
        dropped_frames: Some("18446744073709551615".to_owned()),
        queued_frames: Some("18446744073709551615".to_owned()),
        superseded_outputs: Some("18446744073709551615".to_owned()),
    });
    log.push_event(maximum).expect("maximum values");
    let text = log.to_json().expect("serialize");
    assert!(!text.contains(": null"));
    assert!(!text.contains(": "));
    assert_eq!(TraceLog::from_json(&text).expect("round trip"), log);
    assert_eq!(
        TraceLog::from_json(&text)
            .expect("round trip")
            .to_json()
            .expect("JSON"),
        text
    );
}

#[test]
fn trace_validation_errors_are_ordered_and_stable() {
    let mut log = TraceLog::new(1).expect("log");
    log.push_event(event(TraceEventKind::FrameDeclared, "2"))
        .expect("first");
    assert_eq!(
        log.push_event(event(TraceEventKind::FrameDeclared, "1")),
        Err(TraceError::NonMonotonicTimestamp)
    );
    assert_eq!(
        log.push_event(event(TraceEventKind::FrameDeclared, "-1")),
        Err(TraceError::NegativeTimestamp)
    );
    assert_eq!(
        log.push_event(event(TraceEventKind::FrameDeclared, "01")),
        Err(TraceError::InvalidDecimal)
    );
    let mut mismatch = event(TraceEventKind::DeclarationChanged, "2");
    mismatch.revision = Some(RevisionIdDto {
        session_id: "2".to_owned(),
        kind: DeclarationKindDto::Evidence,
        number: "1".to_owned(),
    });
    assert_eq!(log.push_event(mismatch), Err(TraceError::SessionMismatch));

    for (text, code) in [
        ("{", "invalid-json"),
        ("[]", "invalid-format"),
        (
            r#"{"format":2,"sessionId":"1","events":[]}"#,
            "unsupported-format",
        ),
        (
            r#"{"format":1,"sessionId":"1","events":[],"extra":true}"#,
            "unknown-field",
        ),
        (r#"{"format":1,"sessionId":"1"}"#, "missing-field"),
        (
            r#"{"format":1,"sessionId":"1","events":[{"kind":"bad","timestampMicroseconds":"0"}]}"#,
            "invalid-field",
        ),
        (
            r#"{"format":1,"sessionId":"01","events":[]}"#,
            "invalid-decimal",
        ),
        (
            r#"{"format":1,"sessionId":"1","events":[{"kind":"frame-declared","timestampMicroseconds":"-1"}]}"#,
            "negative-timestamp",
        ),
        (
            r#"{"format":1,"sessionId":"1","events":[{"kind":"frame-declared","timestampMicroseconds":"2"},{"kind":"frame-declared","timestampMicroseconds":"1"}]}"#,
            "non-monotonic-timestamp",
        ),
        (
            r#"{"format":1,"sessionId":"1","events":[{"kind":"declaration-changed","timestampMicroseconds":"0","revision":{"sessionId":"2","kind":"evidence","number":"1"}}]}"#,
            "session-mismatch",
        ),
    ] {
        assert_eq!(TraceLog::from_json(text).expect_err(text).code(), code);
    }
    assert_eq!(
        TraceLog::from_json(&" ".repeat(MAX_TRACE_BYTES + 1))
            .expect_err("size")
            .code(),
        "size-limit"
    );
    assert_eq!(
        TraceLog::from_bytes(&[0xff]).expect_err("UTF-8").code(),
        "invalid-json"
    );

    let mut full = TraceLog::new(1).expect("log");
    for _ in 0..MAX_TRACE_EVENTS {
        full.push_event(event(TraceEventKind::FrameDeclared, "0"))
            .expect("event");
    }
    assert_eq!(
        full.push_event(event(TraceEventKind::FrameDeclared, "0")),
        Err(TraceError::SizeLimit)
    );
}

static TEMP_NEXT: AtomicU64 = AtomicU64::new(0);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new() -> Self {
        let sequence = TEMP_NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "betabreaker-fixture-contract-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir(&path).expect("temp root");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn writable_manifest(video: &[u8], rgba: &[u8]) -> Value {
    let mut value = base_manifest_value();
    value["videos"][0]["byteSize"] = json!(video.len().to_string());
    value["videos"][0]["sha256"] = json!(sha256_hex(video));
    value["rgbaFrames"][0]["byteSize"] = json!(rgba.len().to_string());
    value["rgbaFrames"][0]["sha256"] = json!(sha256_hex(rgba));
    value
}

fn write_manifest(dir: &Path, value: &Value) {
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_vec(value).expect("manifest JSON"),
    )
    .expect("write manifest");
}

#[test]
fn native_fixture_loaders_verify_files_and_integrity() {
    let temp = TempRoot::new();
    let video = b"small synthetic video bytes";
    let rgba = vec![7_u8; 64];
    write_manifest(temp.path(), &writable_manifest(video, &rgba));
    std::fs::write(temp.path().join("sample-0.mp4"), video).expect("video");
    std::fs::write(temp.path().join("sample.rgba"), &rgba).expect("rgba");
    let set = FixtureSet::load(temp.path()).expect("fixture set");
    assert_eq!(
        set.load_video(&set.manifest().videos[0])
            .expect("video bytes"),
        video
    );
    assert_eq!(
        set.load_rgba(&set.manifest().rgba_frames[0])
            .expect("rgba bytes"),
        rgba
    );

    let manifest = load_fixture_manifest(&temp.path().join("manifest.json")).expect("manifest");
    assert!(verify_video_bytes(&manifest.videos[0], video).is_ok());
    assert!(load_rgba_bytes(&manifest.rgba_frames[0], &rgba).is_ok());
    assert_eq!(
        verify_video_bytes(&manifest.videos[0], b"bad")
            .expect_err("length")
            .code(),
        "integrity-mismatch"
    );
    let mut corrupted = rgba.clone();
    corrupted[0] ^= 1;
    assert_eq!(
        load_rgba_bytes(&manifest.rgba_frames[0], &corrupted)
            .expect_err("digest")
            .code(),
        "integrity-mismatch"
    );

    let missing = TempRoot::new();
    assert_eq!(
        FixtureSet::load(missing.path())
            .expect_err("missing manifest")
            .code(),
        "unavailable"
    );
    write_manifest(missing.path(), &writable_manifest(video, &rgba));
    std::fs::write(missing.path().join("sample-0.mp4"), video).expect("video");
    assert_eq!(
        FixtureSet::load(missing.path())
            .expect_err("missing rgba")
            .code(),
        "unavailable"
    );

    let truncated = TempRoot::new();
    write_manifest(truncated.path(), &writable_manifest(video, &rgba));
    std::fs::write(truncated.path().join("sample-0.mp4"), video).expect("video");
    std::fs::write(truncated.path().join("sample.rgba"), &rgba[..63]).expect("short rgba");
    assert_eq!(
        FixtureSet::load(truncated.path())
            .expect_err("truncated")
            .code(),
        "integrity-mismatch"
    );

    let oversized = TempRoot::new();
    write_manifest(oversized.path(), &writable_manifest(video, &rgba));
    std::fs::write(oversized.path().join("sample-0.mp4"), video).expect("video");
    let file = std::fs::File::create(oversized.path().join("sample.rgba")).expect("large file");
    file.set_len(MAX_FIXTURE_FILE_BYTES + 1)
        .expect("sparse size");
    assert_eq!(
        FixtureSet::load(oversized.path())
            .expect_err("oversized")
            .code(),
        "size-limit"
    );
}

#[test]
fn native_loaders_reject_invalid_paths_and_links() {
    for file in ["../x.rgba", "a/b.rgba", "a\\b.rgba", "", "."] {
        let mut value = base_manifest_value();
        value["rgbaFrames"][0]["file"] = json!(file);
        let temp = TempRoot::new();
        write_manifest(temp.path(), &value);
        assert_eq!(
            load_fixture_manifest(&temp.path().join("manifest.json"))
                .expect_err("invalid path")
                .code(),
            "invalid-path"
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let temp = TempRoot::new();
        let video = b"video";
        let rgba = vec![0_u8; 64];
        write_manifest(temp.path(), &writable_manifest(video, &rgba));
        std::fs::write(temp.path().join("sample-0.mp4"), video).expect("video");
        std::fs::write(temp.path().join("actual.rgba"), &rgba).expect("rgba");
        symlink("actual.rgba", temp.path().join("sample.rgba")).expect("rgba link");
        assert_eq!(
            FixtureSet::load(temp.path())
                .expect_err("rgba symlink")
                .code(),
            "invalid-path"
        );

        let linked_manifest = TempRoot::new();
        symlink(
            temp.path().join("manifest.json"),
            linked_manifest.path().join("manifest.json"),
        )
        .expect("manifest link");
        assert_eq!(
            load_fixture_manifest(&linked_manifest.path().join("manifest.json"))
                .expect_err("manifest symlink")
                .code(),
            "invalid-path"
        );

        let linked_dir = TempRoot::new();
        let alias = linked_dir.path().join("alias");
        symlink(temp.path(), &alias).expect("directory link");
        assert_eq!(
            FixtureSet::load(&alias).expect_err("dir symlink").code(),
            "invalid-path"
        );
    }
}

#[cfg(unix)]
#[test]
fn native_loader_checks_containment_before_size_and_reads() {
    use std::os::unix::fs::symlink;

    let temp = TempRoot::new();
    let root = temp.path().join("root");
    let outside = temp.path().join("outside");
    std::fs::create_dir(&root).expect("fixture root");
    std::fs::create_dir(&outside).expect("outside root");
    let video = b"video";
    let rgba = vec![7_u8; 64];
    write_manifest(&root, &writable_manifest(video, &rgba));
    std::fs::write(root.join("sample-0.mp4"), video).expect("video");
    std::fs::write(root.join("sample.rgba"), &rgba).expect("rgba");
    std::fs::write(root.join("actual.rgba"), &rgba).expect("actual rgba");
    let set = FixtureSet::load(&root).expect("normal fixture set");
    let entry = set.manifest().rgba_frames[0].clone();
    assert_eq!(set.load_rgba(&entry).expect("normal rgba"), rgba);

    std::fs::remove_file(root.join("sample.rgba")).expect("remove regular rgba");
    symlink("actual.rgba", root.join("sample.rgba")).expect("inside root symlink");
    assert_eq!(
        set.load_rgba(&entry).expect_err("inside symlink").code(),
        "invalid-path"
    );

    let large = std::fs::File::create(outside.join("sample.rgba")).expect("outside file");
    large
        .set_len(MAX_FIXTURE_FILE_BYTES + 1)
        .expect("outside size");
    let original = temp.path().join("original");
    std::fs::rename(&root, &original).expect("move fixture root");
    symlink(&outside, &root).expect("escaping root symlink");
    assert_eq!(
        set.load_rgba(&entry).expect_err("escaping root").code(),
        "invalid-path"
    );
}

#[test]
fn native_trace_loader_round_trips_temp_files() {
    let temp = TempRoot::new();
    let mut log = TraceLog::new(9).expect("log");
    log.push_event(event(TraceEventKind::SourceDeclared, "0"))
        .expect("event");
    let path = temp.path().join("trace.json");
    std::fs::write(&path, log.to_json().expect("JSON")).expect("trace file");
    let loaded = load_trace_log(&path).expect("loaded trace");
    assert_eq!(loaded.session_id(), "9");
    assert_eq!(loaded.events(), log.events());
    assert_eq!(
        loaded.to_json().expect("JSON"),
        log.to_json().expect("JSON")
    );
    assert_eq!(
        load_trace_log(&temp.path().join("missing.json"))
            .expect_err("missing")
            .code(),
        "unavailable"
    );
}

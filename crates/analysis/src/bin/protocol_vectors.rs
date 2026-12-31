use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use analysis::protocol::*;
use serde_json::{Value, json};

const FALLBACK_OUTPUT_DIR: &str = "build/protocol-vectors";

struct VectorStore {
    coverage: BTreeSet<String>,
    positive_requests: Vec<Value>,
    negative_requests: Vec<Value>,
    responses: Vec<Value>,
    negative_responses: Vec<Value>,
    scripts: Vec<Value>,
}

impl VectorStore {
    fn new() -> Self {
        Self {
            coverage: BTreeSet::new(),
            positive_requests: Vec::new(),
            negative_requests: Vec::new(),
            responses: Vec::new(),
            negative_responses: Vec::new(),
            scripts: Vec::new(),
        }
    }

    fn mark(&mut self, key: &str) {
        self.coverage.insert(key.to_owned());
    }

    fn add_positive_request(&mut self, id: &str, request: &OperationRequest) {
        self.mark(&format!("command.{}", request.command_operation().name()));
        let text = serde_json::to_string(request).expect("request serializes");
        self.positive_requests.push(json!({
            "id": id,
            "coverage": [format!("command.{}", request.command_operation().name())],
            "text": text,
        }));
    }

    fn add_negative_request(
        &mut self,
        id: &str,
        description: &str,
        layer: &str,
        text: &str,
        fatal: bool,
        code: &str,
    ) {
        self.negative_requests.push(json!({
            "id": id,
            "description": description,
            "layer": layer,
            "text": text,
            "expected": {
                "fatal": fatal,
                "code": code,
            },
        }));
    }

    fn add_response(&mut self, id: &str, text: &str) {
        let value: Value = serde_json::from_str(text).expect("response parses as JSON");
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .expect("response has type");
        self.mark(&format!("response.{kind}"));
        match kind {
            "ready" => {
                let parsed: ReadyResponse = serde_json::from_str(text).expect("ready round trip");
                assert_eq!(
                    serde_json::to_string(&parsed).expect("ready reserializes"),
                    text
                );
            }
            "initialization-error" => {
                let parsed: InitializationErrorResponse =
                    serde_json::from_str(text).expect("initialization-error round trip");
                assert_eq!(
                    serde_json::to_string(&parsed).expect("initialization-error reserializes"),
                    text
                );
            }
            "accepted" => {
                let parsed: AcceptedResponse =
                    serde_json::from_str(text).expect("accepted round trip");
                assert_eq!(
                    serde_json::to_string(&parsed).expect("accepted reserializes"),
                    text
                );
                let mut coverage = BTreeSet::new();
                collect_accepted_coverage(&parsed, &mut coverage);
                for key in coverage {
                    self.mark(&key);
                }
            }
            "rejected" => {
                let parsed: RejectedResponse =
                    serde_json::from_str(text).expect("rejected round trip");
                assert_eq!(
                    serde_json::to_string(&parsed).expect("rejected reserializes"),
                    text
                );
                self.mark(&format!("error.{}", parsed.code.name()));
            }
            other => panic!("unexpected response type {other}"),
        }
        self.responses.push(json!({
            "id": id,
            "text": text,
        }));
    }

    fn add_negative_response(&mut self, id: &str, description: &str, text: &str) {
        self.negative_responses.push(json!({
            "id": id,
            "description": description,
            "text": text,
        }));
    }
}

trait CommandOperation {
    fn command_operation(&self) -> Operation;
}

impl CommandOperation for OperationRequest {
    fn command_operation(&self) -> Operation {
        match &self.command {
            CommandDto::Create => Operation::Create,
            CommandDto::Replace { .. } => Operation::Replace,
            CommandDto::Dispose { .. } => Operation::Dispose,
            CommandDto::GetCurrent { .. } => Operation::GetCurrent,
            CommandDto::GetOutput { .. } => Operation::GetOutput,
            CommandDto::DeclareSource { .. } => Operation::DeclareSource,
            CommandDto::RemoveSource { .. } => Operation::RemoveSource,
            CommandDto::DeclareFrame { .. } => Operation::DeclareFrame,
            CommandDto::RemoveFrame { .. } => Operation::RemoveFrame,
            CommandDto::DeclareObservation { .. } => Operation::DeclareObservation,
            CommandDto::RemoveObservation { .. } => Operation::RemoveObservation,
            CommandDto::SetOrientation { .. } => Operation::SetOrientation,
            CommandDto::SetGravity { .. } => Operation::SetGravity,
            CommandDto::SetNominalScale { .. } => Operation::SetNominalScale,
            CommandDto::SetBodyProfile { .. } => Operation::SetBodyProfile,
            CommandDto::SetRouteBoundaries { .. } => Operation::SetRouteBoundaries,
        }
    }
}

fn all_operations() -> Vec<Operation> {
    vec![
        Operation::Create,
        Operation::Replace,
        Operation::Dispose,
        Operation::GetCurrent,
        Operation::GetOutput,
        Operation::DeclareSource,
        Operation::RemoveSource,
        Operation::DeclareFrame,
        Operation::RemoveFrame,
        Operation::DeclareObservation,
        Operation::RemoveObservation,
        Operation::SetOrientation,
        Operation::SetGravity,
        Operation::SetNominalScale,
        Operation::SetBodyProfile,
        Operation::SetRouteBoundaries,
    ]
}

fn all_error_codes() -> Vec<ErrorCode> {
    vec![
        ErrorCode::SessionExists,
        ErrorCode::NoSession,
        ErrorCode::SessionMismatch,
        ErrorCode::InvalidSessionId,
        ErrorCode::WorkerError,
        ErrorCode::InvalidRequest,
        ErrorCode::InvalidValue,
        ErrorCode::DuplicateRequest,
        ErrorCode::StaleRequest,
        ErrorCode::StaleRevision,
        ErrorCode::DuplicateFrame,
        ErrorCode::StaleFrameSequence,
        ErrorCode::ReferenceInUse,
        ErrorCode::UnknownSource,
        ErrorCode::ReleasedSource,
        ErrorCode::UnknownFrame,
        ErrorCode::ReleasedFrame,
        ErrorCode::UnknownObservation,
        ErrorCode::ReleasedObservation,
        ErrorCode::UnknownRevision,
        ErrorCode::RevisionReleased,
        ErrorCode::SourceCapacity,
        ErrorCode::FrameCapacity,
        ErrorCode::ObservationCapacity,
        ErrorCode::IdExhausted,
    ]
}

fn error_coverage_key(code: ErrorCode) -> String {
    match code {
        ErrorCode::SessionExists => "error.session-exists".to_owned(),
        ErrorCode::NoSession => "error.no-session".to_owned(),
        ErrorCode::SessionMismatch => "error.session-mismatch".to_owned(),
        ErrorCode::InvalidSessionId => "error.invalid-session-id".to_owned(),
        ErrorCode::WorkerError => "error.worker-error".to_owned(),
        ErrorCode::InvalidRequest => "error.invalid-request".to_owned(),
        ErrorCode::InvalidValue => "error.invalid-value".to_owned(),
        ErrorCode::DuplicateRequest => "error.duplicate-request".to_owned(),
        ErrorCode::StaleRequest => "error.stale-request".to_owned(),
        ErrorCode::StaleRevision => "error.stale-revision".to_owned(),
        ErrorCode::DuplicateFrame => "error.duplicate-frame".to_owned(),
        ErrorCode::StaleFrameSequence => "error.stale-frame-sequence".to_owned(),
        ErrorCode::ReferenceInUse => "error.reference-in-use".to_owned(),
        ErrorCode::UnknownSource => "error.unknown-source".to_owned(),
        ErrorCode::ReleasedSource => "error.released-source".to_owned(),
        ErrorCode::UnknownFrame => "error.unknown-frame".to_owned(),
        ErrorCode::ReleasedFrame => "error.released-frame".to_owned(),
        ErrorCode::UnknownObservation => "error.unknown-observation".to_owned(),
        ErrorCode::ReleasedObservation => "error.released-observation".to_owned(),
        ErrorCode::UnknownRevision => "error.unknown-revision".to_owned(),
        ErrorCode::RevisionReleased => "error.revision-released".to_owned(),
        ErrorCode::SourceCapacity => "error.source-capacity".to_owned(),
        ErrorCode::FrameCapacity => "error.frame-capacity".to_owned(),
        ErrorCode::ObservationCapacity => "error.observation-capacity".to_owned(),
        ErrorCode::IdExhausted => "error.id-exhausted".to_owned(),
    }
}

fn result_coverage_key(result: &ResultDto) -> &'static str {
    match result {
        ResultDto::Snapshot { .. } => "result.snapshot",
        ResultDto::Replaced { .. } => "result.replaced",
        ResultDto::Disposed { .. } => "result.disposed",
        ResultDto::Changed { .. } => "result.changed",
        ResultDto::Output { .. } => "result.output",
    }
}

fn collect_accepted_coverage(response: &AcceptedResponse, coverage: &mut BTreeSet<String>) {
    coverage.insert(format!("command.{}", response.operation.name()));
    coverage.insert(result_coverage_key(&response.result).to_owned());
    match &response.result {
        ResultDto::Snapshot { snapshot } => collect_snapshot_coverage(snapshot, coverage),
        ResultDto::Replaced { snapshot, .. } => collect_snapshot_coverage(snapshot, coverage),
        ResultDto::Disposed { .. } => {}
        ResultDto::Changed { snapshot, .. } => collect_snapshot_coverage(snapshot, coverage),
        ResultDto::Output {
            output, snapshot, ..
        } => {
            collect_output_coverage(output, coverage);
            collect_snapshot_coverage(snapshot, coverage);
        }
    }
}

fn collect_snapshot_coverage(snapshot: &SnapshotDto, coverage: &mut BTreeSet<String>) {
    for output in &snapshot.outputs {
        collect_output_coverage(output, coverage);
    }
}

fn collect_output_coverage(output: &OutputDto, coverage: &mut BTreeSet<String>) {
    collect_declaration_coverage(&output.declaration, coverage);
}

fn collect_scene_reference_coverage(
    reference: &SceneReferenceDto,
    coverage: &mut BTreeSet<String>,
) {
    let BindingDto::Deferred = reference.binding;
    coverage.insert("binding.deferred".to_owned());
}

fn collect_route_reference_coverage(
    reference: &RouteReferenceDto,
    coverage: &mut BTreeSet<String>,
) {
    let BindingDto::Deferred = reference.binding;
    coverage.insert("binding.deferred".to_owned());
}

fn collect_contact_coverage(contact: &ContactDto, coverage: &mut BTreeSet<String>) {
    match contact {
        ContactDto::OffWall => {
            coverage.insert("contact.off-wall".to_owned());
        }
        ContactDto::Hold { .. } => {
            coverage.insert("contact.hold".to_owned());
        }
    }
}

fn collect_declaration_coverage(declaration: &DeclarationDto, coverage: &mut BTreeSet<String>) {
    match declaration {
        DeclarationDto::Evidence { sources, .. } => {
            coverage.insert("declaration.evidence".to_owned());
            for source in sources {
                match source.kind {
                    SourceKindDto::RecordedVideo => {
                        coverage.insert("source.recorded-video".to_owned());
                    }
                    SourceKindDto::Synthetic => {
                        coverage.insert("source.synthetic".to_owned());
                    }
                }
            }
        }
        DeclarationDto::Orientation(orientation) => {
            coverage.insert("declaration.orientation".to_owned());
            match orientation {
                OrientationDto::Unknown => {
                    coverage.insert("orientation.unknown".to_owned());
                }
                OrientationDto::Declared { scene, origin, .. } => {
                    coverage.insert("orientation.declared".to_owned());
                    collect_scene_reference_coverage(scene, coverage);
                    let OriginDto::UserDeclared = origin;
                    coverage.insert("origin.user-declared".to_owned());
                }
            }
        }
        DeclarationDto::Gravity(gravity) => {
            coverage.insert("declaration.gravity".to_owned());
            match gravity {
                GravityDto::Unknown => {
                    coverage.insert("gravity.unknown".to_owned());
                }
                GravityDto::Declared { scene, origin, .. } => {
                    coverage.insert("gravity.declared".to_owned());
                    collect_scene_reference_coverage(scene, coverage);
                    let OriginDto::UserDeclared = origin;
                    coverage.insert("origin.user-declared".to_owned());
                }
            }
        }
        DeclarationDto::NominalScale(scale) => {
            coverage.insert("declaration.nominal-scale".to_owned());
            match scale {
                NominalScaleDto::Undeclared => {
                    coverage.insert("scale.undeclared".to_owned());
                }
                NominalScaleDto::Declared { scene, .. } => {
                    coverage.insert("scale.declared".to_owned());
                    collect_scene_reference_coverage(scene, coverage);
                }
            }
        }
        DeclarationDto::BodyProfile(profile) => {
            coverage.insert("declaration.body-profile".to_owned());
            match profile {
                BodyProfileDto::Undeclared => {
                    coverage.insert("body.undeclared".to_owned());
                }
                BodyProfileDto::Declared { scene, .. } => {
                    coverage.insert("body.declared".to_owned());
                    collect_scene_reference_coverage(scene, coverage);
                }
            }
        }
        DeclarationDto::RouteBoundaries(boundaries) => {
            coverage.insert("declaration.route-boundaries".to_owned());
            if let Some(route) = &boundaries.route {
                collect_route_reference_coverage(route, coverage);
            }
            match &boundaries.start {
                StartDto::Unresolved => {
                    coverage.insert("start.unresolved".to_owned());
                }
                StartDto::Declared { limbs } => {
                    coverage.insert("start.declared".to_owned());
                    for contacts in [
                        &limbs.left_hand,
                        &limbs.right_hand,
                        &limbs.left_foot,
                        &limbs.right_foot,
                    ] {
                        for contact in contacts {
                            collect_contact_coverage(contact, coverage);
                        }
                    }
                }
            }
            match &boundaries.goal {
                GoalDto::Unresolved => {
                    coverage.insert("goal.unresolved".to_owned());
                }
                GoalDto::TopOut => {
                    coverage.insert("goal.top-out".to_owned());
                }
                GoalDto::RequiredSupports { limbs } => {
                    coverage.insert("goal.required-supports".to_owned());
                    for contacts in [
                        &limbs.left_hand,
                        &limbs.right_hand,
                        &limbs.left_foot,
                        &limbs.right_foot,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        for contact in contacts {
                            collect_contact_coverage(contact, coverage);
                        }
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct ScriptState {
    session_id: Option<String>,
    revision: Option<String>,
    snapshot: Option<SnapshotDto>,
}

impl ScriptState {
    fn sid(&self) -> String {
        self.session_id.clone().expect("script has active session")
    }

    fn rev(&self) -> String {
        self.revision
            .clone()
            .expect("script has active session revision")
    }

    fn output_revision(&self, kind: DeclarationKindDto) -> RevisionIdDto {
        let snapshot = self.snapshot.as_ref().expect("script has snapshot");
        snapshot
            .outputs
            .iter()
            .find(|output| output.revision.kind == kind)
            .map(|output| output.revision.clone())
            .expect("snapshot has declaration kind")
    }
}

struct Harness {
    handler: ProtocolHandler,
    next_request_id: u64,
    state: ScriptState,
    capture_steps: bool,
    steps: Vec<(String, String)>,
    last_request_text: Option<String>,
}

impl Harness {
    fn new(capture_steps: bool) -> Self {
        Self {
            handler: ProtocolHandler::new(),
            next_request_id: 1,
            state: ScriptState::default(),
            capture_steps,
            steps: Vec::new(),
            last_request_text: None,
        }
    }

    fn next_request_id(&mut self) -> RequestId {
        let id = RequestId::new(self.next_request_id).expect("request ID in range");
        self.next_request_id += 1;
        id
    }

    fn dispatch_text(&mut self, text: &str) -> Result<String, ProtocolError> {
        self.last_request_text = Some(text.to_owned());
        let response = self.handler.handle(text)?;
        if self.capture_steps {
            self.steps.push((text.to_owned(), response.clone()));
        }
        Ok(response)
    }

    fn send_with(&mut self, build: impl FnOnce(&ScriptState) -> CommandDto) -> String {
        let request_id = self.next_request_id();
        let command = build(&self.state);
        let request = OperationRequest::new(request_id, command);
        let text = serde_json::to_string(&request).expect("request serializes");
        let response = self
            .dispatch_text(&text)
            .expect("identified request response");
        self.update_state(&response);
        response
    }

    fn expect_accepted(&mut self, build: impl FnOnce(&ScriptState) -> CommandDto) -> String {
        let response = self.send_with(build);
        let parsed: AcceptedResponse = serde_json::from_str(&response).expect("accepted JSON");
        assert_eq!(parsed.response_type, AcceptedType::Accepted);
        response
    }

    fn update_state(&mut self, response_text: &str) {
        let Ok(value) = serde_json::from_str::<Value>(response_text) else {
            return;
        };
        if value.get("type").and_then(Value::as_str) != Some("accepted") {
            return;
        }
        let Ok(parsed) = serde_json::from_str::<AcceptedResponse>(response_text) else {
            return;
        };
        self.state.session_id = Some(parsed.session_id.clone());
        self.state.revision = Some(parsed.session_revision.clone());
        match parsed.result {
            ResultDto::Snapshot { snapshot }
            | ResultDto::Replaced { snapshot, .. }
            | ResultDto::Changed { snapshot, .. }
            | ResultDto::Output { snapshot, .. } => {
                self.state.snapshot = Some(snapshot);
            }
            ResultDto::Disposed { .. } => {
                self.state.session_id = None;
                self.state.revision = None;
                self.state.snapshot = None;
            }
        }
    }
}

fn create_request(id: RequestId, command: CommandDto) -> OperationRequest {
    OperationRequest::new(id, command)
}

fn sample_command(operation: Operation) -> CommandDto {
    match operation {
        Operation::Create => CommandDto::Create,
        Operation::Replace => CommandDto::Replace {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
        },
        Operation::Dispose => CommandDto::Dispose {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
        },
        Operation::GetCurrent => CommandDto::GetCurrent {
            session_id: "1".to_owned(),
        },
        Operation::GetOutput => CommandDto::GetOutput {
            session_id: "1".to_owned(),
            revision: RevisionIdDto {
                session_id: "1".to_owned(),
                kind: DeclarationKindDto::Evidence,
                number: "1".to_owned(),
            },
        },
        Operation::DeclareSource => CommandDto::DeclareSource {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: DeclareSourceInputDto {
                kind: SourceKindDto::Synthetic,
                name: "source".to_owned(),
            },
        },
        Operation::RemoveSource => CommandDto::RemoveSource {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RemoveSourceInputDto {
                source_id: "1".to_owned(),
            },
        },
        Operation::DeclareFrame => CommandDto::DeclareFrame {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: DeclareFrameInputDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
                timestamp_microseconds: "0".to_owned(),
                width: 4,
                height: 3,
            },
        },
        Operation::RemoveFrame => CommandDto::RemoveFrame {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RemoveFrameInputDto {
                frame_id: FrameIdDto {
                    source_id: "1".to_owned(),
                    source_sequence: "1".to_owned(),
                },
            },
        },
        Operation::DeclareObservation => CommandDto::DeclareObservation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: DeclareObservationInputDto {
                frame_id: FrameIdDto {
                    source_id: "1".to_owned(),
                    source_sequence: "1".to_owned(),
                },
                region: RegionDto {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            },
        },
        Operation::RemoveObservation => CommandDto::RemoveObservation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RemoveObservationInputDto {
                observation_id: "1".to_owned(),
            },
        },
        Operation::SetOrientation => CommandDto::SetOrientation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: OrientationDto::Unknown,
        },
        Operation::SetGravity => CommandDto::SetGravity {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: GravityDto::Unknown,
        },
        Operation::SetNominalScale => CommandDto::SetNominalScale {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: NominalScaleDto::Undeclared,
        },
        Operation::SetBodyProfile => CommandDto::SetBodyProfile {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: BodyProfileDto::Undeclared,
        },
        Operation::SetRouteBoundaries => CommandDto::SetRouteBoundaries {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RouteBoundariesDto {
                route: None,
                start: StartDto::Unresolved,
                goal: GoalDto::Unresolved,
            },
        },
    }
}

fn scene_reference() -> SceneReferenceDto {
    SceneReferenceDto {
        binding: BindingDto::Deferred,
        scene_id: "scene-1".to_owned(),
        revision: "rev-1".to_owned(),
    }
}

fn route_reference() -> RouteReferenceDto {
    RouteReferenceDto {
        binding: BindingDto::Deferred,
        route_id: "route-1".to_owned(),
        revision: "rev-1".to_owned(),
    }
}

fn orientation_declared() -> OrientationDto {
    OrientationDto::Declared {
        scene: scene_reference(),
        up: [0.0, 1.0, 0.0],
        forward: [0.0, 0.0, 1.0],
        origin: OriginDto::UserDeclared,
    }
}

fn gravity_declared() -> GravityDto {
    GravityDto::Declared {
        scene: scene_reference(),
        down: [0.0, -1.0, 0.0],
        origin: OriginDto::UserDeclared,
    }
}

fn scale_declared() -> NominalScaleDto {
    NominalScaleDto::Declared {
        scene: scene_reference(),
        scene_units_per_nominal_unit: 0.25,
    }
}

fn body_declared() -> BodyProfileDto {
    BodyProfileDto::Declared {
        scene: scene_reference(),
        shoulder_width: 0.4,
        hip_width: 0.3,
        torso_length: 0.55,
        arm_reach: 0.7,
        leg_reach: 0.9,
        center_of_mass_above_hip: 0.12,
    }
}

fn start_declared() -> StartDto {
    StartDto::Declared {
        limbs: StartLimbsDto {
            left_hand: vec![ContactDto::Hold {
                hold_id: "hold-1".to_owned(),
            }],
            right_hand: vec![ContactDto::OffWall],
            left_foot: vec![ContactDto::Hold {
                hold_id: "hold-2".to_owned(),
            }],
            right_foot: vec![
                ContactDto::Hold {
                    hold_id: "hold-3".to_owned(),
                },
                ContactDto::OffWall,
            ],
        },
    }
}

fn build_positive_requests(store: &mut VectorStore) {
    for operation in all_operations() {
        let request = create_request(RequestId::first(), sample_command(operation));
        store.add_positive_request(&format!("request-{}", operation.name()), &request);
    }

    let max_decimal_request = create_request(
        RequestId::new(MAX_REQUEST_ID).expect("max request ID"),
        CommandDto::GetCurrent {
            session_id: MAX_U64.to_string(),
        },
    );
    store.add_positive_request("request-max-request-id-and-session", &max_decimal_request);

    let max_frame_request = create_request(
        RequestId::first(),
        CommandDto::DeclareFrame {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: DeclareFrameInputDto {
                source_id: MAX_U64.to_string(),
                source_sequence: MAX_U64.to_string(),
                timestamp_microseconds: i64::MIN.to_string(),
                width: u32::MAX,
                height: u32::MAX,
            },
        },
    );
    store.add_positive_request("request-max-frame-decimals", &max_frame_request);

    let max_timestamp_request = create_request(
        RequestId::first(),
        CommandDto::DeclareFrame {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: DeclareFrameInputDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
                timestamp_microseconds: i64::MAX.to_string(),
                width: 1,
                height: 1,
            },
        },
    );
    store.add_positive_request("request-max-timestamp", &max_timestamp_request);

    let planning_requests = vec![
        (
            "request-orientation-unknown",
            CommandDto::SetOrientation {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: OrientationDto::Unknown,
            },
        ),
        (
            "request-orientation-declared",
            CommandDto::SetOrientation {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: orientation_declared(),
            },
        ),
        (
            "request-gravity-unknown",
            CommandDto::SetGravity {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: GravityDto::Unknown,
            },
        ),
        (
            "request-gravity-declared",
            CommandDto::SetGravity {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: gravity_declared(),
            },
        ),
        (
            "request-scale-undeclared",
            CommandDto::SetNominalScale {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: NominalScaleDto::Undeclared,
            },
        ),
        (
            "request-scale-declared",
            CommandDto::SetNominalScale {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: scale_declared(),
            },
        ),
        (
            "request-body-undeclared",
            CommandDto::SetBodyProfile {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: BodyProfileDto::Undeclared,
            },
        ),
        (
            "request-body-declared",
            CommandDto::SetBodyProfile {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: body_declared(),
            },
        ),
        (
            "request-route-empty-boundaries",
            CommandDto::SetRouteBoundaries {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: RouteBoundariesDto {
                    route: None,
                    start: StartDto::Unresolved,
                    goal: GoalDto::Unresolved,
                },
            },
        ),
        (
            "request-route-start-declared",
            CommandDto::SetRouteBoundaries {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: RouteBoundariesDto {
                    route: Some(route_reference()),
                    start: start_declared(),
                    goal: GoalDto::Unresolved,
                },
            },
        ),
        (
            "request-route-goal-top-out",
            CommandDto::SetRouteBoundaries {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: RouteBoundariesDto {
                    route: Some(route_reference()),
                    start: StartDto::Unresolved,
                    goal: GoalDto::TopOut,
                },
            },
        ),
        (
            "request-route-goal-required-supports",
            CommandDto::SetRouteBoundaries {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: RouteBoundariesDto {
                    route: Some(route_reference()),
                    start: StartDto::Unresolved,
                    goal: GoalDto::RequiredSupports {
                        limbs: GoalLimbsDto {
                            left_hand: Some(vec![ContactDto::Hold {
                                hold_id: "hold-1".to_owned(),
                            }]),
                            right_hand: None,
                            left_foot: Some(vec![ContactDto::OffWall]),
                            right_foot: None,
                        },
                    },
                },
            },
        ),
        (
            "request-source-recorded-video",
            CommandDto::DeclareSource {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: DeclareSourceInputDto {
                    kind: SourceKindDto::RecordedVideo,
                    name: "recorded".to_owned(),
                },
            },
        ),
    ];
    for (id, command) in planning_requests {
        let request = create_request(RequestId::first(), command);
        store.add_positive_request(id, &request);
    }

    let latest_scene_request = create_request(
        RequestId::first(),
        CommandDto::SetOrientation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: OrientationDto::Declared {
                scene: SceneReferenceDto {
                    binding: BindingDto::Deferred,
                    scene_id: "latest".to_owned(),
                    revision: "rev-scene".to_owned(),
                },
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                origin: OriginDto::UserDeclared,
            },
        },
    );
    store.add_positive_request("request-orientation-scene-id-latest", &latest_scene_request);
    store.mark("deferred.scene-id-latest");

    let latest_route_request = create_request(
        RequestId::first(),
        CommandDto::SetRouteBoundaries {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RouteBoundariesDto {
                route: Some(RouteReferenceDto {
                    binding: BindingDto::Deferred,
                    route_id: "latest".to_owned(),
                    revision: "rev-route".to_owned(),
                }),
                start: StartDto::Unresolved,
                goal: GoalDto::TopOut,
            },
        },
    );
    store.add_positive_request("request-route-id-latest", &latest_route_request);
    store.mark("deferred.route-id-latest");

    let latest_hold_request = create_request(
        RequestId::first(),
        CommandDto::SetRouteBoundaries {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RouteBoundariesDto {
                route: Some(RouteReferenceDto {
                    binding: BindingDto::Deferred,
                    route_id: "route-1".to_owned(),
                    revision: "rev-route".to_owned(),
                }),
                start: StartDto::Declared {
                    limbs: StartLimbsDto {
                        left_hand: vec![ContactDto::Hold {
                            hold_id: "latest".to_owned(),
                        }],
                        right_hand: vec![ContactDto::OffWall],
                        left_foot: vec![ContactDto::OffWall],
                        right_foot: vec![ContactDto::OffWall],
                    },
                },
                goal: GoalDto::Unresolved,
            },
        },
    );
    store.add_positive_request("request-hold-id-latest", &latest_hold_request);
    store.mark("deferred.hold-id-latest");

    let source_name_requests = [
        (
            "request-source-name-international",
            "international-岩-😀-é".to_owned(),
            "source-name.international",
        ),
        (
            "request-source-name-utf8-256-two-byte",
            "é".repeat(128),
            "source-name.utf8-256-two-byte",
        ),
        (
            "request-source-name-utf8-256-four-byte",
            "😀".repeat(64),
            "source-name.utf8-256-four-byte",
        ),
    ];
    for (id, name, coverage) in source_name_requests {
        let request = create_request(
            RequestId::first(),
            CommandDto::DeclareSource {
                session_id: "1".to_owned(),
                expected_revision: "1".to_owned(),
                input: DeclareSourceInputDto {
                    kind: SourceKindDto::Synthetic,
                    name,
                },
            },
        );
        store.add_positive_request(id, &request);
        store.mark(coverage);
    }
}

fn envelope_json(request_id: Value, command: Value) -> String {
    json!({
        "type": "operation",
        "requestId": request_id,
        "command": command,
    })
    .to_string()
}

fn add_decode_negative(
    store: &mut VectorStore,
    id: &str,
    description: &str,
    text: String,
    expected_fatal: bool,
    expected_code: ErrorCode,
) {
    let mut handler = ProtocolHandler::new();
    let outcome = handler.handle(&text);
    if expected_fatal {
        assert!(
            outcome.is_err(),
            "negative vector {id} expected fatal outcome"
        );
    } else {
        let response = outcome.unwrap_or_else(|_| panic!("negative vector {id} was fatal"));
        let parsed: RejectedResponse =
            serde_json::from_str(&response).unwrap_or_else(|_| panic!("bad rejection {id}"));
        assert_eq!(
            parsed.code, expected_code,
            "negative vector {id} returned wrong error code"
        );
    }
    store.add_negative_request(
        id,
        description,
        "decode",
        &text,
        expected_fatal,
        expected_code.name(),
    );
}

fn build_negative_decode_requests(store: &mut VectorStore) {
    let fatal = true;
    let invalid_request = ErrorCode::InvalidRequest;
    let invalid_session = ErrorCode::InvalidSessionId;
    let invalid_value = ErrorCode::InvalidValue;

    add_decode_negative(
        store,
        "negative-malformed-json",
        "Malformed JSON envelope",
        "{".to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-array-envelope",
        "Non-object JSON envelope",
        "[]".to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-string-envelope",
        "String JSON envelope",
        "\"text\"".to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-missing-type",
        "Missing envelope type",
        json!({"requestId": 1, "command": {"operation": "create"}}).to_string(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-wrong-type",
        "Wrong envelope type tag",
        json!({"type": "create", "requestId": 1, "command": {"operation": "create"}}).to_string(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-type-number",
        "Non-string envelope type",
        json!({"type": 1, "requestId": 1, "command": {"operation": "create"}}).to_string(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-missing-request-id",
        "Missing request ID",
        json!({"type": "operation", "command": {"operation": "create"}}).to_string(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-zero",
        "Zero request ID",
        envelope_json(json!(0), json!({"operation": "create"})),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-negative",
        "Negative request ID",
        envelope_json(json!(-1), json!({"operation": "create"})),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-fraction",
        "Fractional request ID",
        envelope_json(json!(1.5), json!({"operation": "create"})),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-string",
        "String request ID",
        envelope_json(json!("1"), json!({"operation": "create"})),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-null",
        "Null request ID",
        envelope_json(Value::Null, json!({"operation": "create"})),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-high",
        "Request ID above safe range",
        envelope_json(
            json!(9_007_199_254_740_992_u64),
            json!({"operation": "create"}),
        ),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-integral-decimal",
        "Integral decimal display request ID",
        r#"{"type":"operation","requestId":1.0,"command":{"operation":"create"}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-request-id-exponent",
        "Exponent display request ID",
        r#"{"type":"operation","requestId":1e0,"command":{"operation":"create"}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-scale-out-of-range-positive",
        "Out-of-range positive nominal scale literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"set-nominal-scale","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"sceneUnitsPerNominalUnit":1e400}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-scale-out-of-range-negative",
        "Out-of-range negative nominal scale literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"set-nominal-scale","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"sceneUnitsPerNominalUnit":-1e400}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-out-of-range",
        "Out-of-range orientation vector component literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"set-orientation","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"up":[0,1e400,0],"forward":[0,0,1],"origin":"user-declared"}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-gravity-out-of-range",
        "Out-of-range gravity vector component literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"set-gravity","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"down":[0,-1e400,0],"origin":"user-declared"}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-body-out-of-range",
        "Out-of-range body profile literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"set-body-profile","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"shoulderWidth":1e400,"hipWidth":0.3,"torsoLength":0.5,"armReach":0.7,"legReach":0.9,"centerOfMassAboveHip":0.1}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-frame-width-out-of-range-literal",
        "Out-of-range frame width literal",
        r#"{"type":"operation","requestId":1,"command":{"operation":"declare-frame","sessionId":"1","expectedRevision":"1","input":{"sourceId":"1","sourceSequence":"1","timestampMicroseconds":"0","width":1e400,"height":1}}}"#.to_owned(),
        fatal,
        invalid_request,
    );
    let identified = |command: Value| envelope_json(json!(1), command);

    add_decode_negative(store, "negative-envelope-extra", "Extra envelope field", json!({"type": "operation", "requestId": 1, "extra": true, "command": {"operation": "create"}}).to_string(), false, invalid_request);
    add_decode_negative(
        store,
        "negative-envelope-missing-command",
        "Missing command",
        json!({"type": "operation", "requestId": 1}).to_string(),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-command-null",
        "Null command",
        identified(Value::Null),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-command-array",
        "Array command",
        identified(json!([])),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-operation-unknown",
        "Unknown operation name",
        identified(json!({"operation": "unknown"})),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-operation-type",
        "Non-string operation name",
        identified(json!({"operation": 1})),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-create-extra",
        "Create command with extra field",
        identified(json!({"operation": "create", "extra": 1})),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-replace-missing-session",
        "Missing sessionId",
        identified(json!({"operation": "replace", "expectedRevision": "1"})),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-replace-session-null",
        "Null sessionId",
        identified(json!({"operation": "replace", "sessionId": null, "expectedRevision": "1"})),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-replace-session-zero",
        "Zero sessionId",
        identified(json!({"operation": "replace", "sessionId": "0", "expectedRevision": "1"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-leading-zero",
        "Leading zero sessionId",
        identified(json!({"operation": "get-current", "sessionId": "01"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-negative",
        "Negative sessionId",
        identified(json!({"operation": "get-current", "sessionId": "-1"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-plus",
        "Plus sign sessionId",
        identified(json!({"operation": "get-current", "sessionId": "+1"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-decimal",
        "Decimal point sessionId",
        identified(json!({"operation": "get-current", "sessionId": "1.0"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-exponent",
        "Exponent sessionId",
        identified(json!({"operation": "get-current", "sessionId": "1e3"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-space",
        "Whitespace sessionId",
        identified(json!({"operation": "get-current", "sessionId": " 1"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-session-overflow",
        "Out-of-range sessionId",
        identified(json!({"operation": "get-current", "sessionId": "18446744073709551616"})),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-revision-session",
        "Invalid revision sessionId",
        identified(
            json!({"operation": "get-output", "sessionId": "1", "revision": {"sessionId": "01", "kind": "evidence", "number": "1"}}),
        ),
        false,
        invalid_session,
    );
    add_decode_negative(
        store,
        "negative-expected-zero",
        "Zero expectedRevision",
        identified(json!({"operation": "dispose", "sessionId": "1", "expectedRevision": "0"})),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-expected-leading-zero",
        "Leading zero expectedRevision",
        identified(json!({"operation": "dispose", "sessionId": "1", "expectedRevision": "01"})),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-expected-plus",
        "Plus sign expectedRevision",
        identified(json!({"operation": "dispose", "sessionId": "1", "expectedRevision": "+1"})),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-expected-exponent",
        "Exponent expectedRevision",
        identified(json!({"operation": "dispose", "sessionId": "1", "expectedRevision": "1e3"})),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-expected-overflow",
        "Out-of-range expectedRevision",
        identified(
            json!({"operation": "dispose", "sessionId": "1", "expectedRevision": "18446744073709551616"}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-revision-kind",
        "Invalid revision kind tag",
        identified(
            json!({"operation": "get-output", "sessionId": "1", "revision": {"sessionId": "1", "kind": "bad", "number": "1"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-revision-number-zero",
        "Zero revision number",
        identified(
            json!({"operation": "get-output", "sessionId": "1", "revision": {"sessionId": "1", "kind": "evidence", "number": "0"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-source-kind-tag",
        "Invalid source kind tag",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "video", "name": "source"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-source-name-empty",
        "Empty source name",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": ""}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-source-name-long",
        "Source name over 256 bytes",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": "a".repeat(257)}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-source-name-utf8-257-two-byte",
        "Source name one byte over 256 with multibyte text",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": format!("{}a", "é".repeat(128))}}),
        ),
        false,
        invalid_value,
    );
    store.mark("source-name.utf8-257-two-byte");
    add_decode_negative(
        store,
        "negative-source-name-utf8-257-four-byte",
        "Source name one byte over 256 with four-byte text",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": format!("{}a", "😀".repeat(64))}}),
        ),
        false,
        invalid_value,
    );
    store.mark("source-name.utf8-257-four-byte");
    add_decode_negative(
        store,
        "negative-source-name-lone-high-surrogate",
        "Unpaired high surrogate source name escape",
        r#"{"type":"operation","requestId":1,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"\ud800"}}}"#.to_owned(),
        true,
        invalid_request,
    );
    store.mark("source-name.lone-high-surrogate");
    add_decode_negative(
        store,
        "negative-source-name-lone-low-surrogate",
        "Unpaired low surrogate source name escape",
        r#"{"type":"operation","requestId":1,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"\udc00"}}}"#.to_owned(),
        true,
        invalid_request,
    );
    store.mark("source-name.lone-low-surrogate");
    add_decode_negative(
        store,
        "negative-source-missing-name",
        "Missing source name",
        identified(
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-remove-source-id",
        "Invalid sourceId decimal",
        identified(
            json!({"operation": "remove-source", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "01"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-sequence-zero",
        "Zero sourceSequence",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "0", "timestampMicroseconds": "0", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-sequence-overflow",
        "Out-of-range sourceSequence",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "18446744073709551616", "timestampMicroseconds": "0", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-timestamp-negative-zero",
        "Negative zero timestamp",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "-0", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-timestamp-plus",
        "Plus sign timestamp",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "+1", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-timestamp-exponent",
        "Exponent timestamp",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "1e3", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-timestamp-underflow",
        "Timestamp below i64",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "-9223372036854775809", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-timestamp-overflow",
        "Timestamp above i64",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "9223372036854775808", "width": 1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-width-zero",
        "Zero frame width",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": 0, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-width-fraction",
        "Fractional frame width",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": 1.5, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-width-negative",
        "Negative frame width",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": -1, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-width-overflow",
        "Out-of-range frame width",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": 4294967296_u64, "height": 1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-width-string",
        "String frame width",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": "1", "height": 1}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-frame-height-zero",
        "Zero frame height",
        identified(
            json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": 1, "height": 0}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-frame-id-missing",
        "Missing frame sourceSequence",
        identified(
            json!({"operation": "remove-frame", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1"}}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-region-width-zero",
        "Zero region width",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0, "y": 0, "width": 0, "height": 1}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-height-zero",
        "Zero region height",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0, "y": 0, "width": 1, "height": 0}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-x-negative",
        "Negative region x",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": -1, "y": 0, "width": 1, "height": 1}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-fraction",
        "Fractional region x",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0.5, "y": 0, "width": 1, "height": 1}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-overflow",
        "Region checked addition overflow",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 4294967295_u64, "y": 0, "width": 1, "height": 1}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-out-of-u32",
        "Region component above u32",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 4294967296_u64, "y": 0, "width": 1, "height": 1}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-region-missing",
        "Missing region field",
        identified(
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "1", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0, "y": 0, "width": 1}}}),
        ),
        false,
        invalid_request,
    );

    let scene = json!({"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"});
    add_decode_negative(
        store,
        "negative-scene-id-digit",
        "Scene ID starting with a digit",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": {"binding": "deferred", "sceneId": "1scene", "revision": "rev-1"}, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-scene-revision-latest",
        "Latest alias revision is not accepted",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "latest"}, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    store.mark("deferred.scene-revision-latest");
    add_decode_negative(
        store,
        "negative-scene-binding",
        "Wrong scene binding tag",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": {"binding": "live", "sceneId": "scene-1", "revision": "rev-1"}, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-origin",
        "Wrong origin tag",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "estimated"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-unknown-extra",
        "Unknown orientation with extra field",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "unknown", "up": [0, 1, 0]}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-status",
        "Wrong orientation status tag",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "undeclared"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-vector-length",
        "Orientation vector with two components",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, 1], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-vector-type",
        "Orientation vector component string",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, "1", 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-orientation-zero-vector",
        "Zero orientation vector",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, 0, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-orientation-nonunit",
        "Non-unit orientation vector",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, 2, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-orientation-nonorthogonal",
        "Non-orthogonal orientation axes",
        identified(
            json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "up": [0, 1, 0], "forward": [0, 1, 0], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-gravity-nonunit",
        "Non-unit gravity vector",
        identified(
            json!({"operation": "set-gravity", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "down": [0, -2, 0], "origin": "user-declared"}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-scale-zero",
        "Zero nominal scale",
        identified(
            json!({"operation": "set-nominal-scale", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "sceneUnitsPerNominalUnit": 0}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-scale-negative",
        "Negative nominal scale",
        identified(
            json!({"operation": "set-nominal-scale", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "sceneUnitsPerNominalUnit": -1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-scale-status",
        "Wrong scale status tag",
        identified(
            json!({"operation": "set-nominal-scale", "sessionId": "1", "expectedRevision": "1", "input": {"status": "unknown"}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-body-zero",
        "Zero body dimension",
        identified(
            json!({"operation": "set-body-profile", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "shoulderWidth": 0, "hipWidth": 0.3, "torsoLength": 0.5, "armReach": 0.7, "legReach": 0.9, "centerOfMassAboveHip": 0.1}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-body-missing",
        "Missing body field",
        identified(
            json!({"operation": "set-body-profile", "sessionId": "1", "expectedRevision": "1", "input": {"status": "declared", "scene": scene, "shoulderWidth": 0.4, "hipWidth": 0.3, "torsoLength": 0.5, "armReach": 0.7, "legReach": 0.9}}),
        ),
        false,
        invalid_request,
    );

    let route = json!({"binding": "deferred", "routeId": "route-1", "revision": "rev-1"});
    let unresolved_start = json!({"status": "unresolved"});
    let unresolved_goal = json!({"status": "unresolved"});
    add_decode_negative(
        store,
        "negative-route-revision-latest",
        "Latest route alias revision is not accepted",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": {"binding": "deferred", "routeId": "route-1", "revision": "latest"}, "start": unresolved_start, "goal": unresolved_goal}}),
        ),
        false,
        invalid_value,
    );
    store.mark("deferred.route-revision-latest");
    add_decode_negative(
        store,
        "negative-route-start-without-route",
        "Declared start without route",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": null, "start": {"status": "declared", "limbs": {"leftHand": [{"kind": "off-wall"}], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}}, "goal": unresolved_goal}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-route-goal-without-route",
        "Top-out goal without route",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": null, "start": unresolved_start, "goal": {"status": "top-out"}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-start-empty-limb",
        "Empty start contact set",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": {"status": "declared", "limbs": {"leftHand": [], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}}, "goal": unresolved_goal}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-start-duplicate-contact",
        "Duplicate start contact",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": {"status": "declared", "limbs": {"leftHand": [{"kind": "off-wall"}, {"kind": "off-wall"}], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}}, "goal": unresolved_goal}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-goal-all-null",
        "Required-supports goal with all limbs null",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": unresolved_start, "goal": {"status": "required-supports", "limbs": {"leftHand": null, "rightHand": null, "leftFoot": null, "rightFoot": null}}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-goal-empty-limb",
        "Required-supports goal with empty limb set",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": unresolved_start, "goal": {"status": "required-supports", "limbs": {"leftHand": [], "rightHand": null, "leftFoot": null, "rightFoot": null}}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-goal-duplicate-contact",
        "Required-supports goal with duplicate contact",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": unresolved_start, "goal": {"status": "required-supports", "limbs": {"leftHand": [{"kind": "hold", "holdId": "hold-1"}, {"kind": "hold", "holdId": "hold-1"}], "rightHand": null, "leftFoot": null, "rightFoot": null}}}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-contact-kind",
        "Invalid contact kind tag",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": {"status": "declared", "limbs": {"leftHand": [{"kind": "volume"}], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}}, "goal": unresolved_goal}}),
        ),
        false,
        invalid_request,
    );
    add_decode_negative(
        store,
        "negative-contact-hold-id",
        "Invalid hold ID syntax",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": {"status": "declared", "limbs": {"leftHand": [{"kind": "hold", "holdId": "9hold"}], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}}, "goal": unresolved_goal}}),
        ),
        false,
        invalid_value,
    );
    add_decode_negative(
        store,
        "negative-route-status",
        "Wrong goal status tag",
        identified(
            json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "1", "input": {"route": route, "start": unresolved_start, "goal": {"status": "beta"}}}),
        ),
        false,
        invalid_request,
    );
}

fn build_browser_script(store: &mut VectorStore) {
    let mut harness = Harness::new(true);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::GetCurrent {
        session_id: state.sid(),
    });
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "synthetic-wall".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::RecordedVideo,
            name: "recorded-wall".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: i64::MIN.to_string(),
            width: 4,
            height: 3,
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "3".to_owned(),
            timestamp_microseconds: i64::MAX.to_string(),
            width: 4,
            height: 3,
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareObservationInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
            },
            region: RegionDto {
                x: 3,
                y: 2,
                width: 1,
                height: 1,
            },
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareObservationInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "3".to_owned(),
            },
            region: RegionDto {
                x: 1,
                y: 1,
                width: 3,
                height: 2,
            },
        },
    });
    harness.expect_accepted(|state| CommandDto::SetOrientation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: orientation_declared(),
    });
    harness.expect_accepted(|state| CommandDto::SetGravity {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: gravity_declared(),
    });
    harness.expect_accepted(|state| CommandDto::SetNominalScale {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: scale_declared(),
    });
    harness.expect_accepted(|state| CommandDto::SetBodyProfile {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: body_declared(),
    });
    harness.expect_accepted(|state| CommandDto::SetRouteBoundaries {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RouteBoundariesDto {
            route: Some(route_reference()),
            start: start_declared(),
            goal: GoalDto::TopOut,
        },
    });
    harness.expect_accepted(|state| CommandDto::SetRouteBoundaries {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RouteBoundariesDto {
            route: Some(route_reference()),
            start: StartDto::Unresolved,
            goal: GoalDto::RequiredSupports {
                limbs: GoalLimbsDto {
                    left_hand: Some(vec![ContactDto::Hold {
                        hold_id: "hold-1".to_owned(),
                    }]),
                    right_hand: None,
                    left_foot: Some(vec![ContactDto::OffWall]),
                    right_foot: None,
                },
            },
        },
    });
    harness.expect_accepted(|state| CommandDto::SetRouteBoundaries {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RouteBoundariesDto {
            route: Some(route_reference()),
            start: StartDto::Unresolved,
            goal: GoalDto::Unresolved,
        },
    });
    harness.expect_accepted(|state| CommandDto::SetRouteBoundaries {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RouteBoundariesDto {
            route: None,
            start: StartDto::Unresolved,
            goal: GoalDto::Unresolved,
        },
    });
    harness.expect_accepted(|state| CommandDto::GetOutput {
        session_id: state.sid(),
        revision: state.output_revision(DeclarationKindDto::Orientation),
    });
    harness.expect_accepted(|state| CommandDto::GetCurrent {
        session_id: state.sid(),
    });
    harness.expect_accepted(|state| CommandDto::Replace {
        session_id: state.sid(),
        expected_revision: state.rev(),
    });
    harness.expect_accepted(|state| CommandDto::Dispose {
        session_id: state.sid(),
        expected_revision: state.rev(),
    });

    let steps: Vec<Value> = harness
        .steps
        .iter()
        .enumerate()
        .map(|(index, (request_text, response_text))| {
            let id = format!("browser-transport-{:02}", index + 1);
            store.add_response(&id, response_text);
            json!({
                "id": id,
                "requestText": request_text,
                "responseText": response_text,
            })
        })
        .collect();
    store.scripts.push(json!({
        "name": "browser-transport",
        "steps": steps,
    }));
}

fn build_deferred_latest_script(store: &mut VectorStore) {
    let mut harness = Harness::new(true);
    let create_id = harness.next_request_id();
    let create_text = serde_json::to_string(&OperationRequest::new(create_id, CommandDto::Create))
        .expect("create request serializes");
    let create_response = harness
        .dispatch_text(&create_text)
        .expect("create accepted");
    harness.update_state(&create_response);

    let invalid_scene = OperationRequest::new(
        harness.next_request_id(),
        CommandDto::SetOrientation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: OrientationDto::Declared {
                scene: SceneReferenceDto {
                    binding: BindingDto::Deferred,
                    scene_id: "scene-1".to_owned(),
                    revision: "latest".to_owned(),
                },
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                origin: OriginDto::UserDeclared,
            },
        },
    );
    let invalid_scene_text = serde_json::to_string(&invalid_scene).expect("request serializes");
    let invalid_scene_response = harness
        .dispatch_text(&invalid_scene_text)
        .expect("scene revision rejection");
    let scene_rejected: RejectedResponse =
        serde_json::from_str(&invalid_scene_response).expect("rejected JSON");
    assert_eq!(scene_rejected.code, ErrorCode::InvalidValue);
    assert_eq!(scene_rejected.operation, Some(Operation::SetOrientation));
    assert_eq!(scene_rejected.session_id.as_deref(), Some("1"));
    assert_eq!(scene_rejected.current_revision.as_deref(), Some("1"));
    let duplicate_scene = harness
        .dispatch_text(&invalid_scene_text)
        .expect("duplicate rejection");
    let duplicate_scene: RejectedResponse =
        serde_json::from_str(&duplicate_scene).expect("rejected JSON");
    assert_eq!(duplicate_scene.code, ErrorCode::DuplicateRequest);
    assert_eq!(duplicate_scene.operation, None);
    let stale_request = OperationRequest::new(
        RequestId::first(),
        CommandDto::GetCurrent {
            session_id: "1".to_owned(),
        },
    );
    let stale_text = serde_json::to_string(&stale_request).expect("request serializes");
    let stale_response = harness.dispatch_text(&stale_text).expect("stale rejection");
    let stale_rejected: RejectedResponse =
        serde_json::from_str(&stale_response).expect("rejected JSON");
    assert_eq!(stale_rejected.code, ErrorCode::StaleRequest);

    let invalid_route = OperationRequest::new(
        harness.next_request_id(),
        CommandDto::SetRouteBoundaries {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: RouteBoundariesDto {
                route: Some(RouteReferenceDto {
                    binding: BindingDto::Deferred,
                    route_id: "route-1".to_owned(),
                    revision: "latest".to_owned(),
                }),
                start: StartDto::Unresolved,
                goal: GoalDto::Unresolved,
            },
        },
    );
    let invalid_route_text = serde_json::to_string(&invalid_route).expect("request serializes");
    let invalid_route_response = harness
        .dispatch_text(&invalid_route_text)
        .expect("route revision rejection");
    let route_rejected: RejectedResponse =
        serde_json::from_str(&invalid_route_response).expect("rejected JSON");
    assert_eq!(route_rejected.code, ErrorCode::InvalidValue);
    assert_eq!(
        route_rejected.operation,
        Some(Operation::SetRouteBoundaries)
    );
    assert_eq!(route_rejected.session_id.as_deref(), Some("1"));
    assert_eq!(route_rejected.current_revision.as_deref(), Some("1"));
    let duplicate_route = harness
        .dispatch_text(&invalid_route_text)
        .expect("duplicate rejection");
    let duplicate_route: RejectedResponse =
        serde_json::from_str(&duplicate_route).expect("rejected JSON");
    assert_eq!(duplicate_route.code, ErrorCode::DuplicateRequest);

    let valid_scene = OperationRequest::new(
        harness.next_request_id(),
        CommandDto::SetOrientation {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: OrientationDto::Declared {
                scene: SceneReferenceDto {
                    binding: BindingDto::Deferred,
                    scene_id: "latest".to_owned(),
                    revision: "rev-scene".to_owned(),
                },
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                origin: OriginDto::UserDeclared,
            },
        },
    );
    let valid_scene_text = serde_json::to_string(&valid_scene).expect("request serializes");
    let valid_scene_response = harness.dispatch_text(&valid_scene_text).expect("accepted");
    harness.update_state(&valid_scene_response);

    let valid_route = OperationRequest::new(
        harness.next_request_id(),
        CommandDto::SetRouteBoundaries {
            session_id: "1".to_owned(),
            expected_revision: "2".to_owned(),
            input: RouteBoundariesDto {
                route: Some(RouteReferenceDto {
                    binding: BindingDto::Deferred,
                    route_id: "latest".to_owned(),
                    revision: "rev-route".to_owned(),
                }),
                start: StartDto::Declared {
                    limbs: StartLimbsDto {
                        left_hand: vec![ContactDto::Hold {
                            hold_id: "latest".to_owned(),
                        }],
                        right_hand: vec![ContactDto::OffWall],
                        left_foot: vec![ContactDto::OffWall],
                        right_foot: vec![ContactDto::OffWall],
                    },
                },
                goal: GoalDto::Unresolved,
            },
        },
    );
    let valid_route_text = serde_json::to_string(&valid_route).expect("request serializes");
    let valid_route_response = harness.dispatch_text(&valid_route_text).expect("accepted");
    harness.update_state(&valid_route_response);
    let _ = harness.send_with(|state| CommandDto::GetCurrent {
        session_id: state.sid(),
    });

    let steps: Vec<Value> = harness
        .steps
        .iter()
        .enumerate()
        .map(|(index, (request_text, response_text))| {
            let id = format!("deferred-latest-{:02}", index + 1);
            store.add_response(&id, response_text);
            json!({
                "id": id,
                "requestText": request_text,
                "responseText": response_text,
            })
        })
        .collect();
    store.scripts.push(json!({
        "name": "deferred-latest",
        "steps": steps,
    }));
}

fn add_rejection_vector(store: &mut VectorStore, id: &str, text: &str, expected: ErrorCode) {
    let parsed: RejectedResponse = serde_json::from_str(text).expect("rejected response parses");
    assert_eq!(
        parsed.code, expected,
        "rejection vector {id} returned unexpected code"
    );
    store.add_response(id, text);
}

fn build_rejection_vectors(store: &mut VectorStore) {
    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|_| CommandDto::Create);
    add_rejection_vector(
        store,
        "rejection-session-exists",
        &response,
        ErrorCode::SessionExists,
    );

    let mut harness = Harness::new(false);
    let response = harness.send_with(|_| CommandDto::GetCurrent {
        session_id: "1".to_owned(),
    });
    add_rejection_vector(
        store,
        "rejection-no-session",
        &response,
        ErrorCode::NoSession,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|_| CommandDto::GetCurrent {
        session_id: "999".to_owned(),
    });
    add_rejection_vector(
        store,
        "rejection-session-mismatch",
        &response,
        ErrorCode::SessionMismatch,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|_| CommandDto::GetCurrent {
        session_id: "0".to_owned(),
    });
    add_rejection_vector(
        store,
        "rejection-invalid-session-id",
        &response,
        ErrorCode::InvalidSessionId,
    );

    let mut harness = Harness::new(false);
    let response = harness.send_with(|_| CommandDto::GetCurrent {
        session_id: "1".to_owned(),
    });
    let _ = response;
    let malformed = envelope_json(json!(2), json!({"operation": "replace", "sessionId": "1"}));
    let response = harness
        .dispatch_text(&malformed)
        .expect("rejected response");
    add_rejection_vector(
        store,
        "rejection-invalid-request",
        &response,
        ErrorCode::InvalidRequest,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|state| CommandDto::SetOrientation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: OrientationDto::Declared {
            scene: scene_reference(),
            up: [0.0, 2.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: OriginDto::UserDeclared,
        },
    });
    add_rejection_vector(
        store,
        "rejection-invalid-value",
        &response,
        ErrorCode::InvalidValue,
    );

    let mut harness = Harness::new(false);
    let _ = harness.send_with(|_| CommandDto::Create);
    let duplicate = OperationRequest::new(RequestId::first(), CommandDto::Create);
    let duplicate_text = serde_json::to_string(&duplicate).expect("request serializes");
    let response = harness
        .dispatch_text(&duplicate_text)
        .expect("rejected response");
    add_rejection_vector(
        store,
        "rejection-duplicate-request",
        &response,
        ErrorCode::DuplicateRequest,
    );

    let mut harness = Harness::new(false);
    let high = OperationRequest::new(RequestId::new(5).expect("request ID"), CommandDto::Create);
    let high_text = serde_json::to_string(&high).expect("request serializes");
    harness
        .dispatch_text(&high_text)
        .expect("accepted response");
    let stale = OperationRequest::new(
        RequestId::new(2).expect("request ID"),
        CommandDto::GetCurrent {
            session_id: "1".to_owned(),
        },
    );
    let stale_text = serde_json::to_string(&stale).expect("request serializes");
    let response = harness
        .dispatch_text(&stale_text)
        .expect("rejected response");
    add_rejection_vector(
        store,
        "rejection-stale-request",
        &response,
        ErrorCode::StaleRequest,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|state| CommandDto::SetOrientation {
        session_id: state.sid(),
        expected_revision: "2".to_owned(),
        input: OrientationDto::Unknown,
    });
    add_rejection_vector(
        store,
        "rejection-stale-revision",
        &response,
        ErrorCode::StaleRevision,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    let response = harness.send_with(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    add_rejection_vector(
        store,
        "rejection-duplicate-frame",
        &response,
        ErrorCode::DuplicateFrame,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "3".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    let response = harness.send_with(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "2".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    add_rejection_vector(
        store,
        "rejection-stale-frame-sequence",
        &response,
        ErrorCode::StaleFrameSequence,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    let response = harness.send_with(|state| CommandDto::RemoveSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveSourceInputDto {
            source_id: "1".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-reference-in-use",
        &response,
        ErrorCode::ReferenceInUse,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    add_rejection_vector(
        store,
        "rejection-unknown-source",
        &response,
        ErrorCode::UnknownSource,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::RemoveSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveSourceInputDto {
            source_id: "1".to_owned(),
        },
    });
    let response = harness.send_with(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    add_rejection_vector(
        store,
        "rejection-released-source",
        &response,
        ErrorCode::ReleasedSource,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    let response = harness.send_with(|state| CommandDto::DeclareObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareObservationInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "2".to_owned(),
            },
            region: RegionDto {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        },
    });
    add_rejection_vector(
        store,
        "rejection-unknown-frame",
        &response,
        ErrorCode::UnknownFrame,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    harness.expect_accepted(|state| CommandDto::RemoveFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveFrameInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
            },
        },
    });
    let response = harness.send_with(|state| CommandDto::RemoveFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveFrameInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
            },
        },
    });
    add_rejection_vector(
        store,
        "rejection-released-frame",
        &response,
        ErrorCode::ReleasedFrame,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|state| CommandDto::RemoveObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveObservationInputDto {
            observation_id: "1".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-unknown-observation",
        &response,
        ErrorCode::UnknownObservation,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareObservationInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
            },
            region: RegionDto {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        },
    });
    harness.expect_accepted(|state| CommandDto::RemoveObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveObservationInputDto {
            observation_id: "1".to_owned(),
        },
    });
    let response = harness.send_with(|state| CommandDto::RemoveObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: RemoveObservationInputDto {
            observation_id: "1".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-released-observation",
        &response,
        ErrorCode::ReleasedObservation,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    let response = harness.send_with(|state| CommandDto::GetOutput {
        session_id: state.sid(),
        revision: RevisionIdDto {
            session_id: state.sid(),
            kind: DeclarationKindDto::Evidence,
            number: "2".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-unknown-revision",
        &response,
        ErrorCode::UnknownRevision,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::SetOrientation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: OrientationDto::Unknown,
    });
    let response = harness.send_with(|state| CommandDto::GetOutput {
        session_id: state.sid(),
        revision: RevisionIdDto {
            session_id: state.sid(),
            kind: DeclarationKindDto::Orientation,
            number: "1".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-revision-released",
        &response,
        ErrorCode::RevisionReleased,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    for index in 1..=8 {
        harness.expect_accepted(|state| CommandDto::DeclareSource {
            session_id: state.sid(),
            expected_revision: state.rev(),
            input: DeclareSourceInputDto {
                kind: SourceKindDto::Synthetic,
                name: format!("source-{index}"),
            },
        });
    }
    let response = harness.send_with(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source-9".to_owned(),
        },
    });
    add_rejection_vector(
        store,
        "rejection-source-capacity",
        &response,
        ErrorCode::SourceCapacity,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    for sequence in 1..=128_u64 {
        harness.expect_accepted(|state| CommandDto::DeclareFrame {
            session_id: state.sid(),
            expected_revision: state.rev(),
            input: DeclareFrameInputDto {
                source_id: "1".to_owned(),
                source_sequence: sequence.to_string(),
                timestamp_microseconds: "0".to_owned(),
                width: 4,
                height: 3,
            },
        });
    }
    let response = harness.send_with(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "129".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    add_rejection_vector(
        store,
        "rejection-frame-capacity",
        &response,
        ErrorCode::FrameCapacity,
    );

    let mut harness = Harness::new(false);
    harness.expect_accepted(|_| CommandDto::Create);
    harness.expect_accepted(|state| CommandDto::DeclareSource {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareSourceInputDto {
            kind: SourceKindDto::Synthetic,
            name: "source".to_owned(),
        },
    });
    harness.expect_accepted(|state| CommandDto::DeclareFrame {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareFrameInputDto {
            source_id: "1".to_owned(),
            source_sequence: "1".to_owned(),
            timestamp_microseconds: "0".to_owned(),
            width: 4,
            height: 3,
        },
    });
    for _ in 0..512 {
        harness.expect_accepted(|state| CommandDto::DeclareObservation {
            session_id: state.sid(),
            expected_revision: state.rev(),
            input: DeclareObservationInputDto {
                frame_id: FrameIdDto {
                    source_id: "1".to_owned(),
                    source_sequence: "1".to_owned(),
                },
                region: RegionDto {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
            },
        });
    }
    let response = harness.send_with(|state| CommandDto::DeclareObservation {
        session_id: state.sid(),
        expected_revision: state.rev(),
        input: DeclareObservationInputDto {
            frame_id: FrameIdDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
            },
            region: RegionDto {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        },
    });
    add_rejection_vector(
        store,
        "rejection-observation-capacity",
        &response,
        ErrorCode::ObservationCapacity,
    );

    let id_exhausted = RejectedResponse {
        response_type: RejectedType::Rejected,
        request_id: RequestId::first(),
        operation: None,
        code: ErrorCode::IdExhausted,
        message: ErrorCode::IdExhausted.message().to_owned(),
        session_id: Some("1".to_owned()),
        current_revision: Some("1".to_owned()),
    };
    store.add_response(
        "rejection-id-exhausted",
        &serde_json::to_string(&id_exhausted).expect("rejection serializes"),
    );

    let worker_error = RejectedResponse {
        response_type: RejectedType::Rejected,
        request_id: RequestId::first(),
        operation: None,
        code: ErrorCode::WorkerError,
        message: ErrorCode::WorkerError.message().to_owned(),
        session_id: None,
        current_revision: None,
    };
    store.add_response(
        "rejection-worker-error",
        &serde_json::to_string(&worker_error).expect("rejection serializes"),
    );
}

fn build_status_responses(store: &mut VectorStore) {
    store.add_response(
        "response-ready",
        &serde_json::to_string(&ReadyResponse::new()).expect("ready serializes"),
    );
    store.add_response(
        "response-initialization-error",
        &serde_json::to_string(&InitializationErrorResponse::new("WASM request failed"))
            .expect("initialization-error serializes"),
    );
}

fn response_by_id(store: &VectorStore, id: &str) -> Value {
    let text = store
        .responses
        .iter()
        .find(|entry| entry["id"] == id)
        .and_then(|entry| entry["text"].as_str())
        .unwrap_or_else(|| panic!("missing response {id}"));
    serde_json::from_str(text).expect("response JSON")
}

fn response_where(store: &VectorStore, predicate: impl Fn(&Value) -> bool) -> Value {
    for entry in &store.responses {
        let Some(text) = entry["text"].as_str() else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        if predicate(&value) {
            return value;
        }
    }
    panic!("missing matching response");
}

fn build_negative_responses(store: &mut VectorStore) {
    let ready = response_by_id(store, "response-ready");
    let initialization = response_by_id(store, "response-initialization-error");
    let created = response_by_id(store, "browser-transport-01");
    let rejected = response_by_id(store, "rejection-session-mismatch");
    let output_response = response_where(store, |value| {
        value.get("type").and_then(Value::as_str) == Some("accepted")
            && value
                .get("result")
                .and_then(|result| result.get("kind"))
                .and_then(Value::as_str)
                == Some("output")
    });

    let mut cases: Vec<(&str, &str, Value)> = vec![
        (
            "negative-response-unknown-type",
            "Unknown response type",
            json!({"type": "surprise"}),
        ),
        (
            "negative-response-ready-extra",
            "Ready with an extra field",
            {
                let mut value = ready.clone();
                value["extra"] = json!(true);
                value
            },
        ),
        (
            "negative-response-rejected-missing",
            "Rejected response missing fields",
            json!({"type": "rejected", "requestId": 1}),
        ),
        (
            "negative-response-accepted-missing",
            "Accepted response missing result",
            {
                let mut value = created.clone();
                value.as_object_mut().expect("object").remove("result");
                value
            },
        ),
        (
            "negative-response-initialization-missing-message",
            "Initialization error missing message",
            {
                let mut value = initialization.clone();
                value.as_object_mut().expect("object").remove("message");
                value
            },
        ),
        (
            "negative-response-accepted-extra",
            "Accepted response with an extra field",
            {
                let mut value = created.clone();
                value["extra"] = json!(true);
                value
            },
        ),
        (
            "negative-response-accepted-request-id-decimal",
            "Accepted response with integral decimal request ID",
            {
                let mut value = created.clone();
                value["requestId"] = json!(1.0);
                value
            },
        ),
        (
            "negative-response-accepted-request-id-zero",
            "Accepted response with zero request ID",
            {
                let mut value = created.clone();
                value["requestId"] = json!(0);
                value
            },
        ),
        (
            "negative-response-accepted-operation-invalid",
            "Accepted response with unknown operation",
            {
                let mut value = created.clone();
                value["operation"] = json!("unknown");
                value
            },
        ),
        (
            "negative-response-accepted-session-invalid",
            "Accepted response with noncanonical session ID",
            {
                let mut value = created.clone();
                value["sessionId"] = json!("01");
                value
            },
        ),
        (
            "negative-response-accepted-session-revision-zero",
            "Accepted response with zero session revision",
            {
                let mut value = created.clone();
                value["sessionRevision"] = json!("0");
                value
            },
        ),
        (
            "negative-response-accepted-result-kind",
            "Accepted response with invalid result kind",
            {
                let mut value = created.clone();
                value["result"]["kind"] = json!("mystery");
                value
            },
        ),
        (
            "negative-response-snapshot-output-count",
            "Snapshot with five outputs",
            {
                let mut value = created.clone();
                value["result"]["snapshot"]["outputs"]
                    .as_array_mut()
                    .expect("outputs")
                    .pop();
                value
            },
        ),
        (
            "negative-response-snapshot-output-order",
            "Snapshot outputs out of declaration-kind order",
            {
                let mut value = created.clone();
                value["result"]["snapshot"]["outputs"]
                    .as_array_mut()
                    .expect("outputs")
                    .swap(0, 1);
                value
            },
        ),
        (
            "negative-response-parent-arithmetic",
            "Output parent is not the preceding same-kind revision",
            {
                let mut value = created.clone();
                value["result"]["snapshot"]["outputs"][0]["parent"] =
                    json!({"sessionId": "1", "kind": "evidence", "number": "1"});
                value
            },
        ),
        (
            "negative-response-declaration-kind-mismatch",
            "Output declaration kind does not match revision kind",
            {
                let mut value = created.clone();
                value["result"]["snapshot"]["outputs"][1]["declaration"]["kind"] = json!("gravity");
                value
            },
        ),
        (
            "negative-response-accepted-session-mismatch",
            "Accepted response session does not match snapshot",
            {
                let mut value = created.clone();
                value["sessionId"] = json!("2");
                value
            },
        ),
        (
            "negative-response-disposed-mismatch",
            "Disposed result session ID does not match response",
            json!({
                "type": "accepted",
                "requestId": 1,
                "operation": "dispose",
                "sessionId": "1",
                "sessionRevision": "1",
                "result": {"kind": "disposed", "disposedSessionId": "2"}
            }),
        ),
        (
            "negative-response-output-change-mismatch",
            "Get-output change does not match output revision kind",
            {
                let mut value = output_response.clone();
                let current = value["result"]["change"]
                    .as_str()
                    .expect("change")
                    .to_owned();
                value["result"]["change"] = json!(if current == "orientation" {
                    "gravity"
                } else {
                    "orientation"
                });
                value
            },
        ),
        (
            "negative-response-rejected-diagnostic-pair",
            "Rejected diagnostic session fields disagree",
            {
                let mut value = rejected.clone();
                value["currentRevision"] = Value::Null;
                value
            },
        ),
        (
            "negative-response-rejected-current-revision-invalid",
            "Rejected currentRevision is noncanonical",
            {
                let mut value = rejected.clone();
                value["currentRevision"] = json!("01");
                value
            },
        ),
        (
            "negative-response-rejected-session-id-zero",
            "Rejected sessionId is zero",
            {
                let mut value = rejected.clone();
                value["sessionId"] = json!("0");
                value
            },
        ),
        (
            "negative-response-rejected-code-invalid",
            "Rejected code is unknown",
            {
                let mut value = rejected.clone();
                value["code"] = json!("not-a-code");
                value
            },
        ),
        (
            "negative-response-rejected-operation-invalid",
            "Rejected operation is unknown",
            {
                let mut value = rejected.clone();
                value["operation"] = json!("bogus");
                value
            },
        ),
    ];
    for (id, description, value) in cases.drain(..) {
        let text = value.to_string();
        store.add_negative_response(id, description, &text);
    }
    store.add_negative_response(
        "negative-response-malformed-json",
        "Malformed JSON response text",
        "{",
    );
    store.add_negative_response("negative-response-array", "Non-object JSON response", "[]");
    let exponent_text = created
        .to_string()
        .replacen("\"requestId\":1", "\"requestId\":1e0", 1);
    store.add_negative_response(
        "negative-response-accepted-request-id-exponent",
        "Accepted response with exponent request ID",
        &exponent_text,
    );
    let mut rejected_decimal = rejected.clone();
    rejected_decimal["requestId"] = json!(1.0);
    store.add_negative_response(
        "negative-response-rejected-request-id-decimal",
        "Rejected response with integral decimal request ID",
        &rejected_decimal.to_string(),
    );
}

fn required_coverage() -> BTreeSet<String> {
    let mut required = BTreeSet::new();
    for operation in all_operations() {
        required.insert(format!("command.{}", operation.name()));
    }
    for code in all_error_codes() {
        required.insert(error_coverage_key(code));
    }
    for kind in [
        DeclarationKindDto::Evidence,
        DeclarationKindDto::Orientation,
        DeclarationKindDto::Gravity,
        DeclarationKindDto::NominalScale,
        DeclarationKindDto::BodyProfile,
        DeclarationKindDto::RouteBoundaries,
    ] {
        let name = match kind {
            DeclarationKindDto::Evidence => "evidence",
            DeclarationKindDto::Orientation => "orientation",
            DeclarationKindDto::Gravity => "gravity",
            DeclarationKindDto::NominalScale => "nominal-scale",
            DeclarationKindDto::BodyProfile => "body-profile",
            DeclarationKindDto::RouteBoundaries => "route-boundaries",
        };
        required.insert(format!("declaration.{name}"));
    }
    for key in [
        "binding.deferred",
        "body.declared",
        "deferred.hold-id-latest",
        "deferred.route-id-latest",
        "deferred.route-revision-latest",
        "deferred.scene-id-latest",
        "deferred.scene-revision-latest",
        "body.undeclared",
        "contact.hold",
        "contact.off-wall",
        "goal.required-supports",
        "goal.top-out",
        "goal.unresolved",
        "gravity.declared",
        "gravity.unknown",
        "orientation.declared",
        "orientation.unknown",
        "origin.user-declared",
        "response.accepted",
        "response.initialization-error",
        "response.ready",
        "response.rejected",
        "result.changed",
        "result.disposed",
        "result.output",
        "result.replaced",
        "result.snapshot",
        "scale.declared",
        "scale.undeclared",
        "source-name.international",
        "source-name.lone-high-surrogate",
        "source-name.lone-low-surrogate",
        "source-name.utf8-256-four-byte",
        "source-name.utf8-256-two-byte",
        "source-name.utf8-257-four-byte",
        "source-name.utf8-257-two-byte",
        "source.recorded-video",
        "source.synthetic",
        "start.declared",
        "start.unresolved",
    ] {
        required.insert(key.to_owned());
    }
    required
}

fn fail_path(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(2);
}

fn validate_output_argument(arg: &str) -> Result<PathBuf, String> {
    if arg.is_empty() {
        return Err("protocol_vectors writes only below build/protocol-vectors/".to_owned());
    }
    if arg
        .split(['/', '\\'])
        .any(|segment| segment == "." || segment == "..")
    {
        return Err("protocol_vectors output path contains an unsafe component".to_owned());
    }
    let path = Path::new(arg);
    if path.is_absolute() {
        return Err("protocol_vectors writes only below build/protocol-vectors/".to_owned());
    }
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let Some(text) = part.to_str() else {
                    return Err("protocol_vectors output path is not valid UTF-8".to_owned());
                };
                if text.is_empty() {
                    return Err(
                        "protocol_vectors output path contains an empty component".to_owned()
                    );
                }
                components.push(text.to_owned());
            }
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err("protocol_vectors output path contains an unsafe component".to_owned());
            }
        }
    }
    if components.len() < 2 || components[0] != "build" || components[1] != "protocol-vectors" {
        return Err("protocol_vectors writes only below build/protocol-vectors/".to_owned());
    }
    let mut relative = PathBuf::new();
    for component in components {
        relative.push(component);
    }
    Ok(relative)
}

fn workspace_root_from_manifest_dir(manifest_dir: &Path) -> Result<PathBuf, String> {
    if !manifest_dir.is_absolute() {
        return Err("CARGO_MANIFEST_DIR is not an absolute path".to_owned());
    }
    let candidate = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "cannot derive workspace root from CARGO_MANIFEST_DIR".to_owned())?;
    let repo_root = fs::canonicalize(candidate)
        .map_err(|error| format!("cannot canonicalize workspace root: {error}"))?;
    let metadata = fs::symlink_metadata(&repo_root)
        .map_err(|error| format!("cannot inspect workspace root: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("workspace root is not a real directory".to_owned());
    }
    let cargo_toml = repo_root.join("Cargo.toml");
    let cargo_metadata = fs::symlink_metadata(&cargo_toml)
        .map_err(|error| format!("cannot inspect workspace Cargo.toml: {error}"))?;
    if cargo_metadata.file_type().is_symlink() || !cargo_metadata.file_type().is_file() {
        return Err("workspace root Cargo.toml is not an ordinary file".to_owned());
    }
    Ok(repo_root)
}

fn source_workspace_root() -> Result<PathBuf, String> {
    workspace_root_from_manifest_dir(Path::new(env!("CARGO_MANIFEST_DIR")))
}

fn prepare_output_dir_at(repo_root: &Path, arg: &str) -> Result<PathBuf, String> {
    let relative = validate_output_argument(arg)?;
    let repo_root = fs::canonicalize(repo_root)
        .map_err(|error| format!("cannot canonicalize workspace root: {error}"))?;
    let repo_metadata = fs::symlink_metadata(&repo_root)
        .map_err(|error| format!("cannot inspect workspace root: {error}"))?;
    if repo_metadata.file_type().is_symlink() || !repo_metadata.is_dir() {
        return Err("workspace root is not a real directory".to_owned());
    }

    let requested = repo_root.join(&relative);
    let mut cursor = repo_root.clone();
    let mut nearest_existing = repo_root.clone();
    let mut missing = false;
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err("protocol_vectors output path contains an unsafe component".to_owned());
        };
        if missing {
            break;
        }
        cursor.push(part);
        match fs::symlink_metadata(&cursor) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(format!(
                        "protocol_vectors refuses symbolic link component {}",
                        cursor.display()
                    ));
                }
                if !metadata.is_dir() {
                    return Err(format!(
                        "protocol_vectors output path component {} is not a directory",
                        cursor.display()
                    ));
                }
                nearest_existing = cursor.clone();
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                missing = true;
            }
            Err(error) => {
                return Err(format!("cannot inspect output path: {error}"));
            }
        }
    }
    let nearest_canonical = fs::canonicalize(&nearest_existing)
        .map_err(|error| format!("cannot canonicalize existing output ancestor: {error}"))?;
    if !nearest_canonical.starts_with(&repo_root) {
        return Err("protocol_vectors output path escapes the repository root".to_owned());
    }

    fs::create_dir_all(&requested)
        .map_err(|error| format!("cannot create output directory: {error}"))?;
    let permitted_root = repo_root.join("build").join("protocol-vectors");
    let permitted_canonical = fs::canonicalize(&permitted_root)
        .map_err(|error| format!("cannot canonicalize permitted output root: {error}"))?;
    let requested_canonical = fs::canonicalize(&requested)
        .map_err(|error| format!("cannot canonicalize output directory: {error}"))?;
    if !permitted_canonical.starts_with(&repo_root)
        || !requested_canonical.starts_with(&permitted_canonical)
    {
        return Err(
            "protocol_vectors output directory is outside build/protocol-vectors/".to_owned(),
        );
    }
    let metadata = fs::symlink_metadata(&requested_canonical)
        .map_err(|error| format!("cannot inspect output directory: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("protocol_vectors output directory is not a real directory".to_owned());
    }
    Ok(requested_canonical)
}

fn prepare_output_dir(arg: &str) -> Result<PathBuf, String> {
    let repo_root = source_workspace_root()?;
    prepare_output_dir_at(&repo_root, arg)
}

fn write_manifest(store: &VectorStore, required: &BTreeSet<String>, output_dir: &Path) {
    let missing: Vec<&String> = required
        .iter()
        .filter(|key| !store.coverage.contains(*key))
        .collect();
    if !missing.is_empty() {
        eprintln!("missing required coverage keys: {missing:?}");
        std::process::exit(1);
    }
    let manifest = json!({
        "format": 1,
        "requiredCoverage": required,
        "coverage": store.coverage,
        "positiveRequests": store.positive_requests,
        "negativeRequests": store.negative_requests,
        "responses": store.responses,
        "negativeResponses": store.negative_responses,
        "scripts": store.scripts,
    });
    let text = serde_json::to_string_pretty(&manifest).expect("manifest serializes");
    let manifest_path = output_dir.join("manifest.json");
    match fs::symlink_metadata(&manifest_path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                fail_path("protocol_vectors refuses a symbolic link manifest target");
            }
            if !metadata.file_type().is_file() {
                fail_path("protocol_vectors requires a regular file manifest target");
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => fail_path(&format!("cannot inspect manifest target: {error}")),
    }
    let mut file = match File::create(&manifest_path) {
        Ok(file) => file,
        Err(error) => fail_path(&format!("cannot create manifest: {error}")),
    };
    if let Err(error) = file.write_all(text.as_bytes()) {
        fail_path(&format!("cannot write manifest: {error}"));
    }
}

fn main() {
    let arg = std::env::args().nth(1);
    let output_dir = arg.as_deref().unwrap_or(FALLBACK_OUTPUT_DIR);
    let validated_output = match prepare_output_dir(output_dir) {
        Ok(path) => path,
        Err(message) => fail_path(&message),
    };

    let mut store = VectorStore::new();
    build_positive_requests(&mut store);
    build_negative_decode_requests(&mut store);
    build_status_responses(&mut store);
    build_browser_script(&mut store);
    build_deferred_latest_script(&mut store);
    build_rejection_vectors(&mut store);
    build_negative_responses(&mut store);
    let required = required_coverage();
    write_manifest(&store, &required, &validated_output);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(label: &str) -> Self {
            let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "betabreaker-workspace-{label}-{}-{sequence}-{nanos}",
                std::process::id()
            ));
            fs::create_dir(&path).expect("create unique temporary root");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn workspace_root_requires_verified_cargo_manifest() {
        let fixture = TempRoot::new("missing-manifest");
        let manifest_dir = fixture.path().join("crates/analysis");
        fs::create_dir_all(&manifest_dir).expect("manifest fixture");
        assert!(workspace_root_from_manifest_dir(&manifest_dir).is_err());
        assert!(!fixture.path().join("build").exists());

        let fixture = TempRoot::new("directory-manifest");
        let manifest_dir = fixture.path().join("crates/analysis");
        fs::create_dir_all(&manifest_dir).expect("manifest fixture");
        fs::create_dir(fixture.path().join("Cargo.toml")).expect("directory Cargo.toml");
        assert!(workspace_root_from_manifest_dir(&manifest_dir).is_err());
        assert!(!fixture.path().join("build").exists());

        let fixture = TempRoot::new("valid-manifest");
        let manifest_dir = fixture.path().join("crates/analysis");
        fs::create_dir_all(&manifest_dir).expect("manifest fixture");
        fs::write(fixture.path().join("Cargo.toml"), "[workspace]\n").expect("Cargo.toml");
        let root = workspace_root_from_manifest_dir(&manifest_dir).expect("valid workspace root");
        assert_eq!(
            root,
            fs::canonicalize(fixture.path()).expect("canonical fixture root")
        );
        assert!(!fixture.path().join("build").exists());
    }

    #[cfg(unix)]
    #[test]
    fn workspace_root_rejects_symlink_manifest_and_accepts_canonical_alias() {
        use std::os::unix::fs::symlink;

        let fixture = TempRoot::new("symlink-manifest");
        let manifest_dir = fixture.path().join("crates/analysis");
        fs::create_dir_all(&manifest_dir).expect("manifest fixture");
        let external = fixture.path().join("external-Cargo.toml");
        fs::write(&external, "[workspace]\n").expect("external Cargo.toml");
        symlink(&external, fixture.path().join("Cargo.toml")).expect("symlink Cargo.toml");
        assert!(workspace_root_from_manifest_dir(&manifest_dir).is_err());
        assert!(!fixture.path().join("build").exists());
        assert_eq!(
            fs::read_to_string(&external).expect("external Cargo.toml"),
            "[workspace]\n"
        );

        let fixture = TempRoot::new("canonical-alias");
        let real_root = fixture.path().join("real");
        fs::create_dir_all(real_root.join("crates/analysis")).expect("real fixture");
        fs::write(real_root.join("Cargo.toml"), "[workspace]\n").expect("Cargo.toml");
        let alias = fixture.path().join("alias");
        symlink(&real_root, &alias).expect("root alias");
        let resolved = workspace_root_from_manifest_dir(&alias.join("crates/analysis"))
            .expect("canonical root alias");
        assert_eq!(
            resolved,
            fs::canonicalize(&real_root).expect("canonical real root")
        );
    }

    #[cfg(unix)]
    #[test]
    fn prepare_output_dir_at_keeps_component_and_nested_rules() {
        use std::os::unix::fs::symlink;

        let fixture = TempRoot::new("symlink-build");
        let repo = fixture.path().join("repo");
        fs::create_dir_all(&repo).expect("repo");
        let external = fixture.path().join("external");
        fs::create_dir_all(&external).expect("external");
        symlink(&external, repo.join("build")).expect("build symlink");
        assert!(prepare_output_dir_at(&repo, "build/protocol-vectors").is_err());
        assert_eq!(fs::read_dir(&external).expect("external").count(), 0);

        let fixture = TempRoot::new("file-build");
        let repo = fixture.path().join("repo");
        fs::create_dir_all(&repo).expect("repo");
        fs::write(repo.join("build"), "sentinel").expect("build file");
        assert!(prepare_output_dir_at(&repo, "build/protocol-vectors").is_err());
        assert_eq!(
            fs::read_to_string(repo.join("build")).expect("build file"),
            "sentinel"
        );

        let fixture = TempRoot::new("missing-nested");
        let repo = fixture.path().join("repo");
        fs::create_dir_all(&repo).expect("repo");
        let resolved = prepare_output_dir_at(&repo, "build/protocol-vectors/nested/deep")
            .expect("missing nested directories");
        assert!(resolved.ends_with("build/protocol-vectors/nested/deep"));
        assert!(resolved.is_dir());
        assert!(repo.join("build/protocol-vectors/nested/deep").is_dir());
    }
}

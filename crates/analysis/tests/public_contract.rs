use analysis::protocol::{
    AcceptedResponse, ErrorCode, ErrorCode as Code, MAX_REQUEST_BYTES, MAX_REQUEST_ID,
    OperationRequest, ProtocolHandler, RejectedResponse, RequestId,
};
use analysis::{
    BodyProfile, Contact, Declaration, DeclarationKind, DeferredRevision, DomainError, FrameId,
    Goal, GoalLimbs, Gravity, HoldId, NominalScale, ObservationId, Orientation, Origin, Region,
    RevisionId, RouteBoundaries, RouteId, RouteReference, SceneId, SceneReference, SessionId,
    SessionOwner, Snapshot, SourceId, SourceKind, Start, StartLimbs,
};
use serde_json::{Value, json};

fn session_id(value: u64) -> SessionId {
    value.to_string().parse().expect("session ID")
}

fn source_id(value: u64) -> SourceId {
    value.to_string().parse().expect("source ID")
}

fn observation_id(value: u64) -> ObservationId {
    value.to_string().parse().expect("observation ID")
}

fn scene_reference() -> SceneReference {
    SceneReference::new(
        SceneId::parse("scene-1").expect("scene ID"),
        DeferredRevision::parse("rev-1").expect("scene revision"),
    )
}

fn route_reference() -> RouteReference {
    RouteReference::new(
        RouteId::parse("route-1").expect("route ID"),
        DeferredRevision::parse("rev-1").expect("route revision"),
    )
}

fn evidence(snapshot: &Snapshot) -> &analysis::EvidenceDeclaration {
    match snapshot.output(DeclarationKind::Evidence).declaration() {
        Declaration::Evidence(evidence) => evidence,
        _ => panic!("evidence output"),
    }
}

fn orientation(snapshot: &Snapshot) -> &Orientation {
    match snapshot.output(DeclarationKind::Orientation).declaration() {
        Declaration::Orientation(orientation) => orientation,
        _ => panic!("orientation output"),
    }
}

fn gravity(snapshot: &Snapshot) -> &Gravity {
    match snapshot.output(DeclarationKind::Gravity).declaration() {
        Declaration::Gravity(gravity) => gravity,
        _ => panic!("gravity output"),
    }
}

fn nominal_scale(snapshot: &Snapshot) -> &NominalScale {
    match snapshot.output(DeclarationKind::NominalScale).declaration() {
        Declaration::NominalScale(scale) => scale,
        _ => panic!("nominal-scale output"),
    }
}

fn body_profile(snapshot: &Snapshot) -> &BodyProfile {
    match snapshot.output(DeclarationKind::BodyProfile).declaration() {
        Declaration::BodyProfile(profile) => profile,
        _ => panic!("body-profile output"),
    }
}

fn route_boundaries(snapshot: &Snapshot) -> &RouteBoundaries {
    match snapshot
        .output(DeclarationKind::RouteBoundaries)
        .declaration()
    {
        Declaration::RouteBoundaries(boundaries) => boundaries,
        _ => panic!("route-boundaries output"),
    }
}

fn create_session(owner: &mut SessionOwner) -> (SessionId, Snapshot) {
    let snapshot = owner.create().expect("create session");
    (snapshot.session_id(), snapshot)
}

fn declare_source(owner: &mut SessionOwner, session: SessionId, revision: u64) -> Snapshot {
    owner
        .declare_source(session, revision, SourceKind::Synthetic, "synthetic-wall")
        .expect("declare source")
        .snapshot()
        .clone()
}

#[allow(clippy::too_many_arguments)]
fn declare_frame(
    owner: &mut SessionOwner,
    session: SessionId,
    revision: u64,
    source: SourceId,
    sequence: u64,
    timestamp: i64,
    width: u32,
    height: u32,
) -> Snapshot {
    owner
        .declare_frame(
            session, revision, source, sequence, timestamp, width, height,
        )
        .expect("declare frame")
        .snapshot()
        .clone()
}

fn declare_observation(
    owner: &mut SessionOwner,
    session: SessionId,
    revision: u64,
    frame: FrameId,
    region: Region,
) -> Snapshot {
    owner
        .declare_observation(session, revision, frame, region)
        .expect("declare observation")
        .snapshot()
        .clone()
}

#[test]
fn native_evidence_records_and_geometry_round_trip() {
    let mut owner = SessionOwner::new();
    let (session, created) = create_session(&mut owner);
    assert_eq!(created.session_revision(), 1);
    assert_eq!(created.outputs().len(), 6);
    for (index, output) in created.outputs().iter().enumerate() {
        assert_eq!(output.revision().kind(), DeclarationKind::ALL[index]);
        assert_eq!(output.revision().number(), 1);
        assert_eq!(output.parent(), None);
    }
    assert!(evidence(&created).sources().is_empty());
    assert!(matches!(orientation(&created), Orientation::Unknown));
    assert!(matches!(gravity(&created), Gravity::Unknown));
    assert!(matches!(nominal_scale(&created), NominalScale::Undeclared));
    assert!(matches!(body_profile(&created), BodyProfile::Undeclared));
    let boundaries = route_boundaries(&created);
    assert!(boundaries.route.is_none());
    assert_eq!(boundaries.start, Start::Unresolved);
    assert_eq!(boundaries.goal, Goal::Unresolved);

    let after_source = declare_source(&mut owner, session, 1);
    assert_eq!(after_source.session_revision(), 2);
    assert_eq!(
        after_source
            .output(DeclarationKind::Evidence)
            .revision()
            .number(),
        2
    );
    assert_eq!(
        after_source.output(DeclarationKind::Evidence).parent(),
        Some(created.output(DeclarationKind::Evidence).revision())
    );
    assert_eq!(
        after_source.output(DeclarationKind::Orientation).revision(),
        created.output(DeclarationKind::Orientation).revision()
    );

    let source = evidence(&after_source).sources()[0].clone();
    assert_eq!(source.source_id(), source_id(1));
    assert_eq!(source.kind(), SourceKind::Synthetic);
    assert_eq!(source.name(), "synthetic-wall");

    let after_frame1 = declare_frame(
        &mut owner,
        session,
        2,
        source.source_id(),
        1,
        i64::MIN,
        4,
        3,
    );
    let after_frame3 = declare_frame(
        &mut owner,
        session,
        3,
        source.source_id(),
        3,
        i64::MAX,
        4,
        3,
    );
    assert_eq!(evidence(&after_frame3).frames().len(), 2);
    assert_eq!(
        evidence(&after_frame3).frames()[0]
            .frame_id()
            .source_sequence(),
        1
    );
    assert_eq!(
        evidence(&after_frame3).frames()[1]
            .frame_id()
            .source_sequence(),
        3
    );
    assert_eq!(
        evidence(&after_frame3).frames()[0].timestamp_microseconds(),
        i64::MIN
    );
    assert_eq!(
        evidence(&after_frame3).frames()[1].timestamp_microseconds(),
        i64::MAX
    );
    assert_eq!(evidence(&after_frame3).frames()[0].width(), 4);
    assert_eq!(evidence(&after_frame3).frames()[0].height(), 3);

    let frame1 = FrameId::new(source.source_id(), 1).expect("frame ID");
    let frame3 = FrameId::new(source.source_id(), 3).expect("frame ID");
    let bottom_right = Region::new(3, 2, 1, 1).expect("bottom-right region");
    let after_obs1 = declare_observation(&mut owner, session, 4, frame1, bottom_right);
    let equality_edges = Region::new(1, 1, 3, 2).expect("edge equality region");
    let after_obs2 = declare_observation(&mut owner, session, 5, frame3, equality_edges);
    assert_eq!(after_frame1.session_revision(), 3);
    assert_eq!(after_obs1.session_revision(), 5);
    assert_eq!(after_obs2.session_revision(), 6);
    let observations = evidence(&after_obs2).observations();
    assert_eq!(observations.len(), 2);
    assert_eq!(observations[0].observation_id(), observation_id(1));
    assert_eq!(observations[0].frame_id(), frame1);
    assert_eq!(observations[0].region(), bottom_right);
    assert_eq!(observations[1].observation_id(), observation_id(2));
    assert_eq!(observations[1].frame_id(), frame3);
    assert_eq!(observations[1].region(), equality_edges);
    assert_eq!(
        observations[1].region().x() + observations[1].region().width(),
        4
    );
    assert_eq!(
        observations[1].region().y() + observations[1].region().height(),
        3
    );
}

#[test]
fn frame_sequences_preserve_gaps_and_max_high_water() {
    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let snapshot = declare_source(&mut owner, session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();
    declare_frame(&mut owner, session, 2, source, 1, 10, 4, 3);
    let skipped = declare_frame(&mut owner, session, 3, source, 3, 10, 4, 3);
    assert_eq!(
        evidence(&skipped).frames()[1].frame_id().source_sequence(),
        3
    );

    let before = owner.get_current(session).expect("current snapshot");
    let duplicate = owner.declare_frame(session, 4, source, 3, 10, 4, 3);
    assert_eq!(duplicate, Err(DomainError::DuplicateFrame));
    assert_eq!(
        owner.declare_frame(session, 4, source, 2, 10, 4, 3),
        Err(DomainError::StaleFrameSequence)
    );
    assert_eq!(
        owner.declare_frame(session, 4, source, 1, 10, 4, 3),
        Err(DomainError::StaleFrameSequence)
    );
    assert_eq!(
        owner.get_current(session).expect("current snapshot"),
        before
    );

    let max_frame = FrameId::new(source, u64::MAX).expect("max frame ID");
    let at_max = declare_frame(&mut owner, session, 4, source, u64::MAX, 10, 4, 3);
    assert_eq!(
        evidence(&at_max)
            .frames()
            .last()
            .expect("max frame")
            .frame_id(),
        max_frame
    );
    let before_max = owner.get_current(session).expect("current snapshot");
    assert_eq!(
        owner.declare_frame(session, 5, source, u64::MAX, 10, 4, 3),
        Err(DomainError::DuplicateFrame)
    );
    assert_eq!(
        owner.declare_frame(session, 5, source, u64::MAX - 1, 10, 4, 3),
        Err(DomainError::StaleFrameSequence)
    );
    assert_eq!(
        owner.declare_frame(session, 5, source, 0, 10, 4, 3),
        Err(DomainError::InvalidValue)
    );
    assert_eq!(
        owner.get_current(session).expect("current snapshot"),
        before_max
    );
}

#[test]
fn source_sequence_final_representable_increment_without_billions() {
    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let snapshot = declare_source(&mut owner, session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();
    declare_frame(&mut owner, session, 2, source, u64::MAX - 1, 5, 1, 1);
    declare_frame(&mut owner, session, 3, source, u64::MAX, 5, 1, 1);
    let before = owner.get_current(session).expect("current snapshot");
    assert_eq!(
        owner.declare_frame(session, 4, source, u64::MAX, 5, 1, 1),
        Err(DomainError::DuplicateFrame)
    );
    assert_eq!(
        owner.declare_frame(session, 4, source, u64::MAX - 1, 5, 1, 1),
        Err(DomainError::StaleFrameSequence)
    );
    assert_eq!(
        owner.get_current(session).expect("current snapshot"),
        before
    );
}

#[test]
fn observation_region_validation_and_overruns() {
    assert_eq!(Region::new(0, 0, 0, 1), Err(DomainError::InvalidValue));
    assert_eq!(Region::new(0, 0, 1, 0), Err(DomainError::InvalidValue));
    assert_eq!(
        Region::new(u32::MAX, 0, 1, 1),
        Err(DomainError::InvalidValue)
    );
    assert_eq!(
        Region::new(0, u32::MAX, 1, 1),
        Err(DomainError::InvalidValue)
    );

    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let snapshot = declare_source(&mut owner, session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();
    declare_frame(&mut owner, session, 2, source, 1, 0, 4, 3);
    let frame = FrameId::new(source, 1).expect("frame ID");
    declare_observation(
        &mut owner,
        session,
        3,
        frame,
        Region::new(3, 2, 1, 1).expect("valid bottom-right"),
    );
    let before = owner.get_current(session).expect("current snapshot");
    for region in [
        Region::new(3, 1, 2, 1).expect("constructor-valid right overrun"),
        Region::new(2, 2, 1, 2).expect("constructor-valid bottom overrun"),
        Region::new(4, 0, 1, 1).expect("constructor-valid full overrun"),
        Region::new(0, 3, 1, 1).expect("constructor-valid full overrun"),
    ] {
        assert_eq!(
            owner.declare_observation(session, 4, frame, region),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(
            owner.get_current(session).expect("current snapshot"),
            before
        );
    }
}

#[test]
fn frame_markers_evict_fifo_and_parent_removal_is_source_first() {
    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let snapshot = declare_source(&mut owner, session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();

    declare_frame(&mut owner, session, 2, source, 1, 0, 4, 3);
    let frame1 = FrameId::new(source, 1).expect("frame ID");
    declare_observation(
        &mut owner,
        session,
        3,
        frame1,
        Region::new(0, 0, 1, 1).expect("region"),
    );
    assert_eq!(
        owner.remove_frame(session, 4, frame1),
        Err(DomainError::ReferenceInUse)
    );
    assert_eq!(
        owner.remove_source(session, 4, source),
        Err(DomainError::ReferenceInUse)
    );
    owner
        .remove_observation(session, 4, observation_id(1))
        .expect("remove observation");
    owner
        .remove_frame(session, 5, frame1)
        .expect("remove frame");
    assert_eq!(
        owner.remove_frame(session, 6, frame1),
        Err(DomainError::ReleasedFrame)
    );
    assert_eq!(
        owner.declare_observation(
            session,
            6,
            FrameId::new(source, 2).expect("frame ID"),
            Region::new(0, 0, 1, 1).expect("region")
        ),
        Err(DomainError::UnknownFrame)
    );
    assert_eq!(
        owner.declare_observation(session, 6, frame1, Region::new(0, 0, 1, 1).expect("region")),
        Err(DomainError::ReleasedFrame)
    );

    let mut revision = 6;
    for sequence in 3..=130_u64 {
        let snapshot = declare_frame(&mut owner, session, revision, source, sequence, 0, 4, 3);
        assert_eq!(
            evidence(&snapshot).frames().len(),
            if sequence == 3 {
                1
            } else {
                (sequence - 2) as usize
            }
        );
        revision += 1;
    }
    assert_eq!(
        evidence(&owner.get_current(session).expect("current"))
            .frames()
            .len(),
        128
    );
    assert_eq!(
        owner.declare_frame(session, revision, source, 131, 0, 4, 3),
        Err(DomainError::FrameCapacity)
    );
    for sequence in 3..=130_u64 {
        owner
            .remove_frame(
                session,
                revision,
                FrameId::new(source, sequence).expect("frame ID"),
            )
            .expect("remove frame");
        revision += 1;
    }
    let after_eviction = revision;
    assert_eq!(
        owner.remove_frame(session, after_eviction, frame1),
        Err(DomainError::UnknownFrame)
    );
    assert_eq!(
        owner.remove_frame(
            session,
            after_eviction,
            FrameId::new(source, 3).expect("frame ID")
        ),
        Err(DomainError::ReleasedFrame)
    );
    assert_eq!(
        owner.remove_frame(
            session,
            after_eviction,
            FrameId::new(source, 2).expect("frame ID")
        ),
        Err(DomainError::UnknownFrame)
    );

    owner
        .remove_source(session, after_eviction, source)
        .expect("remove source");
    assert_eq!(
        owner.remove_frame(
            session,
            after_eviction + 1,
            FrameId::new(source, 3).expect("frame ID")
        ),
        Err(DomainError::ReleasedSource)
    );
    assert_eq!(
        owner.remove_frame(
            session,
            after_eviction + 1,
            FrameId::new(source, 999).expect("frame ID")
        ),
        Err(DomainError::ReleasedSource)
    );
    assert_eq!(
        owner.remove_source(session, after_eviction + 1, source_id(999)),
        Err(DomainError::UnknownSource)
    );
    let after_new_source = declare_source(&mut owner, session, after_eviction + 1);
    assert_eq!(
        evidence(&after_new_source).sources()[0].source_id(),
        source_id(2)
    );
}

#[test]
fn planning_inputs_validate_and_commit_atomically() {
    let mut owner = SessionOwner::new();
    let (session, created) = create_session(&mut owner);

    let orientation_value = Orientation::Declared {
        scene: scene_reference(),
        up: [0.0, 1.0000005, 0.0],
        forward: [0.0, 0.0, 1.0],
        origin: Origin::UserDeclared,
    };
    let after_orientation = owner
        .set_orientation(session, 1, orientation_value.clone())
        .expect("set orientation")
        .snapshot()
        .clone();
    assert_eq!(orientation(&after_orientation), &orientation_value);
    assert_eq!(
        after_orientation
            .output(DeclarationKind::Orientation)
            .revision()
            .number(),
        2
    );
    assert_eq!(after_orientation.session_revision(), 2);
    assert_eq!(
        after_orientation
            .output(DeclarationKind::Evidence)
            .revision(),
        created.output(DeclarationKind::Evidence).revision()
    );
    assert_eq!(
        orientation(&after_orientation),
        &Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, 1.0000005, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        }
    );

    let invalid_orientations = [
        Orientation::Declared {
            scene: scene_reference(),
            up: [f64::NAN, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        },
        Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, 0.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        },
        Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, 2.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        },
        Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 1.0, 0.0],
            origin: Origin::UserDeclared,
        },
        Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, f64::INFINITY, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        },
    ];
    for invalid in invalid_orientations {
        assert_eq!(
            owner.set_orientation(session, 2, invalid),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(
            owner.get_current(session).expect("current"),
            after_orientation
        );
    }

    let after_unknown_orientation = owner
        .set_orientation(session, 2, Orientation::Unknown)
        .expect("unknown orientation")
        .snapshot()
        .clone();
    assert!(matches!(
        orientation(&after_unknown_orientation),
        Orientation::Unknown
    ));
    assert_eq!(
        orientation(&after_unknown_orientation).clone(),
        Orientation::Unknown
    );

    let gravity_value = Gravity::Declared {
        scene: scene_reference(),
        down: [0.0, -1.0, 0.0],
        origin: Origin::UserDeclared,
    };
    let after_gravity = owner
        .set_gravity(session, 3, gravity_value.clone())
        .expect("set gravity")
        .snapshot()
        .clone();
    assert_eq!(gravity(&after_gravity), &gravity_value);
    assert_eq!(
        owner.set_gravity(
            session,
            4,
            Gravity::Declared {
                scene: scene_reference(),
                down: [0.0, -2.0, 0.0],
                origin: Origin::UserDeclared,
            }
        ),
        Err(DomainError::InvalidValue)
    );
    let after_unknown_gravity = owner
        .set_gravity(session, 4, Gravity::Unknown)
        .expect("unknown gravity")
        .snapshot()
        .clone();
    assert!(matches!(gravity(&after_unknown_gravity), Gravity::Unknown));

    let scale_value = NominalScale::Declared {
        scene: scene_reference(),
        scene_units_per_nominal_unit: 0.25,
    };
    let after_scale = owner
        .set_nominal_scale(session, 5, scale_value.clone())
        .expect("set scale")
        .snapshot()
        .clone();
    assert_eq!(nominal_scale(&after_scale), &scale_value);
    for invalid in [
        NominalScale::Declared {
            scene: scene_reference(),
            scene_units_per_nominal_unit: 0.0,
        },
        NominalScale::Declared {
            scene: scene_reference(),
            scene_units_per_nominal_unit: -1.0,
        },
        NominalScale::Declared {
            scene: scene_reference(),
            scene_units_per_nominal_unit: f64::NAN,
        },
        NominalScale::Declared {
            scene: scene_reference(),
            scene_units_per_nominal_unit: f64::INFINITY,
        },
    ] {
        assert_eq!(
            owner.set_nominal_scale(session, 6, invalid),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(owner.get_current(session).expect("current"), after_scale);
    }
    let after_undeclared_scale = owner
        .set_nominal_scale(session, 6, NominalScale::Undeclared)
        .expect("undeclared scale")
        .snapshot()
        .clone();
    assert!(matches!(
        nominal_scale(&after_undeclared_scale),
        NominalScale::Undeclared
    ));

    let body_value = BodyProfile::Declared {
        scene: scene_reference(),
        shoulder_width: 0.4,
        hip_width: 0.3,
        torso_length: 0.55,
        arm_reach: 0.7,
        leg_reach: 0.9,
        center_of_mass_above_hip: 0.12,
    };
    let after_body = owner
        .set_body_profile(session, 7, body_value.clone())
        .expect("set body")
        .snapshot()
        .clone();
    assert_eq!(body_profile(&after_body), &body_value);
    for (shoulder_width, hip_width, torso_length, arm_reach, leg_reach, center_of_mass) in [
        (0.0, 0.3, 0.5, 0.7, 0.9, 0.1),
        (0.4, -0.3, 0.5, 0.7, 0.9, 0.1),
        (0.4, 0.3, f64::NAN, 0.7, 0.9, 0.1),
        (0.4, 0.3, 0.5, f64::INFINITY, 0.9, 0.1),
        (0.4, 0.3, 0.5, 0.7, 0.0, 0.1),
        (0.4, 0.3, 0.5, 0.7, 0.9, -0.1),
    ] {
        assert_eq!(
            owner.set_body_profile(
                session,
                8,
                BodyProfile::Declared {
                    scene: scene_reference(),
                    shoulder_width,
                    hip_width,
                    torso_length,
                    arm_reach,
                    leg_reach,
                    center_of_mass_above_hip: center_of_mass,
                }
            ),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(owner.get_current(session).expect("current"), after_body);
    }
    let after_undeclared_body = owner
        .set_body_profile(session, 8, BodyProfile::Undeclared)
        .expect("undeclared body")
        .snapshot()
        .clone();
    assert!(matches!(
        body_profile(&after_undeclared_body),
        BodyProfile::Undeclared
    ));

    let start_contacts = StartLimbs {
        left_hand: vec![Contact::Hold(HoldId::parse("hold-1").expect("hold ID"))],
        right_hand: vec![Contact::OffWall],
        left_foot: vec![Contact::Hold(HoldId::parse("hold-2").expect("hold ID"))],
        right_foot: vec![
            Contact::Hold(HoldId::parse("hold-3").expect("hold ID")),
            Contact::OffWall,
        ],
    };
    let boundaries_value = RouteBoundaries {
        route: Some(route_reference()),
        start: Start::Declared(start_contacts),
        goal: Goal::TopOut,
    };
    let after_boundaries = owner
        .set_route_boundaries(session, 9, boundaries_value.clone())
        .expect("set boundaries")
        .snapshot()
        .clone();
    assert_eq!(route_boundaries(&after_boundaries), &boundaries_value);

    let invalid_boundaries = [
        RouteBoundaries {
            route: None,
            start: Start::Declared(StartLimbs {
                left_hand: vec![Contact::OffWall],
                right_hand: vec![Contact::OffWall],
                left_foot: vec![Contact::OffWall],
                right_foot: vec![Contact::OffWall],
            }),
            goal: Goal::Unresolved,
        },
        RouteBoundaries {
            route: None,
            start: Start::Unresolved,
            goal: Goal::TopOut,
        },
        RouteBoundaries {
            route: None,
            start: Start::Unresolved,
            goal: Goal::RequiredSupports(GoalLimbs {
                left_hand: Some(vec![Contact::OffWall]),
                right_hand: None,
                left_foot: None,
                right_foot: None,
            }),
        },
        RouteBoundaries {
            route: Some(route_reference()),
            start: Start::Declared(StartLimbs {
                left_hand: Vec::new(),
                right_hand: vec![Contact::OffWall],
                left_foot: vec![Contact::OffWall],
                right_foot: vec![Contact::OffWall],
            }),
            goal: Goal::Unresolved,
        },
        RouteBoundaries {
            route: Some(route_reference()),
            start: Start::Unresolved,
            goal: Goal::RequiredSupports(GoalLimbs {
                left_hand: None,
                right_hand: None,
                left_foot: None,
                right_foot: None,
            }),
        },
        RouteBoundaries {
            route: Some(route_reference()),
            start: Start::Declared(StartLimbs {
                left_hand: vec![Contact::OffWall, Contact::OffWall],
                right_hand: vec![Contact::OffWall],
                left_foot: vec![Contact::OffWall],
                right_foot: vec![Contact::OffWall],
            }),
            goal: Goal::Unresolved,
        },
        RouteBoundaries {
            route: Some(route_reference()),
            start: Start::Unresolved,
            goal: Goal::RequiredSupports(GoalLimbs {
                left_hand: Some(vec![
                    Contact::Hold(HoldId::parse("hold-1").expect("hold")),
                    Contact::Hold(HoldId::parse("hold-1").expect("hold")),
                ]),
                right_hand: None,
                left_foot: None,
                right_foot: None,
            }),
        },
    ];
    for invalid in invalid_boundaries {
        assert_eq!(
            owner.set_route_boundaries(session, 10, invalid),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(
            owner.get_current(session).expect("current"),
            after_boundaries
        );
    }

    for invalid_id in ["1scene", "", "has space", "latest"] {
        if invalid_id == "latest" {
            assert_eq!(
                DeferredRevision::parse(invalid_id),
                Err(DomainError::InvalidValue)
            );
        } else {
            assert!(SceneId::parse(invalid_id).is_err() || invalid_id == "has space");
        }
    }
    assert_eq!(
        DeferredRevision::parse("latest"),
        Err(DomainError::InvalidValue)
    );
    assert!(SceneId::parse("latest").is_ok());
    assert!(RouteId::parse("route-1").is_ok());
    assert!(HoldId::parse("hold-1").is_ok());

    let empty_boundaries = RouteBoundaries {
        route: None,
        start: Start::Unresolved,
        goal: Goal::Unresolved,
    };
    let after_empty = owner
        .set_route_boundaries(session, 10, empty_boundaries.clone())
        .expect("empty boundaries")
        .snapshot()
        .clone();
    assert_eq!(route_boundaries(&after_empty), &empty_boundaries);
    let after_required = owner
        .set_route_boundaries(
            session,
            11,
            RouteBoundaries {
                route: Some(route_reference()),
                start: Start::Unresolved,
                goal: Goal::RequiredSupports(GoalLimbs {
                    left_hand: Some(vec![Contact::Hold(HoldId::parse("hold-1").expect("hold"))]),
                    right_hand: None,
                    left_foot: Some(vec![Contact::OffWall]),
                    right_foot: None,
                }),
            },
        )
        .expect("required supports")
        .snapshot()
        .clone();
    assert!(matches!(
        route_boundaries(&after_required).goal,
        Goal::RequiredSupports(_)
    ));
}

#[test]
fn revision_histories_and_get_output_classification() {
    fn mutate_orientation(
        owner: &mut SessionOwner,
        session: SessionId,
        revision: u64,
        declared: bool,
    ) -> Snapshot {
        let value = if declared {
            Orientation::Declared {
                scene: scene_reference(),
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                origin: Origin::UserDeclared,
            }
        } else {
            Orientation::Unknown
        };
        owner
            .set_orientation(session, revision, value)
            .expect("orientation")
            .snapshot()
            .clone()
    }
    fn mutate_gravity(
        owner: &mut SessionOwner,
        session: SessionId,
        revision: u64,
        declared: bool,
    ) -> Snapshot {
        let value = if declared {
            Gravity::Declared {
                scene: scene_reference(),
                down: [0.0, -1.0, 0.0],
                origin: Origin::UserDeclared,
            }
        } else {
            Gravity::Unknown
        };
        owner
            .set_gravity(session, revision, value)
            .expect("gravity")
            .snapshot()
            .clone()
    }
    fn run_history(orientation_first: bool) -> (SessionOwner, SessionId) {
        let mut owner = SessionOwner::new();
        let (session, created) = create_session(&mut owner);
        let mut revision = 1;
        if orientation_first {
            mutate_orientation(&mut owner, session, revision, true);
            revision += 1;
            mutate_gravity(&mut owner, session, revision, true);
            revision += 1;
        } else {
            mutate_gravity(&mut owner, session, revision, true);
            revision += 1;
            mutate_orientation(&mut owner, session, revision, true);
            revision += 1;
        }
        mutate_orientation(&mut owner, session, revision, false);
        revision += 1;
        mutate_gravity(&mut owner, session, revision, false);
        revision += 1;
        mutate_orientation(&mut owner, session, revision, true);
        revision += 1;
        let final_snapshot = mutate_gravity(&mut owner, session, revision, true);
        assert_eq!(final_snapshot.session_revision(), 7);
        assert_eq!(
            final_snapshot
                .output(DeclarationKind::Orientation)
                .revision()
                .number(),
            4
        );
        assert_eq!(
            final_snapshot
                .output(DeclarationKind::Orientation)
                .parent()
                .expect("parent")
                .number(),
            3
        );
        assert_eq!(
            final_snapshot
                .output(DeclarationKind::Gravity)
                .revision()
                .number(),
            4
        );
        assert_eq!(
            final_snapshot
                .output(DeclarationKind::Gravity)
                .parent()
                .expect("parent")
                .number(),
            3
        );
        assert_eq!(
            final_snapshot
                .output(DeclarationKind::Evidence)
                .revision()
                .number(),
            1
        );
        assert!(
            created
                .output(DeclarationKind::Evidence)
                .revision()
                .number()
                == 1
        );
        (owner, session)
    }

    let (owner1, session1) = run_history(true);
    let (owner2, session2) = run_history(false);
    assert_eq!(
        owner1.get_current(session1).expect("current"),
        owner2.get_current(session2).expect("current")
    );
    for owner_session in [(&owner1, session1), (&owner2, session2)] {
        let (owner, session) = owner_session;
        for (kind, number, expected) in [
            (
                DeclarationKind::Orientation,
                2,
                Err(DomainError::RevisionReleased),
            ),
            (
                DeclarationKind::Orientation,
                3,
                Err(DomainError::RevisionReleased),
            ),
            (DeclarationKind::Orientation, 4, Ok(())),
            (
                DeclarationKind::Orientation,
                5,
                Err(DomainError::UnknownRevision),
            ),
            (
                DeclarationKind::Gravity,
                2,
                Err(DomainError::RevisionReleased),
            ),
            (
                DeclarationKind::Gravity,
                3,
                Err(DomainError::RevisionReleased),
            ),
            (DeclarationKind::Gravity, 4, Ok(())),
            (
                DeclarationKind::Gravity,
                5,
                Err(DomainError::UnknownRevision),
            ),
            (
                DeclarationKind::Evidence,
                2,
                Err(DomainError::UnknownRevision),
            ),
        ] {
            let revision = RevisionId::new(session, kind, number).expect("revision ID");
            match owner.get_output(session, revision) {
                Ok(outcome) => {
                    assert!(
                        expected.is_ok(),
                        "unexpected current output {kind:?} {number}"
                    );
                    assert_eq!(outcome.output().revision(), revision);
                    assert_eq!(outcome.snapshot().output(kind).revision(), revision);
                }
                Err(error) => assert_eq!(Err(error), expected),
            }
        }
    }

    let mut owner = SessionOwner::new();
    let (session, created) = create_session(&mut owner);
    let after_orientation = owner
        .set_orientation(session, 1, Orientation::Unknown)
        .expect("orientation")
        .snapshot()
        .clone();
    assert_eq!(
        after_orientation
            .output(DeclarationKind::Orientation)
            .revision()
            .number(),
        2
    );
    assert_eq!(
        after_orientation
            .output(DeclarationKind::Evidence)
            .revision(),
        created.output(DeclarationKind::Evidence).revision()
    );
    let after_source = declare_source(&mut owner, session, 2);
    assert_eq!(
        after_source
            .output(DeclarationKind::Evidence)
            .revision()
            .number(),
        2
    );
    assert_eq!(
        after_source
            .output(DeclarationKind::Evidence)
            .parent()
            .expect("parent")
            .number(),
        1
    );
    assert_eq!(
        after_source.output(DeclarationKind::Orientation).revision(),
        after_orientation
            .output(DeclarationKind::Orientation)
            .revision()
    );
    assert_eq!(
        after_source.output(DeclarationKind::Gravity).revision(),
        created.output(DeclarationKind::Gravity).revision()
    );
    let current = owner
        .get_output(
            session,
            RevisionId::new(session, DeclarationKind::Orientation, 2).expect("revision"),
        )
        .expect("current output");
    assert_eq!(current.change(), DeclarationKind::Orientation);
    assert_eq!(
        current.output().revision(),
        after_source.output(DeclarationKind::Orientation).revision()
    );
    assert_eq!(current.snapshot(), &after_source);
    assert_eq!(
        owner.get_output(
            session,
            RevisionId::new(session, DeclarationKind::Orientation, 1).expect("revision")
        ),
        Err(DomainError::RevisionReleased)
    );
    assert_eq!(
        owner.get_output(
            session,
            RevisionId::new(session_id(999), DeclarationKind::Orientation, 2).expect("revision")
        ),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(
        RevisionId::new(session, DeclarationKind::Orientation, 0),
        Err(DomainError::InvalidValue)
    );
}

#[test]
fn capacities_dependent_removal_and_non_reuse() {
    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let mut revision = 1;
    let mut snapshot = owner.get_current(session).expect("current");
    for index in 1..=8 {
        snapshot = owner
            .declare_source(
                session,
                revision,
                SourceKind::Synthetic,
                &format!("source-{index}"),
            )
            .expect("source")
            .snapshot()
            .clone();
        revision += 1;
    }
    let capacity_before = snapshot.clone();
    assert_eq!(
        owner.declare_source(session, revision, SourceKind::RecordedVideo, "source-9"),
        Err(DomainError::SourceCapacity)
    );
    assert_eq!(
        owner.get_current(session).expect("current"),
        capacity_before
    );
    let removed_source = evidence(&snapshot).sources()[0].source_id();
    owner
        .remove_source(session, revision, removed_source)
        .expect("remove source");
    revision += 1;
    snapshot = owner
        .declare_source(session, revision, SourceKind::RecordedVideo, "source-9")
        .expect("replacement source")
        .snapshot()
        .clone();
    assert_eq!(
        evidence(&snapshot)
            .sources()
            .last()
            .expect("source")
            .source_id(),
        source_id(9)
    );
    assert!(
        evidence(&snapshot)
            .sources()
            .iter()
            .all(|source| source.source_id() != removed_source)
    );

    let mut frame_owner = SessionOwner::new();
    let (frame_session, _) = create_session(&mut frame_owner);
    let mut snapshot = declare_source(&mut frame_owner, frame_session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();
    let mut frame_revision = 2;
    for sequence in 1..=128_u64 {
        snapshot = declare_frame(
            &mut frame_owner,
            frame_session,
            frame_revision,
            source,
            sequence,
            sequence as i64,
            4,
            3,
        );
        frame_revision += 1;
    }
    assert_eq!(evidence(&snapshot).frames().len(), 128);
    let frame_capacity_before = snapshot.clone();
    assert_eq!(
        frame_owner.declare_frame(frame_session, frame_revision, source, 129, 0, 4, 3),
        Err(DomainError::FrameCapacity)
    );
    assert_eq!(
        frame_owner.get_current(frame_session).expect("current"),
        frame_capacity_before
    );
    let removed_frame = FrameId::new(source, 1).expect("frame ID");
    frame_owner
        .remove_frame(frame_session, frame_revision, removed_frame)
        .expect("remove frame");
    frame_revision += 1;
    snapshot = declare_frame(
        &mut frame_owner,
        frame_session,
        frame_revision,
        source,
        129,
        0,
        4,
        3,
    );
    frame_revision += 1;
    assert_eq!(evidence(&snapshot).frames().len(), 128);
    assert!(
        evidence(&snapshot)
            .frames()
            .iter()
            .all(|frame| frame.frame_id() != removed_frame)
    );
    assert_eq!(
        frame_owner.declare_frame(frame_session, frame_revision, source, 1, 0, 4, 3),
        Err(DomainError::StaleFrameSequence)
    );

    let mut obs_owner = SessionOwner::new();
    let (obs_session, _) = create_session(&mut obs_owner);
    let snapshot = declare_source(&mut obs_owner, obs_session, 1);
    let source = evidence(&snapshot).sources()[0].source_id();
    declare_frame(&mut obs_owner, obs_session, 2, source, 1, 0, 4, 3);
    let frame = FrameId::new(source, 1).expect("frame ID");
    let mut obs_revision = 3;
    let mut obs_snapshot = declare_observation(
        &mut obs_owner,
        obs_session,
        obs_revision,
        frame,
        Region::new(0, 0, 1, 1).expect("region"),
    );
    obs_revision += 1;
    for _ in 1..512 {
        obs_snapshot = declare_observation(
            &mut obs_owner,
            obs_session,
            obs_revision,
            frame,
            Region::new(0, 0, 1, 1).expect("region"),
        );
        obs_revision += 1;
    }
    assert_eq!(evidence(&obs_snapshot).observations().len(), 512);
    let obs_capacity_before = obs_snapshot.clone();
    assert_eq!(
        obs_owner.declare_observation(
            obs_session,
            obs_revision,
            frame,
            Region::new(0, 0, 1, 1).expect("region")
        ),
        Err(DomainError::ObservationCapacity)
    );
    assert_eq!(
        obs_owner.get_current(obs_session).expect("current"),
        obs_capacity_before
    );
    obs_owner
        .remove_observation(obs_session, obs_revision, observation_id(1))
        .expect("remove obs");
    obs_revision += 1;
    obs_snapshot = declare_observation(
        &mut obs_owner,
        obs_session,
        obs_revision,
        frame,
        Region::new(0, 0, 1, 1).expect("region"),
    );
    obs_revision += 1;
    assert_eq!(evidence(&obs_snapshot).observations().len(), 512);
    assert_eq!(
        evidence(&obs_snapshot)
            .observations()
            .last()
            .expect("obs")
            .observation_id(),
        observation_id(513)
    );
    assert_eq!(
        obs_owner.remove_observation(obs_session, obs_revision, observation_id(1)),
        Err(DomainError::ReleasedObservation)
    );
    assert_eq!(
        obs_owner.remove_observation(obs_session, obs_revision, observation_id(999)),
        Err(DomainError::UnknownObservation)
    );
    assert_eq!(
        obs_owner.remove_frame(obs_session, obs_revision, frame),
        Err(DomainError::ReferenceInUse)
    );
}

#[test]
fn replacement_disposal_and_caller_owned_history() {
    let mut owner = SessionOwner::new();
    let (first_session, first_snapshot) = create_session(&mut owner);
    assert_eq!(first_snapshot.session_id(), first_session);
    assert_eq!(owner.create(), Err(DomainError::ActiveSession));
    let after_source = declare_source(&mut owner, first_session, 1);
    let after_orientation = owner
        .set_orientation(
            first_session,
            2,
            Orientation::Declared {
                scene: scene_reference(),
                up: [0.0, 1.0, 0.0],
                forward: [0.0, 0.0, 1.0],
                origin: Origin::UserDeclared,
            },
        )
        .expect("orientation")
        .snapshot()
        .clone();
    assert_eq!(
        owner.dispose(first_session, 2),
        Err(DomainError::StaleRevision)
    );
    assert_eq!(
        owner.replace(first_session, 2),
        Err(DomainError::StaleRevision)
    );
    assert_eq!(
        owner.dispose(session_id(999), 3),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(
        owner.replace(session_id(999), 3),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(
        owner.get_current(first_session).expect("current"),
        after_orientation
    );

    let weak_outputs: Vec<_> = after_orientation
        .outputs()
        .iter()
        .map(|output| output.weak())
        .collect();
    let disposed = owner.dispose(first_session, 3).expect("dispose");
    assert_eq!(disposed.disposed_session_id(), first_session);
    assert_eq!(disposed.session_revision(), 3);
    assert_eq!(
        owner.get_current(first_session),
        Err(DomainError::NoActiveSession)
    );
    assert_eq!(
        owner.dispose(first_session, 3),
        Err(DomainError::NoActiveSession)
    );
    assert_eq!(
        owner.replace(first_session, 3),
        Err(DomainError::NoActiveSession)
    );
    for weak in &weak_outputs {
        assert!(
            weak.upgrade().is_some(),
            "caller strong snapshot retains all outputs"
        );
    }
    assert_eq!(
        evidence(&after_orientation).sources()[0].name(),
        "synthetic-wall"
    );
    assert_eq!(
        orientation(&after_orientation),
        &Orientation::Declared {
            scene: scene_reference(),
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            origin: Origin::UserDeclared,
        }
    );
    drop(first_snapshot);
    drop(after_source);
    drop(after_orientation);
    for weak in &weak_outputs {
        assert!(
            weak.upgrade().is_none(),
            "old outputs release after dropping strong values"
        );
    }

    let (second_session, second_snapshot) = create_session(&mut owner);
    assert!(second_session.get() > first_session.get());
    assert_eq!(second_snapshot.session_revision(), 1);
    assert_eq!(second_snapshot.outputs()[0].revision().number(), 1);
    assert_eq!(second_snapshot.outputs()[0].parent(), None);
    assert_eq!(owner.create(), Err(DomainError::ActiveSession));

    let old_weak: Vec<_> = second_snapshot
        .outputs()
        .iter()
        .map(|output| output.weak())
        .collect();
    let after_second_source = declare_source(&mut owner, second_session, 1);
    let after_second_source_weak = after_second_source.output(DeclarationKind::Evidence).weak();
    let replaced = owner.replace(second_session, 2).expect("replace");
    assert_eq!(replaced.replaced_session_id(), second_session);
    let replacement_snapshot = replaced.snapshot().clone();
    drop(replaced);
    assert!(replacement_snapshot.session_id().get() > second_session.get());
    assert_eq!(replacement_snapshot.session_revision(), 1);
    assert_eq!(replacement_snapshot.outputs()[0].revision().number(), 1);
    assert_eq!(replacement_snapshot.outputs()[0].parent(), None);
    assert_eq!(
        owner.get_current(second_session),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(
        owner.dispose(second_session, 1),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(
        owner.replace(second_session, 1),
        Err(DomainError::SessionMismatch)
    );
    assert_eq!(owner.create(), Err(DomainError::ActiveSession));
    assert!(
        after_second_source
            .output(DeclarationKind::Evidence)
            .weak()
            .upgrade()
            .is_some()
    );
    assert!(evidence(&after_second_source).sources()[0].source_id() == source_id(1));
    assert!(old_weak.iter().all(|weak| weak.upgrade().is_some()));
    drop(after_second_source);
    assert!(after_second_source_weak.upgrade().is_none());
    drop(second_snapshot);
    for weak in old_weak {
        assert!(weak.upgrade().is_none());
    }
    let new_session = replacement_snapshot.session_id();
    let new_weak: Vec<_> = replacement_snapshot
        .outputs()
        .iter()
        .map(|output| output.weak())
        .collect();
    assert!(new_weak.iter().all(|weak| weak.upgrade().is_some()));
    let disposed = owner.dispose(new_session, 1).expect("dispose replacement");
    assert_eq!(disposed.disposed_session_id(), new_session);
    assert_eq!(disposed.session_revision(), 1);
    assert!(new_weak.iter().all(|weak| weak.upgrade().is_some()));
    assert_eq!(replacement_snapshot.session_revision(), 1);
    drop(replacement_snapshot);
    for weak in new_weak {
        assert!(weak.upgrade().is_none());
    }
}

#[test]
fn protocol_request_id_and_high_water_contract() {
    let mut handler = ProtocolHandler::new();
    let first = OperationRequest::new(RequestId::first(), analysis::protocol::CommandDto::Create);
    let first_text = serde_json::to_string(&first).expect("request");
    let response = handler.handle(&first_text).expect("accepted");
    let parsed: AcceptedResponse = serde_json::from_str(&response).expect("accepted");
    assert_eq!(parsed.operation, analysis::protocol::Operation::Create);
    let state = handler.owner().get_current(session_id(1)).expect("session");

    let malformed =
        r#"{"type":"operation","requestId":2,"command":{"operation":"create","extra":true}}"#;
    let rejected = handler.handle(malformed).expect("rejected");
    let parsed_rejected: RejectedResponse = serde_json::from_str(&rejected).expect("rejected");
    assert_eq!(parsed_rejected.code, ErrorCode::InvalidRequest);
    assert_eq!(
        parsed_rejected.operation,
        Some(analysis::protocol::Operation::Create)
    );
    assert_eq!(parsed_rejected.session_id.as_deref(), Some("1"));
    assert_eq!(parsed_rejected.current_revision.as_deref(), Some("1"));
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("session"),
        state
    );

    let duplicate = r#"{"type":"operation","requestId":2,"command":{"operation":"get-current","sessionId":"1"}}"#;
    let parsed: RejectedResponse =
        serde_json::from_str(&handler.handle(duplicate).expect("duplicate")).expect("rejected");
    assert_eq!(parsed.code, ErrorCode::DuplicateRequest);
    assert_eq!(parsed.operation, None);
    let stale = r#"{"type":"operation","requestId":1,"command":{"operation":"get-current","sessionId":"1"}}"#;
    let parsed: RejectedResponse =
        serde_json::from_str(&handler.handle(stale).expect("stale")).expect("rejected");
    assert_eq!(parsed.code, ErrorCode::StaleRequest);
    assert_eq!(parsed.operation, None);
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("session"),
        state
    );

    let mut fresh = ProtocolHandler::new();
    for fatal_text in [
        "{",
        "[]",
        r#""text""#,
        r#"{"type":"create","requestId":1,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":0,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":-1,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":1.5,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":"1","command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":null,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":9007199254740992,"command":{"operation":"create"}}"#,
    ] {
        assert!(
            fresh.handle(fatal_text).is_err(),
            "expected fatal for {fatal_text}"
        );
    }
    assert_eq!(
        fresh.owner().get_current(session_id(1)),
        Err(DomainError::NoActiveSession)
    );
    let create = serde_json::to_string(&OperationRequest::new(
        RequestId::first(),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("request");
    assert!(fresh.handle(&create).is_ok());

    let mut bounded = ProtocolHandler::new();
    let base = serde_json::to_string(&OperationRequest::new(
        RequestId::new(1).expect("request ID"),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("request");
    let padding = MAX_REQUEST_BYTES - base.len();
    let exact = format!("{}{}", base, " ".repeat(padding));
    assert_eq!(exact.len(), MAX_REQUEST_BYTES);
    assert!(bounded.handle(&exact).is_ok());
    let oversized = format!("{} ", exact);
    assert!(bounded.handle(&oversized).is_err());
    let next = serde_json::to_string(&OperationRequest::new(
        RequestId::new(2).expect("request ID"),
        analysis::protocol::CommandDto::GetCurrent {
            session_id: "1".to_owned(),
        },
    ))
    .expect("request");
    assert!(bounded.handle(&next).is_ok());

    let mut ceiling = ProtocolHandler::new();
    let max_request = serde_json::to_string(&OperationRequest::new(
        RequestId::new(MAX_REQUEST_ID).expect("max request ID"),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("max request");
    let accepted = ceiling.handle(&max_request).expect("max request accepted");
    let parsed: AcceptedResponse = serde_json::from_str(&accepted).expect("accepted");
    assert_eq!(parsed.request_id.get(), MAX_REQUEST_ID);
    let duplicate = ceiling.handle(&max_request).expect("duplicate");
    let parsed: RejectedResponse = serde_json::from_str(&duplicate).expect("rejected");
    assert_eq!(parsed.code, ErrorCode::DuplicateRequest);
    let lower = serde_json::to_string(&OperationRequest::new(
        RequestId::new(MAX_REQUEST_ID - 1).expect("request ID"),
        analysis::protocol::CommandDto::GetCurrent {
            session_id: "1".to_owned(),
        },
    ))
    .expect("lower request");
    let parsed: RejectedResponse =
        serde_json::from_str(&ceiling.handle(&lower).expect("stale")).expect("rejected");
    assert_eq!(parsed.code, ErrorCode::StaleRequest);
    let above = format!(
        r#"{{"type":"operation","requestId":{},"command":{{"operation":"get-current","sessionId":"1"}}}}"#,
        MAX_REQUEST_ID + 1
    );
    assert!(ceiling.handle(&above).is_err());
    assert!(RequestId::new(MAX_REQUEST_ID).expect("max").next().is_err());
    assert_eq!(
        RequestId::new(MAX_REQUEST_ID - 1)
            .expect("previous")
            .next()
            .expect("next")
            .get(),
        MAX_REQUEST_ID
    );
}

#[test]
fn protocol_fatal_envelopes_preserve_request_ids_and_domain_state() {
    let create = serde_json::to_string(&OperationRequest::new(
        RequestId::first(),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("create request");
    let valid_same_id = r#"{"type":"operation","requestId":2,"command":{"operation":"get-current","sessionId":"1"}}"#;
    for fatal_text in [
        r#"{"type":"operation","requestId":2.0,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":2e0,"command":{"operation":"create"}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"set-nominal-scale","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"sceneUnitsPerNominalUnit":1e400}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"set-nominal-scale","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"sceneUnitsPerNominalUnit":-1e400}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"set-orientation","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"up":[0,1e400,0],"forward":[0,0,1],"origin":"user-declared"}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"set-gravity","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"down":[0,-1e400,0],"origin":"user-declared"}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"set-body-profile","sessionId":"1","expectedRevision":"1","input":{"status":"declared","scene":{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"},"shoulderWidth":1e400,"hipWidth":0.3,"torsoLength":0.5,"armReach":0.7,"legReach":0.9,"centerOfMassAboveHip":0.1}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"declare-frame","sessionId":"1","expectedRevision":"1","input":{"sourceId":"1","sourceSequence":"1","timestampMicroseconds":"0","width":1e400,"height":1}}}"#,
    ] {
        let mut handler = ProtocolHandler::new();
        assert!(handler.handle(&create).is_ok());
        let before = handler.owner().get_current(session_id(1)).expect("state");
        assert!(
            handler.handle(fatal_text).is_err(),
            "expected fatal envelope for {fatal_text}"
        );
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
        let accepted = handler
            .handle(valid_same_id)
            .expect("same ID remains usable");
        let parsed: AcceptedResponse = serde_json::from_str(&accepted).expect("accepted");
        assert_eq!(parsed.request_id.get(), 2);
        let duplicate: RejectedResponse =
            serde_json::from_str(&handler.handle(valid_same_id).expect("duplicate"))
                .expect("rejected");
        assert_eq!(duplicate.code, ErrorCode::DuplicateRequest);
        let stale_text = r#"{"type":"operation","requestId":1,"command":{"operation":"get-current","sessionId":"1"}}"#;
        let stale: RejectedResponse =
            serde_json::from_str(&handler.handle(stale_text).expect("stale")).expect("rejected");
        assert_eq!(stale.code, ErrorCode::StaleRequest);
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
    }

    let mut handler = ProtocolHandler::new();
    assert!(handler.handle(&create).is_ok());
    let before = handler.owner().get_current(session_id(1)).expect("state");
    for (request_id, ratio) in [(2, "0"), (3, "-1")] {
        let text = format!(
            r#"{{"type":"operation","requestId":{request_id},"command":{{"operation":"set-nominal-scale","sessionId":"1","expectedRevision":"1","input":{{"status":"declared","scene":{{"binding":"deferred","sceneId":"scene-1","revision":"rev-1"}},"sceneUnitsPerNominalUnit":{ratio}}}}}}}"#
        );
        let response = handler.handle(&text).expect("identified domain rejection");
        let parsed: RejectedResponse = serde_json::from_str(&response).expect("rejected");
        assert_eq!(parsed.code, ErrorCode::InvalidValue);
        assert_eq!(parsed.request_id.get(), request_id);
        assert_eq!(
            parsed.operation,
            Some(analysis::protocol::Operation::SetNominalScale)
        );
        assert_eq!(parsed.session_id.as_deref(), Some("1"));
        assert_eq!(parsed.current_revision.as_deref(), Some("1"));
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
        let replay: RejectedResponse =
            serde_json::from_str(&handler.handle(&text).expect("duplicate")).expect("rejected");
        assert_eq!(replay.code, ErrorCode::DuplicateRequest);
    }
    let stale_text = r#"{"type":"operation","requestId":1,"command":{"operation":"get-current","sessionId":"1"}}"#;
    let stale: RejectedResponse =
        serde_json::from_str(&handler.handle(stale_text).expect("stale")).expect("rejected");
    assert_eq!(stale.code, ErrorCode::StaleRequest);
    let valid_text = r#"{"type":"operation","requestId":4,"command":{"operation":"get-current","sessionId":"1"}}"#;
    assert!(handler.handle(valid_text).is_ok());
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );
}

#[test]
fn native_deferred_latest_opaque_identifiers_preserve_exact_revisions() {
    let mut owner = SessionOwner::new();
    let (session, created) = create_session(&mut owner);
    let scene_id = SceneId::parse("latest").expect("opaque scene ID");
    let scene_revision = DeferredRevision::parse("rev-scene").expect("exact scene revision");
    let orientation_value = Orientation::Declared {
        scene: SceneReference::new(scene_id.clone(), scene_revision.clone()),
        up: [0.0, 1.0, 0.0],
        forward: [0.0, 0.0, 1.0],
        origin: Origin::UserDeclared,
    };
    let after_orientation = owner
        .set_orientation(session, 1, orientation_value.clone())
        .expect("scene latest accepted")
        .snapshot()
        .clone();
    assert_eq!(created.session_revision(), 1);
    assert_eq!(after_orientation.session_revision(), 2);
    match orientation(&after_orientation) {
        Orientation::Declared { scene, .. } => {
            assert_eq!(scene.scene_id(), &scene_id);
            assert_eq!(scene.scene_id().as_str(), "latest");
            assert_eq!(scene.revision(), &scene_revision);
            assert_eq!(scene.revision().as_str(), "rev-scene");
            assert_ne!(scene.revision().as_str(), "latest");
        }
        other => panic!("unexpected orientation {other:?}"),
    }

    let route_id = RouteId::parse("latest").expect("opaque route ID");
    let route_revision = DeferredRevision::parse("rev-route").expect("exact route revision");
    let hold_id = HoldId::parse("latest").expect("opaque hold ID");
    assert_ne!(scene_revision, route_revision);
    let boundaries_value = RouteBoundaries {
        route: Some(RouteReference::new(
            route_id.clone(),
            route_revision.clone(),
        )),
        start: Start::Declared(StartLimbs {
            left_hand: vec![Contact::Hold(hold_id.clone())],
            right_hand: vec![Contact::OffWall],
            left_foot: vec![Contact::OffWall],
            right_foot: vec![Contact::OffWall],
        }),
        goal: Goal::Unresolved,
    };
    let after_boundaries = owner
        .set_route_boundaries(session, 2, boundaries_value.clone())
        .expect("route and hold latest accepted")
        .snapshot()
        .clone();
    assert_eq!(after_boundaries.session_revision(), 3);
    let boundaries = route_boundaries(&after_boundaries);
    let route = boundaries.route.as_ref().expect("deferred route");
    assert_eq!(route.route_id(), &route_id);
    assert_eq!(route.route_id().as_str(), "latest");
    assert_eq!(route.revision(), &route_revision);
    assert_eq!(route.revision().as_str(), "rev-route");
    assert_ne!(route.revision().as_str(), "latest");
    match &boundaries.start {
        Start::Declared(limbs) => match &limbs.left_hand[0] {
            Contact::Hold(contact_id) => {
                assert_eq!(contact_id, &hold_id);
                assert_eq!(contact_id.as_str(), "latest");
            }
            other => panic!("unexpected contact {other:?}"),
        },
        other => panic!("unexpected start {other:?}"),
    }
    assert_eq!(boundaries, &boundaries_value);
    assert_eq!(orientation(&after_boundaries), &orientation_value);
    assert_eq!(
        DeferredRevision::parse("latest"),
        Err(DomainError::InvalidValue)
    );
    assert_eq!(
        owner.get_current(session).expect("current"),
        after_boundaries
    );
}

#[test]
fn protocol_deferred_latest_alias_rejections_preserve_state_and_consume_requests() {
    fn send_raw(handler: &mut ProtocolHandler, request_id: u64, command: Value) -> (String, Value) {
        let text =
            json!({"type": "operation", "requestId": request_id, "command": command}).to_string();
        let response = handler.handle(&text).expect("identified response");
        let value: Value = serde_json::from_str(&response).expect("response JSON");
        (text, value)
    }

    let mut handler = ProtocolHandler::new();
    let create = serde_json::to_string(&OperationRequest::new(
        RequestId::first(),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("create request");
    assert!(handler.handle(&create).is_ok());
    let (_, source) = send_raw(
        &mut handler,
        2,
        json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": "source"}}),
    );
    assert_eq!(source["sessionRevision"], "2");
    let (_, frame) = send_raw(
        &mut handler,
        3,
        json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "2", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "0", "width": 4, "height": 3}}),
    );
    assert_eq!(frame["sessionRevision"], "3");
    let (_, observation) = send_raw(
        &mut handler,
        4,
        json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "3", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0, "y": 0, "width": 1, "height": 1}}}),
    );
    assert_eq!(observation["sessionRevision"], "4");

    let scene_latest = json!({"binding": "deferred", "sceneId": "latest", "revision": "rev-scene"});
    let declared_orientation = json!({"status": "declared", "scene": scene_latest, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"});
    let (_, orientation_response) = send_raw(
        &mut handler,
        5,
        json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "4", "input": declared_orientation}),
    );
    assert_eq!(orientation_response["type"], "accepted");
    assert_eq!(orientation_response["sessionRevision"], "5");
    let orientation_declaration =
        &orientation_response["result"]["snapshot"]["outputs"][1]["declaration"];
    assert_eq!(orientation_declaration["kind"], "orientation");
    assert_eq!(orientation_declaration["status"], "declared");
    assert_eq!(orientation_declaration["scene"], scene_latest);

    let route_latest = json!({"binding": "deferred", "routeId": "latest", "revision": "rev-route"});
    let start_latest = json!({"status": "declared", "limbs": {"leftHand": [{"kind": "hold", "holdId": "latest"}], "rightHand": [{"kind": "off-wall"}], "leftFoot": [{"kind": "off-wall"}], "rightFoot": [{"kind": "off-wall"}]}});
    let (_, route_response) = send_raw(
        &mut handler,
        6,
        json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "5", "input": {"route": route_latest, "start": start_latest, "goal": {"status": "unresolved"}}}),
    );
    assert_eq!(route_response["type"], "accepted");
    assert_eq!(route_response["sessionRevision"], "6");
    let route_declaration = &route_response["result"]["snapshot"]["outputs"][5]["declaration"];
    assert_eq!(route_declaration["kind"], "route-boundaries");
    assert_eq!(route_declaration["route"], route_latest);
    assert_eq!(route_declaration["start"], start_latest);

    let before = handler.owner().get_current(session_id(1)).expect("state");
    let scene_revision_latest =
        json!({"binding": "deferred", "sceneId": "latest", "revision": "latest"});
    let (invalid_scene_text, invalid_scene) = send_raw(
        &mut handler,
        7,
        json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "6", "input": {"status": "declared", "scene": scene_revision_latest, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"}}),
    );
    assert_eq!(invalid_scene["type"], "rejected");
    assert_eq!(invalid_scene["requestId"], 7);
    assert_eq!(invalid_scene["code"], "invalid-value");
    assert_eq!(invalid_scene["operation"], "set-orientation");
    assert_eq!(invalid_scene["sessionId"], "1");
    assert_eq!(invalid_scene["currentRevision"], "6");
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );
    let duplicate_scene: RejectedResponse =
        serde_json::from_str(&handler.handle(&invalid_scene_text).expect("duplicate"))
            .expect("rejected");
    assert_eq!(duplicate_scene.code, ErrorCode::DuplicateRequest);
    assert_eq!(duplicate_scene.request_id.get(), 7);
    assert_eq!(duplicate_scene.operation, None);
    assert_eq!(duplicate_scene.session_id.as_deref(), Some("1"));
    assert_eq!(duplicate_scene.current_revision.as_deref(), Some("6"));
    let (_, stale_scene) = send_raw(
        &mut handler,
        5,
        json!({"operation": "get-current", "sessionId": "1"}),
    );
    assert_eq!(stale_scene["code"], "stale-request");
    assert_eq!(stale_scene["operation"], Value::Null);
    assert_eq!(stale_scene["sessionId"], "1");
    assert_eq!(stale_scene["currentRevision"], "6");
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );

    let route_revision_latest =
        json!({"binding": "deferred", "routeId": "latest", "revision": "latest"});
    let (invalid_route_text, invalid_route) = send_raw(
        &mut handler,
        8,
        json!({"operation": "set-route-boundaries", "sessionId": "1", "expectedRevision": "6", "input": {"route": route_revision_latest, "start": {"status": "unresolved"}, "goal": {"status": "unresolved"}}}),
    );
    assert_eq!(invalid_route["type"], "rejected");
    assert_eq!(invalid_route["requestId"], 8);
    assert_eq!(invalid_route["code"], "invalid-value");
    assert_eq!(invalid_route["operation"], "set-route-boundaries");
    assert_eq!(invalid_route["sessionId"], "1");
    assert_eq!(invalid_route["currentRevision"], "6");
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );
    let duplicate_route: RejectedResponse =
        serde_json::from_str(&handler.handle(&invalid_route_text).expect("duplicate"))
            .expect("rejected");
    assert_eq!(duplicate_route.code, ErrorCode::DuplicateRequest);
    assert_eq!(duplicate_route.request_id.get(), 8);
    assert_eq!(duplicate_route.operation, None);
    let (_, stale_route) = send_raw(
        &mut handler,
        7,
        json!({"operation": "get-current", "sessionId": "1"}),
    );
    assert_eq!(stale_route["code"], "stale-request");
    assert_eq!(stale_route["operation"], Value::Null);
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );

    let (_, evidence_output) = send_raw(
        &mut handler,
        9,
        json!({"operation": "get-output", "sessionId": "1", "revision": {"sessionId": "1", "kind": "evidence", "number": "4"}}),
    );
    assert_eq!(evidence_output["type"], "accepted");
    assert_eq!(evidence_output["result"]["kind"], "output");
    assert_eq!(
        evidence_output["result"]["output"]["revision"]["number"],
        "4"
    );
    assert_eq!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );

    let (_, gravity) = send_raw(
        &mut handler,
        10,
        json!({"operation": "set-gravity", "sessionId": "1", "expectedRevision": "6", "input": {"status": "unknown"}}),
    );
    assert_eq!(gravity["type"], "accepted");
    assert_eq!(gravity["sessionRevision"], "7");
    assert_eq!(
        gravity["result"]["snapshot"]["outputs"][2]["revision"]["number"],
        "2"
    );
    assert_eq!(
        gravity["result"]["snapshot"]["outputs"][0]["revision"]["number"],
        "4"
    );
    assert_eq!(
        gravity["result"]["snapshot"]["outputs"][1]["revision"]["number"],
        "2"
    );
    assert_eq!(
        gravity["result"]["snapshot"]["outputs"][5]["revision"]["number"],
        "2"
    );

    let (_, next_observation) = send_raw(
        &mut handler,
        11,
        json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "7", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 0, "y": 0, "width": 1, "height": 1}}}),
    );
    assert_eq!(next_observation["type"], "accepted");
    assert_eq!(next_observation["sessionRevision"], "8");
    let observations =
        &next_observation["result"]["snapshot"]["outputs"][0]["declaration"]["observations"];
    assert_eq!(observations.as_array().expect("observations").len(), 2);
    assert_eq!(observations[1]["observationId"], "2");
    assert_eq!(
        observations[1]["frameId"],
        json!({"sourceId": "1", "sourceSequence": "1"})
    );
    assert_eq!(
        observations[1]["region"],
        json!({"x": 0, "y": 0, "width": 1, "height": 1})
    );
}

#[test]
fn source_names_validate_unicode_scalars_and_utf8_boundaries() {
    let mut owner = SessionOwner::new();
    let (session, _) = create_session(&mut owner);
    let international = "international-岩-😀-é".to_owned();
    let two_byte = "é".repeat(128);
    let four_byte = "😀".repeat(64);
    let over_two = format!("{}a", "é".repeat(128));
    let over_four = format!("{}a", "😀".repeat(64));
    let over_two_more = "é".repeat(129);
    let over_four_more = "😀".repeat(65);
    assert_eq!(two_byte.len(), 256);
    assert_eq!(two_byte.chars().count(), 128);
    assert_eq!(four_byte.len(), 256);
    assert_eq!(four_byte.chars().count(), 64);
    assert_eq!(over_two.len(), 257);
    assert_eq!(over_four.len(), 257);
    assert_eq!(over_two_more.len(), 258);
    assert_eq!(over_four_more.len(), 260);

    let mut revision = 1;
    for (expected_id, name) in [
        (1_u64, international.clone()),
        (2, two_byte.clone()),
        (3, four_byte.clone()),
    ] {
        let snapshot = owner
            .declare_source(session, revision, SourceKind::Synthetic, &name)
            .expect("valid Unicode source name")
            .snapshot()
            .clone();
        revision += 1;
        assert_eq!(snapshot.session_revision(), revision);
        let sources = evidence(&snapshot).sources();
        assert_eq!(sources.len(), expected_id as usize);
        let source = sources.last().expect("source");
        assert_eq!(source.source_id(), source_id(expected_id));
        assert_eq!(source.name(), name);
        assert!(!source.name().contains('\u{FFFD}'));
    }
    let before = owner.get_current(session).expect("current");
    for invalid in [
        "",
        over_two.as_str(),
        over_four.as_str(),
        over_two_more.as_str(),
        over_four_more.as_str(),
    ] {
        assert_eq!(
            owner.declare_source(session, revision, SourceKind::Synthetic, invalid),
            Err(DomainError::InvalidValue)
        );
        assert_eq!(owner.get_current(session).expect("current"), before);
    }
    let after_valid = owner
        .declare_source(session, revision, SourceKind::Synthetic, "next")
        .expect("next valid source")
        .snapshot()
        .clone();
    assert_eq!(after_valid.session_revision(), revision + 1);
    let sources = evidence(&after_valid).sources();
    assert_eq!(sources.len(), 4);
    assert_eq!(sources[3].source_id(), source_id(4));
}

#[test]
fn protocol_source_names_enforce_unicode_scalars_and_utf8_byte_boundaries() {
    fn send_command(
        handler: &mut ProtocolHandler,
        request_id: u64,
        command: Value,
    ) -> (String, Value) {
        let text =
            json!({"type": "operation", "requestId": request_id, "command": command}).to_string();
        let response = handler.handle(&text).expect("identified response");
        let value: Value = serde_json::from_str(&response).expect("response JSON");
        (text, value)
    }

    let international = "international-岩-😀-é".to_owned();
    let two_byte = "é".repeat(128);
    let four_byte = "😀".repeat(64);
    let over_two = format!("{}a", "é".repeat(128));
    let over_four = format!("{}a", "😀".repeat(64));
    let fatal_cases = [
        r#"{"type":"operation","requestId":2,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"\ud800"}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"\udc00"}}}"#,
        r#"{"type":"operation","requestId":2,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"1","input":{"kind":"synthetic","name":"ok\ud800bad"}}}"#,
    ];
    let create = serde_json::to_string(&OperationRequest::new(
        RequestId::first(),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("create request");
    let valid_same_id = r#"{"type":"operation","requestId":2,"command":{"operation":"get-current","sessionId":"1"}}"#;
    for fatal_text in fatal_cases {
        let mut handler = ProtocolHandler::new();
        assert!(handler.handle(&create).is_ok());
        let before = handler.owner().get_current(session_id(1)).expect("state");
        assert!(
            handler.handle(fatal_text).is_err(),
            "expected fatal encoding fault for {fatal_text}"
        );
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
        let accepted = handler
            .handle(valid_same_id)
            .expect("same numeric request ID remains usable");
        let parsed: AcceptedResponse = serde_json::from_str(&accepted).expect("accepted");
        assert_eq!(parsed.request_id.get(), 2);
        let duplicate: RejectedResponse =
            serde_json::from_str(&handler.handle(valid_same_id).expect("duplicate"))
                .expect("rejected");
        assert_eq!(duplicate.code, ErrorCode::DuplicateRequest);
        let stale_text = r#"{"type":"operation","requestId":1,"command":{"operation":"get-current","sessionId":"1"}}"#;
        let stale: RejectedResponse =
            serde_json::from_str(&handler.handle(stale_text).expect("stale")).expect("rejected");
        assert_eq!(stale.code, ErrorCode::StaleRequest);
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
    }

    let mut handler = ProtocolHandler::new();
    assert!(handler.handle(&create).is_ok());
    let before = handler.owner().get_current(session_id(1)).expect("state");
    let invalid_commands = [
        (
            2,
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": ""}}),
            ErrorCode::InvalidValue,
        ),
        (
            3,
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": 1}}),
            ErrorCode::InvalidRequest,
        ),
        (
            4,
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": over_two}}),
            ErrorCode::InvalidValue,
        ),
        (
            5,
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": over_four}}),
            ErrorCode::InvalidValue,
        ),
        (
            6,
            json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": "é".repeat(129)}}),
            ErrorCode::InvalidValue,
        ),
    ];
    for (request_id, command, code) in invalid_commands {
        let (text, response) = send_command(&mut handler, request_id, command);
        let rejected: RejectedResponse = serde_json::from_value(response).expect("rejected");
        assert_eq!(rejected.code, code);
        assert_eq!(rejected.request_id.get(), request_id);
        assert_eq!(
            rejected.operation,
            Some(analysis::protocol::Operation::DeclareSource)
        );
        assert_eq!(rejected.session_id.as_deref(), Some("1"));
        assert_eq!(rejected.current_revision.as_deref(), Some("1"));
        assert_eq!(
            handler.owner().get_current(session_id(1)).expect("state"),
            before
        );
        let duplicate: RejectedResponse =
            serde_json::from_str(&handler.handle(&text).expect("duplicate")).expect("rejected");
        assert_eq!(duplicate.code, ErrorCode::DuplicateRequest);
        assert_eq!(duplicate.request_id.get(), request_id);
    }

    let (_, accepted_two) = send_command(
        &mut handler,
        7,
        json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "1", "input": {"kind": "synthetic", "name": two_byte}}),
    );
    assert_eq!(accepted_two["type"], "accepted");
    assert_eq!(accepted_two["sessionRevision"], "2");
    assert_eq!(
        accepted_two["result"]["snapshot"]["outputs"][0]["declaration"]["sources"][0],
        json!({"sourceId": "1", "kind": "synthetic", "name": two_byte})
    );
    let (_, accepted_four) = send_command(
        &mut handler,
        8,
        json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "2", "input": {"kind": "synthetic", "name": four_byte}}),
    );
    assert_eq!(accepted_four["type"], "accepted");
    assert_eq!(accepted_four["sessionRevision"], "3");
    assert_eq!(
        accepted_four["result"]["snapshot"]["outputs"][0]["declaration"]["sources"][1],
        json!({"sourceId": "2", "kind": "synthetic", "name": four_byte})
    );

    let raw_pair = r#"{"type":"operation","requestId":9,"command":{"operation":"declare-source","sessionId":"1","expectedRevision":"3","input":{"kind":"recorded-video","name":"\u5ca9-\u00e9-\ud83d\ude00"}}}"#;
    let pair_response = handler.handle(raw_pair).expect("surrogate pair accepted");
    let pair_value: Value = serde_json::from_str(&pair_response).expect("response JSON");
    assert_eq!(pair_value["type"], "accepted");
    assert_eq!(pair_value["sessionRevision"], "4");
    assert_eq!(
        pair_value["result"]["snapshot"]["outputs"][0]["declaration"]["sources"][2],
        json!({"sourceId": "3", "kind": "recorded-video", "name": "岩-é-😀"})
    );
    let (_, accepted_international) = send_command(
        &mut handler,
        10,
        json!({"operation": "declare-source", "sessionId": "1", "expectedRevision": "4", "input": {"kind": "synthetic", "name": international}}),
    );
    assert_eq!(accepted_international["type"], "accepted");
    assert_eq!(accepted_international["sessionRevision"], "5");
    assert_eq!(
        accepted_international["result"]["snapshot"]["outputs"][0]["declaration"]["sources"][3],
        json!({"sourceId": "4", "kind": "synthetic", "name": international})
    );
}

#[test]
fn protocol_decimal_error_mapping_and_wire_validation() {
    fn send_rejected(
        handler: &mut ProtocolHandler,
        next_request_id: &mut u64,
        command: Value,
        code: Code,
    ) -> RejectedResponse {
        let request_id = *next_request_id;
        *next_request_id += 1;
        let text =
            json!({"type": "operation", "requestId": request_id, "command": command}).to_string();
        let response = handler.handle(&text).expect("identified rejection");
        let parsed: RejectedResponse = serde_json::from_str(&response).expect("rejected");
        assert_eq!(parsed.code, code, "unexpected rejection for {text}");
        parsed
    }

    let mut handler = ProtocolHandler::new();
    let create = serde_json::to_string(&OperationRequest::new(
        RequestId::first(),
        analysis::protocol::CommandDto::Create,
    ))
    .expect("create request");
    assert!(handler.handle(&create).is_ok());
    let mut next_request_id = 2_u64;

    for invalid_session in [
        "",
        "0",
        "01",
        "-1",
        "+1",
        "1.0",
        "1e3",
        " 1",
        "18446744073709551616",
    ] {
        let response = send_rejected(
            &mut handler,
            &mut next_request_id,
            json!({"operation": "get-current", "sessionId": invalid_session}),
            ErrorCode::InvalidSessionId,
        );
        assert_eq!(response.session_id.as_deref(), Some("1"));
        assert_eq!(response.current_revision.as_deref(), Some("1"));
    }
    for invalid_value in ["0", "01", "+1", "1.0", "1e3", "18446744073709551616"] {
        send_rejected(
            &mut handler,
            &mut next_request_id,
            json!({"operation": "dispose", "sessionId": "1", "expectedRevision": invalid_value}),
            ErrorCode::InvalidValue,
        );
    }
    send_rejected(
        &mut handler,
        &mut next_request_id,
        json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "1", "timestampMicroseconds": "-0", "width": 4, "height": 3}}),
        ErrorCode::InvalidValue,
    );
    send_rejected(
        &mut handler,
        &mut next_request_id,
        json!({"operation": "declare-frame", "sessionId": "1", "expectedRevision": "1", "input": {"sourceId": "1", "sourceSequence": "18446744073709551615", "timestampMicroseconds": "-9223372036854775808", "width": 1, "height": 1}}),
        ErrorCode::UnknownSource,
    );

    let source_id_request = next_request_id;
    next_request_id += 1;
    let source = serde_json::to_string(&OperationRequest::new(
        RequestId::new(source_id_request).expect("request"),
        analysis::protocol::CommandDto::DeclareSource {
            session_id: "1".to_owned(),
            expected_revision: "1".to_owned(),
            input: analysis::protocol::DeclareSourceInputDto {
                kind: analysis::protocol::SourceKindDto::Synthetic,
                name: "source".to_owned(),
            },
        },
    ))
    .expect("source request");
    assert!(handler.handle(&source).is_ok());
    let frame_id_request = next_request_id;
    next_request_id += 1;
    let frame = serde_json::to_string(&OperationRequest::new(
        RequestId::new(frame_id_request).expect("request"),
        analysis::protocol::CommandDto::DeclareFrame {
            session_id: "1".to_owned(),
            expected_revision: "2".to_owned(),
            input: analysis::protocol::DeclareFrameInputDto {
                source_id: "1".to_owned(),
                source_sequence: "1".to_owned(),
                timestamp_microseconds: "0".to_owned(),
                width: 4,
                height: 3,
            },
        },
    ))
    .expect("frame request");
    assert!(handler.handle(&frame).is_ok());
    for region in [
        json!({"x": 0, "y": 0, "width": 1.5, "height": 1}),
        json!({"x": -1, "y": 0, "width": 1, "height": 1}),
        json!({"x": 4294967296_u64, "y": 0, "width": 1, "height": 1}),
        json!({"x": 0, "y": 0, "width": 0, "height": 1}),
        json!({"x": 0, "y": 0, "width": 1, "height": 0}),
        json!({"x": 4294967295_u64, "y": 0, "width": 1, "height": 1}),
        json!({"x": 3, "y": 1, "width": 2, "height": 1}),
    ] {
        send_rejected(
            &mut handler,
            &mut next_request_id,
            json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "3", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": region}}),
            ErrorCode::InvalidValue,
        );
    }
    let before = handler.owner().get_current(session_id(1)).expect("state");
    let accepted_region = json!({"operation": "declare-observation", "sessionId": "1", "expectedRevision": "3", "input": {"frameId": {"sourceId": "1", "sourceSequence": "1"}, "region": {"x": 3, "y": 2, "width": 1, "height": 1}}});
    let accepted_region_id = next_request_id;
    next_request_id += 1;
    let text =
        json!({"type": "operation", "requestId": accepted_region_id, "command": accepted_region})
            .to_string();
    let response = handler.handle(&text).expect("accepted");
    let parsed: AcceptedResponse = serde_json::from_str(&response).expect("accepted");
    assert_eq!(
        parsed.operation,
        analysis::protocol::Operation::DeclareObservation
    );
    assert_eq!(parsed.session_revision, "4");
    assert_ne!(
        handler.owner().get_current(session_id(1)).expect("state"),
        before
    );

    let unknown_field = json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "4", "input": {"status": "unknown", "extra": true}});
    send_rejected(
        &mut handler,
        &mut next_request_id,
        unknown_field,
        ErrorCode::InvalidRequest,
    );
    let nonunit = json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "4", "input": {"status": "declared", "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"}, "up": [0, 2, 0], "forward": [0, 0, 1], "origin": "user-declared"}});
    send_rejected(
        &mut handler,
        &mut next_request_id,
        nonunit,
        ErrorCode::InvalidValue,
    );
    let latest = json!({"operation": "set-orientation", "sessionId": "1", "expectedRevision": "4", "input": {"status": "declared", "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "latest"}, "up": [0, 1, 0], "forward": [0, 0, 1], "origin": "user-declared"}});
    send_rejected(
        &mut handler,
        &mut next_request_id,
        latest,
        ErrorCode::InvalidValue,
    );
}

#[test]
fn protocol_declarations_lifecycle_and_replacement_diagnostics() {
    let mut handler = ProtocolHandler::new();
    let mut next_id = 1_u64;
    let mut send = |handler: &mut ProtocolHandler, command: Value| -> Value {
        let request_id = next_id;
        next_id += 1;
        let text =
            json!({"type": "operation", "requestId": request_id, "command": command}).to_string();
        let response = handler.handle(&text).expect("response");
        serde_json::from_str(&response).expect("response JSON")
    };

    let create = send(&mut handler, json!({"operation": "create"}));
    assert_eq!(create["type"], "accepted");
    assert_eq!(create["result"]["kind"], "snapshot");
    let session = "1".to_owned();
    let mut revision = "1".to_owned();

    let orientation = send(
        &mut handler,
        json!({
            "operation": "set-orientation",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "status": "declared",
                "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"},
                "up": [0.0, 1.0, 0.0],
                "forward": [0.0, 0.0, 1.0],
                "origin": "user-declared"
            }
        }),
    );
    assert_eq!(orientation["result"]["kind"], "changed");
    assert_eq!(orientation["result"]["change"], "orientation");
    assert_eq!(orientation["sessionRevision"], "2");
    assert_eq!(
        orientation["result"]["snapshot"]["outputs"][1]["revision"]["number"],
        "2"
    );
    assert_eq!(
        orientation["result"]["snapshot"]["outputs"][1]["declaration"]["status"],
        "declared"
    );
    assert_eq!(
        orientation["result"]["snapshot"]["outputs"][0]["revision"]["number"],
        "1"
    );
    revision = "2".to_owned();

    let gravity = send(
        &mut handler,
        json!({
            "operation": "set-gravity",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "status": "declared",
                "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"},
                "down": [0.0, -1.0, 0.0],
                "origin": "user-declared"
            }
        }),
    );
    assert_eq!(gravity["sessionRevision"], "3");
    revision = "3".to_owned();

    let scale = send(
        &mut handler,
        json!({
            "operation": "set-nominal-scale",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "status": "declared",
                "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"},
                "sceneUnitsPerNominalUnit": 0.25
            }
        }),
    );
    assert_eq!(
        scale["result"]["snapshot"]["outputs"][3]["declaration"]["sceneUnitsPerNominalUnit"],
        0.25
    );
    revision = "4".to_owned();

    let body = send(
        &mut handler,
        json!({
            "operation": "set-body-profile",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "status": "declared",
                "scene": {"binding": "deferred", "sceneId": "scene-1", "revision": "rev-1"},
                "shoulderWidth": 0.4,
                "hipWidth": 0.3,
                "torsoLength": 0.55,
                "armReach": 0.7,
                "legReach": 0.9,
                "centerOfMassAboveHip": 0.12
            }
        }),
    );
    assert_eq!(
        body["result"]["snapshot"]["outputs"][4]["declaration"]["centerOfMassAboveHip"],
        0.12
    );
    revision = "5".to_owned();

    let boundaries = send(
        &mut handler,
        json!({
            "operation": "set-route-boundaries",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "route": {"binding": "deferred", "routeId": "route-1", "revision": "rev-1"},
                "start": {
                    "status": "declared",
                    "limbs": {
                        "leftHand": [{"kind": "hold", "holdId": "hold-1"}],
                        "rightHand": [{"kind": "off-wall"}],
                        "leftFoot": [{"kind": "hold", "holdId": "hold-2"}],
                        "rightFoot": [{"kind": "off-wall"}]
                    }
                },
                "goal": {"status": "top-out"}
            }
        }),
    );
    assert_eq!(
        boundaries["result"]["snapshot"]["outputs"][5]["declaration"]["goal"]["status"],
        "top-out"
    );
    revision = "6".to_owned();

    let rejected_route = send(
        &mut handler,
        json!({
            "operation": "set-route-boundaries",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "route": null,
                "start": {"status": "unresolved"},
                "goal": {"status": "top-out"}
            }
        }),
    );
    assert_eq!(rejected_route["type"], "rejected");
    assert_eq!(rejected_route["code"], "invalid-value");
    assert_eq!(rejected_route["sessionId"], "1");
    assert_eq!(rejected_route["currentRevision"], "6");

    let source = send(
        &mut handler,
        json!({
            "operation": "declare-source",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {"kind": "synthetic", "name": "source"}
        }),
    );
    assert_eq!(source["sessionRevision"], "7");
    revision = "7".to_owned();
    let frame = send(
        &mut handler,
        json!({
            "operation": "declare-frame",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "sourceId": "1",
                "sourceSequence": "18446744073709551615",
                "timestampMicroseconds": "-9223372036854775808",
                "width": 4,
                "height": 3
            }
        }),
    );
    assert_eq!(frame["sessionRevision"], "8");
    revision = "8".to_owned();
    let observation = send(
        &mut handler,
        json!({
            "operation": "declare-observation",
            "sessionId": session,
            "expectedRevision": revision,
            "input": {
                "frameId": {"sourceId": "1", "sourceSequence": "18446744073709551615"},
                "region": {"x": 3, "y": 2, "width": 1, "height": 1}
            }
        }),
    );
    assert_eq!(observation["sessionRevision"], "9");
    revision = "9".to_owned();

    let current = send(
        &mut handler,
        json!({"operation": "get-current", "sessionId": session}),
    );
    assert_eq!(current["result"]["kind"], "snapshot");
    assert_eq!(current["sessionRevision"], "9");

    let output = send(
        &mut handler,
        json!({
            "operation": "get-output",
            "sessionId": session,
            "revision": {"sessionId": "1", "kind": "evidence", "number": "4"}
        }),
    );
    assert_eq!(output["result"]["kind"], "output");
    assert_eq!(output["result"]["change"], "evidence");
    assert_eq!(output["result"]["output"]["revision"]["number"], "4");

    let stale_release = send(
        &mut handler,
        json!({
            "operation": "get-output",
            "sessionId": session,
            "revision": {"sessionId": "1", "kind": "evidence", "number": "1"}
        }),
    );
    assert_eq!(stale_release["code"], "revision-released");

    let old_session = session.clone();
    let old_revision = revision.clone();
    let mismatched_replace = send(
        &mut handler,
        json!({"operation": "replace", "sessionId": "999", "expectedRevision": old_revision}),
    );
    assert_eq!(mismatched_replace["code"], "session-mismatch");
    assert_eq!(mismatched_replace["sessionId"], "1");
    assert_eq!(mismatched_replace["currentRevision"], old_revision);

    let stale_replace = send(
        &mut handler,
        json!({"operation": "replace", "sessionId": old_session, "expectedRevision": "1"}),
    );
    assert_eq!(stale_replace["code"], "stale-revision");
    assert_eq!(stale_replace["sessionId"], old_session);
    assert_eq!(stale_replace["currentRevision"], old_revision);

    let replaced = send(
        &mut handler,
        json!({"operation": "replace", "sessionId": old_session, "expectedRevision": old_revision}),
    );
    assert_eq!(replaced["type"], "accepted");
    assert_eq!(replaced["operation"], "replace");
    assert_eq!(replaced["sessionId"], "2");
    assert_eq!(replaced["sessionRevision"], "1");
    assert_eq!(replaced["result"]["kind"], "replaced");
    assert_eq!(replaced["result"]["replacedSessionId"], old_session);
    assert_eq!(replaced["result"]["snapshot"]["sessionId"], "2");
    assert_eq!(replaced["result"]["snapshot"]["sessionRevision"], "1");
    for output in replaced["result"]["snapshot"]["outputs"]
        .as_array()
        .expect("outputs")
    {
        assert_eq!(output["revision"]["number"], "1");
        assert_eq!(output["parent"], Value::Null);
    }

    let old_command = send(
        &mut handler,
        json!({"operation": "get-current", "sessionId": old_session}),
    );
    assert_eq!(old_command["code"], "session-mismatch");
    assert_eq!(old_command["sessionId"], "2");
    assert_eq!(old_command["currentRevision"], "1");

    let disposed = send(
        &mut handler,
        json!({"operation": "dispose", "sessionId": "2", "expectedRevision": "1"}),
    );
    assert_eq!(disposed["type"], "accepted");
    assert_eq!(disposed["sessionId"], "2");
    assert_eq!(disposed["sessionRevision"], "1");
    assert_eq!(disposed["result"]["kind"], "disposed");
    assert_eq!(disposed["result"]["disposedSessionId"], "2");
    assert!(disposed["result"].get("snapshot").is_none());

    let no_session = send(
        &mut handler,
        json!({"operation": "get-current", "sessionId": "2"}),
    );
    assert_eq!(no_session["code"], "no-session");
    assert_eq!(no_session["sessionId"], Value::Null);
    assert_eq!(no_session["currentRevision"], Value::Null);
}

#[cfg(unix)]
mod protocol_vectors_cli {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::Value;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn unique_suffix() -> String {
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        format!("{}-{sequence}-{nanos}", std::process::id())
    }

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("betabreaker-g3-{label}-{}", unique_suffix()));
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

    struct UniqueWorkspaceOutput {
        path: PathBuf,
    }

    impl UniqueWorkspaceOutput {
        fn new(label: &str) -> Self {
            let base = workspace_root().join("build/protocol-vectors");
            fs::create_dir_all(&base).expect("workspace protocol-vector output root");
            Self {
                path: base.join(format!(".g3-{label}-{}", unique_suffix())),
            }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn join(&self, part: &str) -> PathBuf {
            self.path.join(part)
        }

        fn relative_arg(&self) -> String {
            self.path
                .strip_prefix(workspace_root())
                .expect("unique output below workspace root")
                .to_string_lossy()
                .into_owned()
        }
    }

    impl Drop for UniqueWorkspaceOutput {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn workspace_root() -> PathBuf {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let candidate = manifest_dir
            .parent()
            .and_then(Path::parent)
            .expect("workspace candidate");
        fs::canonicalize(candidate).expect("canonical workspace root")
    }

    fn binary_path() -> PathBuf {
        fs::canonicalize(env!("CARGO_BIN_EXE_protocol_vectors")).expect("generator binary")
    }

    fn relative_path(from: &Path, to: &Path) -> PathBuf {
        let from = fs::canonicalize(from).expect("canonical relative source");
        let to = fs::canonicalize(to).expect("canonical relative target");
        let from_components: Vec<_> = from.components().collect();
        let to_components: Vec<_> = to.components().collect();
        let mut common = 0;
        while common < from_components.len()
            && common < to_components.len()
            && from_components[common] == to_components[common]
        {
            common += 1;
        }
        let mut relative = PathBuf::new();
        for _ in common..from_components.len() {
            relative.push("..");
        }
        for component in &to_components[common..] {
            relative.push(component.as_os_str());
        }
        relative
    }

    fn run_generator(current_dir: &Path, program: &Path, args: &[&str]) -> Output {
        let mut command = Command::new(program);
        command.current_dir(current_dir);
        for arg in args {
            command.arg(arg);
        }
        command.output().expect("run protocol_vectors")
    }

    fn assert_rejected(output: &Output, label: &str) {
        assert_eq!(
            output.status.code(),
            Some(2),
            "{label} expected exit code 2, stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn assert_success(output: &Output, label: &str) {
        assert!(
            output.status.success(),
            "{label} expected success, stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn nested_working_directory_uses_verified_workspace_root() {
        let workspace = workspace_root();
        let nested_cwd = workspace.join("crates/analysis");
        let nested_build = nested_cwd.join("build");
        assert!(
            !nested_build.exists(),
            "test requires no existing crates/analysis/build directory"
        );
        let relative_binary = relative_path(&nested_cwd, &binary_path());
        let output = run_generator(&nested_cwd, &relative_binary, &[]);
        assert_success(&output, "default generation from crates/analysis");
        let manifest_path = workspace.join("build/protocol-vectors/manifest.json");
        let manifest_bytes = fs::read(&manifest_path).expect("workspace manifest");
        let manifest: Value = serde_json::from_slice(&manifest_bytes).expect("manifest JSON");
        assert_eq!(manifest["format"], 1);
        assert!(!nested_build.exists());
        assert!(
            !nested_cwd
                .join("build/protocol-vectors/manifest.json")
                .exists()
        );
    }

    #[test]
    fn outside_working_directory_uses_workspace_root_and_rejects_escapes() {
        let workspace = workspace_root();
        let temp = TempRoot::new("outside-cwd");
        let binary = binary_path();
        let relative_binary = relative_path(temp.path(), &binary);
        let output_dir = UniqueWorkspaceOutput::new("outside-cwd");
        let nested_arg = format!("{}/nested/deep", output_dir.relative_arg());
        let output = run_generator(temp.path(), &relative_binary, &[nested_arg.as_str()]);
        assert_success(&output, "generation from outside workspace CWD");
        let manifest_path = output_dir.path().join("nested/deep/manifest.json");
        assert!(manifest_path.is_file());
        assert!(!temp.path().join("build").exists());

        let escape_name = format!(".g3-escape-{}", unique_suffix());
        let escape_arg = format!("build/protocol-vectors/../../{escape_name}");
        let output = run_generator(temp.path(), &relative_binary, &[escape_arg.as_str()]);
        assert_rejected(&output, "escape from outside workspace CWD");
        assert!(!workspace.join(&escape_name).exists());
        assert!(!temp.path().join("build").exists());

        let outside = workspace.join("outside");
        assert!(
            !outside.exists(),
            "test requires no existing workspace outside directory"
        );
        let output = run_generator(
            temp.path(),
            &relative_binary,
            &["build/protocol-vectors/../../outside"],
        );
        assert_rejected(&output, "reported traversal reproduction");
        assert!(!outside.exists());
        assert!(!temp.path().join("build").exists());
    }

    #[test]
    fn rejects_lexical_symlink_and_manifest_escape_cases_without_writes() {
        let workspace = workspace_root();
        let binary = binary_path();
        let temp = TempRoot::new("cli-safety");
        let unique = UniqueWorkspaceOutput::new("cli-safety");

        let absolute = temp.path().join("absolute-out");
        let absolute_arg = absolute.to_string_lossy().into_owned();
        let dot_name = format!(".g3-dot-{}", unique_suffix());
        let dot_escape = format!("build/protocol-vectors/./{dot_name}");
        let dot_path = workspace.join("build/protocol-vectors").join(&dot_name);
        let parent_escape = format!(
            "build/protocol-vectors/../../.g3-parent-{}",
            unique_suffix()
        );
        let parent_path = workspace.join(
            parent_escape
                .rsplit('/')
                .next()
                .expect("parent escape basename"),
        );
        for (label, arg) in [
            ("parent traversal", "build/protocol-vectors/../../outside"),
            ("curdir component", "build/./protocol-vectors"),
            ("nested curdir component", dot_escape.as_str()),
            ("nested parent component", parent_escape.as_str()),
            ("absolute path", absolute_arg.as_str()),
            ("different lexical root", "build/other-output"),
        ] {
            let output = run_generator(&workspace, &binary, &[arg]);
            assert_rejected(&output, label);
        }
        assert!(!workspace.join("outside").exists());
        assert!(!dot_path.exists());
        assert!(!workspace.join("build/other-output").exists());
        assert!(!parent_path.exists());
        assert!(!absolute.exists());
        assert!(!workspace.join("crates/analysis/build").exists());

        fs::create_dir_all(unique.path()).expect("unique output dir");
        let external_dir = temp.path().join("external-output");
        fs::create_dir_all(&external_dir).expect("external dir");
        symlink(&external_dir, unique.join("symlink-output")).expect("output symlink");
        let symlink_arg = format!("{}/symlink-output", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[symlink_arg.as_str()]);
        assert_rejected(&output, "symlinked output component");
        assert_eq!(
            fs::read_dir(&external_dir).expect("external dir").count(),
            0
        );

        let dangling_target = temp.path().join("dangling-target");
        symlink(&dangling_target, unique.join("dangling-output")).expect("dangling symlink");
        let dangling_arg = format!("{}/dangling-output/nested/deep", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[dangling_arg.as_str()]);
        assert_rejected(&output, "dangling output component");
        assert!(!dangling_target.exists());

        let blocked_dir = unique.join("blocked");
        fs::create_dir_all(&blocked_dir).expect("blocked dir");
        let blocker = blocked_dir.join("blocker");
        fs::write(&blocker, "sentinel").expect("blocker file");
        let blocked_arg = format!("{}/blocked/blocker/nested", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[blocked_arg.as_str()]);
        assert_rejected(&output, "non-directory output component");
        assert_eq!(
            fs::read_to_string(&blocker).expect("blocker content"),
            "sentinel"
        );
        assert!(!blocked_dir.join("nested").exists());

        let manifest_dir = unique.join("symlink-manifest");
        fs::create_dir_all(&manifest_dir).expect("symlink manifest dir");
        let external_manifest = temp.path().join("external-manifest.json");
        fs::write(&external_manifest, "sentinel").expect("external manifest");
        symlink(&external_manifest, manifest_dir.join("manifest.json")).expect("manifest symlink");
        let manifest_arg = format!("{}/symlink-manifest", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[manifest_arg.as_str()]);
        assert_rejected(&output, "symlinked manifest target");
        assert_eq!(
            fs::read_to_string(&external_manifest).expect("external manifest"),
            "sentinel"
        );

        let dangling_manifest_dir = unique.join("dangling-manifest");
        fs::create_dir_all(&dangling_manifest_dir).expect("dangling manifest dir");
        let dangling_manifest = temp.path().join("dangling-manifest.json");
        symlink(
            &dangling_manifest,
            dangling_manifest_dir.join("manifest.json"),
        )
        .expect("dangling manifest symlink");
        let dangling_manifest_arg = format!("{}/dangling-manifest", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[dangling_manifest_arg.as_str()]);
        assert_rejected(&output, "dangling manifest target");
        assert!(!dangling_manifest.exists());

        let directory_manifest_dir = unique.join("directory-manifest");
        fs::create_dir_all(directory_manifest_dir.join("manifest.json"))
            .expect("manifest directory");
        let directory_manifest_arg = format!("{}/directory-manifest", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[directory_manifest_arg.as_str()]);
        assert_rejected(&output, "nonregular manifest target");
        assert!(directory_manifest_dir.join("manifest.json").is_dir());

        let valid_dir = unique.join("valid");
        let valid_arg = format!("{}/valid/nested/deep", unique.relative_arg());
        let output = run_generator(&workspace, &binary, &[valid_arg.as_str()]);
        assert_success(&output, "valid nested output");
        let manifest = valid_dir.join("nested/deep/manifest.json");
        let first = fs::read(&manifest).expect("valid nested manifest");
        let parsed: Value = serde_json::from_slice(&first).expect("valid manifest JSON");
        assert_eq!(parsed["format"], 1);
        assert!(
            parsed["coverage"]
                .as_array()
                .expect("coverage")
                .iter()
                .any(|value| value == "source-name.international")
        );
        fs::write(&manifest, "stale").expect("replaceable regular manifest");
        let output = run_generator(&workspace, &binary, &[valid_arg.as_str()]);
        assert_success(&output, "valid nested overwrite");
        assert_eq!(fs::read(&manifest).expect("valid nested manifest"), first);
    }
}

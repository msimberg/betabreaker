# Choose first POC architecture

## Context and Problem Statement

Betabreaker needs a first proof of concept (POC) that connects video-frame
ingestion, wall reconstruction, hold and route recognition, and basic beta
generation.
The initial video shows a static indoor bouldering wall containing multiple
routes. A route is a set of holds intended for climbing; holds can be shared
between routes. Some holds and routes can be only partly visible. The user can
correct automatic results.

Video processing and reconstruction run locally in a browser without requiring
an installed application. A desktop browser is the development target and a
selected WebGPU-capable Android device running a supported browser is the
mobile target. Native Android and iOS applications are not POC deliverables,
but this choice must not prevent a later native host for the analysis core.

Reconstruction must accept new frames while its source supplies them and expose
an evolving, incomplete three-dimensional result. Capture guidance should help
the user supply useful additional views during live capture.

A user-selected local video file is the primary POC input. The browser decodes
and processes it locally rather than uploading the video to a server. A live
camera can supply the same kind of frames through a shared input contract, but
is not required for the first demonstration.

Complete geometry and route-detection accuracy are not prerequisites for
demonstrating the other stages. There is no claim yet that the system can
operate at a chosen frame rate on a mobile device.

Grading is excluded. Ground-truth calibration is not yet available. The POC
will instead expose route and beta measurements that could later support a
calibrated grade estimate. Published hold-model matching and metric-scale
calibration are also excluded. An arbitrary monocular reconstruction does not
provide a trustworthy real-world scale.

The architecture must allow cost models, physical modelling, calibration and
search to improve gradually without forcing the browser host or route editor
to change with each algorithm. It must also preserve user corrections as new
observations arrive.

## Decision

### Execution and module boundaries

Use one local browser application with these responsibilities:

- **Browser host:** decode a selected local video file or obtain permission for
  live camera capture, display results and accept user edits. Convert either
  source into a canonical frame stream with pixels, timing and available
  metadata, and own source-specific decoding and buffering. Operate in a secure
  context (HTTPS, or localhost on the device running the browser), as required
  for camera access and WebGPU. The host does not implement reconstruction or
  planning.
- **Scan session:** accept the canonical frame stream and produce versioned
  wall-scene snapshots. Own frame admission, keyframe selection, worker
  scheduling and device resources. Heavy inference and reconstruction run in
  background workers using WebGPU or WebAssembly as appropriate. A CPU path is
  possible without promising useful latency. The analysis algorithms are the
  same for recorded video and live camera frames.
- **Route catalogue:** combine hold observations and image evidence into
  route proposals. Record uncertainty and completeness rather than presenting
  every proposal as authoritative. Accept additions, removals, merges, splits
  and route-membership corrections without rewriting the underlying wall
  evidence.
- **Beta planner:** derive candidate contact sequences and descriptive route
  and movement measurements from one exact route revision.

Keep browser transport, GPU buffers and detector-specific representations
inside their owning modules. Domain interfaces express frames, observations,
geometry, stable identities, revisions and check results. They do not require
ordinary callers to know WebGPU, WebAssembly, a frame source or a renderer.
This isolates algorithm and host changes without creating a generic plug-in
framework.

A future native host may call the same analysis core. Delivering shared native
bindings now would add work without a second current client, so the POC only
preserves that boundary. Supported browser and device breadth is measured on
the selected targets rather than assumed from a technology name.

### Incremental wall-scene state

Use three-dimensional wall geometry with registered camera and image evidence.
Per-frame detections are evidence, not yet unique wall holds. Holds are unified
in the wall scene. Reconstruction may add local refinements between frames; it
need not finish a global reconstruction before emitting a useful snapshot.

A wall-scene snapshot declares its three-dimensional coordinate frame,
camera-registration estimates and the relationship to the preceding scene
revision. An unknown transform or frame relationship remains explicit.
Contact geometry is available in that frame as a three-dimensional point or
patch. Its surface normal may be unknown. This minimum contract supports scene
overlays and three-dimensional reach without prescribing a mesh, point cloud
or other internal representation. A stable hold identity refers to its current
geometry revision rather than to coordinates in an unrelated frame.

Distinguish three kinds of record:

- **Input observations:** source frames, frame metadata and user decisions.
- **Derived per-frame evidence:** camera estimates and detections. Each such
  record identifies its producing algorithm revision. A detection identifies
  its source frame and image-space region, plus the relevant camera estimate.
- **Fused estimates:** wall geometry, camera registration, hold identities,
  coverage and route proposals. Each fused hold references its supporting
  detections, so its origin remains inspectable after merging or splitting.

Evidence needed to inspect or recompute a retained result must remain
resolvable for the required part of that result's lifetime. Raw frames need
not all be retained, but a record must not refer to silently discarded
evidence. Camera registration is a derived estimate, not an input observation.

Every observation-derived result carries an immutable revision and references
its input revisions. A route revision identifies its wall-scene snapshot.
Plans and measurements identify the consumed route revision in addition to
their planner, rule and body-profile revisions. A new automatic estimate or
user decision supersedes the affected results just as it supersedes older wall
estimates. A plan can remain current only if its transitive inputs still
describe the current route or an update has checked that the relevant inputs
are unchanged. A late worker result is a superseded result when newer inputs
exist; it never replaces a newer result silently.

User decisions about hold presence, contact geometry and route membership form
a correction overlay owned by the analysis core. They take precedence over
automatic estimates until the user changes them. They constrain subsequent
estimates; they are not merely UI annotations or additional observations with
equal weight. Automatic updates must not reverse a corrected decision while
retaining it only as an unused record.

Assign stable identities before correction. Preserve public identities under
ordinary refinement. A merge or split records identity lineage and translates
each affected correction when that translation is unambiguous. Otherwise, it
returns an explicit correction conflict for user resolution. The affected result
remains uncertain until that conflict is resolved. No merge, split
or refinement silently discards or reverses a user decision. This overlay and
lineage record does not require a general event-sourcing system.

Retain reconstruction state independently of GPU-resident resources. This
allows recovery from device loss without treating the graphics device as the
source of truth. Algorithms can change their internal geometric
representations, but their snapshots must not expose those incidental choices.

Represent separately:

- geometric uncertainty and missing observations;
- detection confidence and unresolved duplicate identities;
- full, partial and unknown route completeness;
- metric scale as unavailable until calibration supplies it; and
- user decisions and unresolved correction conflicts.

These states must not collapse into a single confidence number. A partial
route, missing contact surface or mismatch between coordinate frames must
remain visible to the planner.

The scan session publishes observed hold counts and current reconstruction
quality. It derives guidance from camera tracking, viewpoint changes,
resolution and gaps in the target or observed surface. It does not claim a
reliable percentage of an unknown wall is complete. If no target extent is
known, coverage applies to the observed region and its gaps, not to everything
that might be outside the frames.

An estimator consumes available evidence, the correction overlay and the
producing algorithm revisions. It can cache intermediate results or recompute
from selected keyframes, subject to the dependency and lifetime rules above.

### Route and beta representation

Represent beta as a path through four-limb stance states. A stance gives the
contact for the left hand, right hand, left foot and right foot. A contact can
be off the wall or unresolved. A transition moves one limb to a new contact.
An approximate body position supports simple reach and balance checks.

A plan request consists of an exact route revision and start and goal
conditions. A starting condition gives admissible initial supports; a goal
condition gives the required supports or finish condition. Either boundary can
be unresolved. Call a path complete only when it connects resolved start and
goal conditions. Otherwise, return a partial plan that identifies the
unresolved boundary. A contact path is not evidence that a person can execute
it physically.

Start with quasi-static reach, contact and approximate balance rules. Use a
declared nominal body profile expressed in the units of the scene snapshot
that the route revision references. Bind that profile and the scale relation
explicitly so a scene rescaling cannot silently change the reach result.
Without metric calibration, these are relative-scale assumptions, not physical
claims about a particular climber. Do not report reconstructed positions as
metres or infer force, friction or body measurements from the video.

Gravity direction is an explicit planning input with provenance and an
estimated or unknown state. It may come from a scene-orientation declaration
or another supported reference; monocular coordinates alone do not determine
it. If gravity or the relevant coordinate transform is unknown, the balance
result is unknown rather than a guessed pass. The gravity reference is part of
the planner input revision.

Each rule result can pass, fail or remain unknown. Unknown geometry, contact
surfaces or rule inputs must not silently become passes. Contact compatibility
and surface assumptions belong to the revisioned rules. Stronger kinematics
and physics can replace those rules behind the same stance and result
contracts. The planner returns a bounded set of candidate plans with its body
profile, gravity reference, planning rules, search bounds and termination
state. Reaching a search limit is not evidence that no beta exists. A partial
plan must not be presented as a complete plan.

Expose named measurements with their definitions, input revisions and body
profile. Initial measurements are descriptive rather than grade predictions:
hold and support counts, transition and foot-reposition counts, reach demand
relative to the declared profile, proximity to rule limits, balance margins
when available, movement relative to gravity when available and the number of
unresolved checks. Preserve the parts of a cost vector instead of collapsing
them into an unsupported climbing grade.

### Scope and accepted costs

The POC does not include:

- climber movement in the reconstruction input or observed climber-contact
  labels;
- full-body articulated dynamics, validated physical forces or dyno planning;
- grade prediction, a hold-model catalogue or automatic metric calibration;
- real-time guarantees across browsers and phones;
- native Android or iOS applications or server-side analysis; or
- arbitrary outdoor rock or non-static wall scenes.

The browser POC pays for media, worker, graphics and cross-language
integration, and has weaker guaranteed compute support than a native shell.
Reconstruction and hold identities can be inaccurate, and route proposals can
need substantial correction. These are accepted demonstration limits, not
reasons to weaken the contracts. Successful operation must produce incremental
states and a measurable quality and latency baseline, even if the individual
estimates are not yet accurate.

## Alternatives Considered

- **A native Android application first.** Local compute, camera access and
  potentially simpler native numerical-library integration are advantages.
  It would give up the preferred installation-free browser entry point and
  make browser reuse harder. A later native host remains possible because the
  POC does not expose browser objects in its domain contracts.
- **A browser interface with server-side GPU analysis.** This simplifies the
  deployment of established reconstruction libraries and provides more GPU
  capacity. It adds video uploads, network dependency, backend operation and
  privacy costs. The local-first requirement is stronger for this POC.
- **A two-dimensional wall mosaic or homography first.** This is simpler for a
  flat, almost frontal wall and supports fast image registration. It cannot
  represent depth, wall angles, volumes or overhangs adequately. The first
  scene contract therefore uses three-dimensional geometry even if its early
  representation is incomplete.
- **Process only a completed video.** Batch reconstruction is simpler and may
  produce a better final map. It makes capture feedback too late and risks a
  later rewrite around mutable, progress-bearing state. The POC instead
  accepts incremental frames from the start; it can still use selected batches
  internally.
- **An ordered hold sequence as beta.** This is compact and supports sequence
  models, but does not represent all four limbs or provide much basis for
  reach and balance checks. The selected stance graph already supports those
  checks and keeps stronger continuous models optional.
- **An articulated body with continuous motion from the start.** This would
  support richer simulation and animation. It adds full-body kinematics,
  continuous transitions and stronger geometry assumptions before the basic
  route, contact and reconstruction contracts have been tested. It remains a
  possible later output from a stance plan.

## More Information

The evidence surveys are [literature](../research/literature.md) and
[technology](../research/technology.md). They provide the research context
for wall reconstruction, colour-based route proposals, stance graphs,
equilibrium checks and missing calibration data. They do not demonstrate
acceptable latency or accuracy for this combined browser pipeline.

Camera capture and WebGPU use secure contexts under the
[Media Capture and Streams](https://www.w3.org/TR/mediacapture-streams/)
and [WebGPU](https://www.w3.org/TR/webgpu/#gpu-interface) specifications.

Published hold geometry was also checked directly.
[SetRsoft](https://huggingface.co/datasets/setrsoft/climbing-holds) provides
raw hold scans, while
[Open Holds](https://openholds.com/products/quad-s) supplies manufacturer
models for selected holds, and
[PointGrade](https://arxiv.org/abs/2609.17770) describes research scans of a
standard MoonBoard set. These examples do not provide a general catalogue for
arbitrary-wall recognition. Hold-model recognition and calibration require a
separate decision and controlled evaluation.

Choose reconstruction and vision implementations, the core language, device
execution split and deployment constraints in subsequent decisions. Measure
candidate implementations on target devices before claiming useful latency,
accuracy or support. Revisit this decision if the target
runtime becomes native-first, the required input includes moving climbers, or
local incremental processing cannot produce useful results at acceptable
latency on the target devices.

# Choose POC execution stack

## Context and Problem Statement

[ADR 0001](0001-2026-12-28-choose-first-poc-architecture.md) selects a local
browser application, a canonical frame stream, incremental wall-scene
revisions, user corrections and stance-based beta planning. That decision
deliberately leaves the execution language, browser integration, reconstruction
components and vision backend open. We need one coherent stack for the first
prototype, including its interfaces and dependency obligations.

The chosen priorities are:

- a Rust analysis core compiled to WebAssembly (WASM), with WebGPU for
  operations that benefit from it;
- useful reuse of existing algorithms without transferring ownership of scene
  revisions, stable identities, correction precedence or route contracts to a
  third-party application;
- a TypeScript browser host without an additional native application;
- a preference for permissively licensed code and model artefacts in
  the delivered path; and
- a bounded, measurable demonstration using local wall videos supplied to the
  page, rather than universal device, accuracy or frame-rate claims.

The reconstruction workflow must expose useful incomplete geometry while a
video is being processed. A library that only produces a final model after
receiving an entire fixed photo set is not by itself an incremental scan
session. The implementation must also distinguish the implementation-specific
point and feature indices from the observable hold and route identities owned
by Betabreaker.

## Decision

### Shared core and browser host

Implement the analysis core in Rust. It owns:

- frame and evidence references and their input revisions;
- wall-scene geometry, identity lineage and correction overlays;
- route revisions and their wall-scene inputs; and
- start and goal conditions, body-profile assumptions, gravity references,
  stance-graph search and beta measurements.

The core contains no browser UI objects, graphics-device handles or transport
objects. It receives semantic records and returns revisioned scene and planning
results. Its domain interfaces do not expose internal reconstruction-library
indices, shader layouts or GPU memory.

Use a small TypeScript browser host for file selection, video decoding,
rendering and edit controls. Use Three.js to display scene snapshots and
registered hold/route observations. A UI edit creates a domain correction; the
host does not adjust a scene or plan directly. Do not add a full frontend
application framework just to coordinate this prototype's display and edits.

### Browser integration and worker ownership

Expose the core to the browser through a Rust WASM adapter using
`wasm-bindgen`. Run the analysis owner in a dedicated Web Worker. One worker
owns the mutable reconstruction session and publishes immutable result
revisions. This gives the state a single authority and avoids shared-memory
coordination between otherwise independent analysis writers.

The worker interface accepts coherent frame and correction operations and
returns scene, route and planning snapshots. Avoid a large number of tiny
JavaScript/WASM calls for individual features or contact states. Adapt the
transport to the model, not the domain model to JavaScript transport
convenience.

Start with single-threaded WASM and a bounded worker queue. Use multiple
workers for separate responsibilities only where that simplifies execution,
not as a general worker-pool abstraction. Do not require WebAssembly threads,
SharedArrayBuffer or cross-origin isolation before measurements establish a
need for them. A shared-memory design would introduce deployment headers,
careful ownership rules and provenance complications under concurrent updates.

Use `wgpu` for selected dense operations and their compatible native GPU paths.
Each worker owns its WebGPU device lifecycle. Choose concrete operations for
acceleration; do not make every algorithm a generic CPU/GPU plug-in. Keep
scene evidence and canonical result state outside GPU-resident resources.
Provide CPU computation where it lets the workflow remain functional on a
less capable device, without promising comparable throughput.

Do not require `shader-f16` or other optional device features. Keep
double-precision numerical work on the CPU where appropriate. Transfer data
across JavaScript, WASM and GPU boundaries explicitly. A future optimization
may reduce copies, but the contracts do not assume zero-copy transfer or that
GPU objects can be shared between WebGPU devices or workers.

### Input and vision execution

For the first uploaded-file path, use a browser object URL for the selected
file and the browser's HTML video element to obtain frames. Decode supported
files locally; do not upload the video to a server. Transfer frames or their
normalized pixel data with timing and available camera metadata into the
analysis worker. Transfer closes the sender's `VideoFrame` handle. The
receiving input adapter owns the received frame handle and
closes it after consuming its
pixels or when admission rejects or drops the frame. Releasing the transport
resource must not discard evidence that ADR 0001 requires to remain
resolvable. Bound source-side buffering and link backpressure to frame
admission.

Keep source-specific codec, media-element and scheduling behaviour in the
browser input adapter. The core sees the same canonical records as a later live
camera source. If the initial media-element path prevents useful ordering,
backpressure or throughput, evaluate a worker-side `VideoDecoder` and a
container demuxer behind the same adapter interface. Do not commit to
supporting arbitrary codecs or retaining an entire unbounded video in memory.

Use cheap image and geometry methods for initial hold and route proposals
where sufficient. For model-based vision, use ONNX Runtime Web in its own
vision worker. Its role is to return per-frame evidence with model and
algorithm revisions. The Rust core owns identity resolution and fusion; model
outputs must not write directly to routes or overwrite corrections.

Do not require a learned model or GPU inference to initialize scene and
planning state. This preserves a basic path if a suitable permissive model,
conversion or operator implementation is unavailable. Do not use the ONNX
Runtime WebGPU proxy-worker mode as a way to pass GPU buffers between workers.
The vision and reconstruction workers can require explicit copies between
their independent GPU contexts.

### Reconstruction implementation

Use the Rust SfM components in
[`visloc-rs`](https://github.com/rsasaki0109/visloc-rs) as the first source for
selective adaptation, especially feature extraction, matching, geometric
verification and mapping primitives. Use `wgpu` implementations where they
fit, with CPU alternatives as required by the intended devices.

Do not use the `visloc-rs` browser `sfm-web` `Session` as our scan session.
That interface collects its inputs and calls a full reconstruction pass. It
does not provide the evolving snapshots, evidence provenance and identity or
correction semantics required by ADR 0001. Use or adapt lower-level mapper
operations so the Rust owner can advance bounded work, publish changing camera
and sparse-scene estimates, and reject superseded results.

The reconstruction adapter converts library feature tracks and geometry into
our frame evidence, wall observations and scene snapshots. Library-local point
IDs are not automatically stable hold IDs. The adapter must preserve frame,
region, camera-estimate and algorithm-revision references while our scene
layer associates those observations with holds and routes.

Prefer a narrow dependency or focused upstream changes. If adaptation needs a
fork, retain its upstream revision, local changes and licence notices. The
root `visloc-rs` packages offer MIT or Apache-2.0, but some translated
components require an explicit review of upstream provenance and notice
obligations before we distribute derived source. Code with an unsuitable
licence or unclear obligations is not made acceptable by putting it behind an
adapter.

Initial reconstruction targets camera registration and useful sparse geometry.
Denser clouds, learned depth, splatting and non-monocular sensor paths are not
required for this proof and do not become visible prerequisites of the route
or beta interfaces.

### Scope and tradeoffs

The delivered stack uses permissively licensed code and model artefacts for
this POC. An experiment may be built outside that path for comparison, but
restricted or noncommercial model artefacts remain outside this delivered path
in isolated comparisons. Model
selection must review the exact converted weights, runtime support and
licence rather than inheriting a permissive package's licence by association.

This choice accepts a Rust/WASM build, custom incremental reconstruction
integration and explicit cross-context copies. The greatest implementation
risk is the mapper's incremental stepping and its connection to our evidence
model, not the host UI. The browser may also need to pause or pace video
ingestion while the worker processes a bounded unit of work.

The first stack does not promise full reconstruction quality, all-phone
support or parallel speedup. Its implementation evaluation should record the
actual browser and hardware, input size and format, precision, frame admission,
first useful sparse snapshot, revision latency, memory behaviour and quality
of the reconstructed scene on the same video fixtures. These measurements are
information for replacing internal algorithms, not pretexts for a universal
backend abstraction or an invented accuracy target.

A later native host should reuse the Rust domain core and compatible `wgpu`
operations. Replace the browser input/presentation adapter and browser vision
backend at that boundary. Native bindings, platform store formats and a second
actual client are outside this prototype's scope.

## Alternatives Considered

- **A C++/Emscripten core around OpenCV, COLMAP and Ceres.** This can reuse
  mature numerical implementations, but adds build configuration, explicit
  binding work and separate GPU integration. Threaded execution also brings
  pthread and cross-origin-isolation requirements. The Rust path offers a
  better shared core for this project without requiring those components.
- **A TypeScript-led analysis pipeline.** This simplifies access to media and
  inference APIs and supports an early display quickly. It would spread the
  owning state across JavaScript orchestration, WASM libraries and view state,
  and would weaken reuse of one analysis core by a native host. TypeScript
  remains at the host and worker boundaries instead.
- **Adopt `visloc-rs`'s browser application or WebSfM as the application
  skeleton.** Both show that substantial browser-local reconstruction is
  possible. Their fixed-photo workflows and result models do not satisfy our
  incremental identity and correction contracts. WebSfM also includes a much
  broader photogrammetry application and a substantial TypeScript-owned model
  layer. Select useful implementation pieces instead of inheriting a complete
  product.
- **Implement a small SfM pipeline directly from Rust mathematical and image
  primitives.** This gives full ownership and potentially a narrower
  dependency boundary, but assumes more algorithm risk and initial work than
  adapting useful SfM sources. It remains the fallback if source provenance
  or mapper adaptation prevents selective reuse under our contracts.
- **Require WebGPU acceleration or threaded WASM from the start.** This can
  improve throughput where the implementation supports it, but unnecessarily
  constrains the device and deployment options for the first working path.
  Start with the simpler ownership model and use measurements to choose any
  more complicated execution mechanisms.
- **Use native AR tracking or a server GPU in the first stack.** AR tracking
  can supply useful poses, while server execution simplifies heavy library
  deployment. These options change the input and deployment contracts chosen
  in ADR 0001. They are not needed to evaluate ordinary uploaded-monocular
  wall video in a browser.

## More Information

The governing architecture is
[ADR 0001](0001-2026-12-28-choose-first-poc-architecture.md). The following
primary implementation references support the browser capabilities and the
candidate's limitations:

- [wgpu](https://github.com/gfx-rs/wgpu), including its WASM/WebGPU target and
  browser examples, and the
  [wasm-bindgen worker example](https://rustwasm.github.io/docs/wasm-bindgen/examples/wasm-in-web-worker.html).
- [ONNX Runtime Web](https://onnxruntime.ai/docs/tutorials/web/) and its
  [WebGPU execution provider](https://onnxruntime.ai/docs/tutorials/web/ep-webgpu.html),
  including provider and worker limitations.
- The [WebCodecs specification](https://w3c.github.io/webcodecs/) for encoded
  frames, transferable `VideoFrame` records and the separate demuxing concern.
- [`visloc-rs` SfM browser binding](https://github.com/rsasaki0109/visloc-rs/blob/1c2acd60b4ce2525084de7a380e248f0dc033554/bindings/sfm-web/README.md)
  and its [`Session` interface](https://github.com/rsasaki0109/visloc-rs/blob/1c2acd60b4ce2525084de7a380e248f0dc033554/bindings/sfm-web/src/lib.rs).
  The [licence files](https://github.com/rsasaki0109/visloc-rs/tree/1c2acd60b4ce2525084de7a380e248f0dc033554)
  and these files were reviewed at revision
  `1c2acd60b4ce2525084de7a380e248f0dc033554`.
- [WebSfM architecture](https://github.com/fdahle/websfm/blob/cc1f8e531746c708ebd3eddc1f52d92caed2acff/ARCHITECTURE.md),
  reviewed as an alternative rather than selected as a shared core.

The checked `visloc-rs` browser binding accepts and plans processing for photos,
then invokes its mapper. Its output does not by itself provide a chain of
versioned intermediate wall scenes. Tensor or detection outputs are evidence;
they do not resolve the identity and correction rules by themselves.

No candidate build, wall-video reconstruction or Android-device benchmark has
yet been run. This decision selects the execution and integration approach to
evaluate. If suitable mapper primitives cannot provide a bounded incremental
path without excessive changes, or source provenance blocks their use, compare
a deliberately limited Rust implementation against a changed reconstruction
library choice. Keep that change behind ADR 0001's domain contracts rather than
moving its state authority into a third-party frontend or server.

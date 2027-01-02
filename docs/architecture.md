# Architecture

## Current state

The application is a browser shell for one mutable analysis session. The
session holds six revisioned declaration outputs: evidence, orientation,
gravity, nominal scale, body profile, and route boundaries. These outputs
record caller-declared inputs and source/frame/observation metadata. The Rust
session contains no captured pixels, reconstructed scenes, routes, hold
detections, or plans. Canonical decoded pixels remain in the browser input
adapter.

`crates/analysis` owns all mutable session state, validation, revisions,
retention, and the canonical JSON protocol. Each output is an immutable
self-contained value. The owner retains only the current output of each kind
and bounded current evidence registries. Caller-held old output values remain
inspectable after supersession, disposal, or replacement; old lookups return a
version or release error instead of retained history.

## Runtime boundaries

`app/src/main.ts` constructs one module Web Worker and one `AnalysisClient`.
The entry module exports this client for the page and browser tests. The DOM
shows initialization state and the current session ID. It changes that ID only
after a complete accepted response.

`app/src/video-input.ts` owns local file decoding behind one browser input
adapter. It uses a blob object URL and an HTML video element, then draws each
native frame to a canvas. A canonical frame contains display-oriented, tightly
packed RGBA8 pixels in top-to-bottom row order. It records display dimensions,
byte stride in bytes, coded source dimensions, rotation, forced alpha 255,
signed integer-microsecond timestamps, and source-qualified sequences. Camera
metadata is explicitly unavailable. Native frames and pixel handles have
explicit close contracts. Object URLs stay local and are revoked on failure,
replacement, or close.

`app/src/main.ts` presents the selected video and decoded metadata. It creates
or replaces a session, declares one `recorded-video` source, and declares the
first decoded frame as the selected inspection frame. Codec behavior, media
element behavior, and canonical pixels stay outside the Rust domain. The Rust
session retains evidence metadata only. No video bytes go to the worker or a
server.

`app/src/analysis-client.ts` owns the worker listeners, startup promise,
monotonic request IDs, pending operations, and one authoritative cached
session snapshot. Requests and responses cross the worker boundary as JSON
text. `app/src/protocol.ts` contains the TypeScript wire projection, closed
runtime guards, decimal helpers, and response decoding. Accepted snapshots are
validated and recursively frozen before atomic cache replacement.

Expected rejections, including `worker-error`, reject only their pending
operation. Before Ready, worker and protocol failures reject startup and use
the initialization-error path. After Ready, protocol faults, invalid
correlation, malformed messages, and worker error events use the fatal-runtime
path. Intentional close rejects pending work without an error callback. Every
terminal path removes listeners and terminates the same worker. On `pagehide`,
the host closes the client only when `event.persisted` is false, so a cached
document keeps its worker, Rust owner, client, snapshot, and pending state.

`app/src/worker.ts` loads the generated web-target module and WASM binary,
constructs one adapter owner, and sends the JSON-text `ready` message. It
passes JSON request text to the adapter. Identified malformed commands and
domain rejections return correlated JSON rejection text. Unidentifiable
envelopes make the adapter throw `invalid-request`; the worker lets that fault
reach the fatal worker path. Unexpected caught adapter exceptions become
nonfatal `worker-error` rejections.

## Rust ownership

`crates/analysis/src/lib.rs` exposes the native semantic records, immutable
`Output` and `Snapshot` values, and `SessionOwner` operations. Identities are
typed newtypes with canonical decimal wire forms. `Output` uses immutable
shared ownership; native callers can keep a strong output independently and
downgrade it to a weak handle for release checks.

`crates/analysis/src/domain.rs` owns the current session, evidence
registries, dual revision sequences, bounded capacities, and validation.
Every accepted ordinary mutation increments the global `sessionRevision` once
and the affected declaration kind once, with the previous same-kind revision
as parent. Unchanged kinds keep their output values and revisions. Disposal is
an explicit exception that releases the session at the unchanged old global
revision. Replacement allocates a fresh session ID before releasing the old
session and initializes global and per-kind revisions at 1. Rejected commands
leave registries, counters, revisions, and outputs unchanged.

Source and observation IDs are allocated from checked per-session counters and
are not reused. Frame IDs contain a source ID and a source-assigned positive
`sourceSequence`. The session owner preserves admission gaps and does not
renumber or allocate that ordinal. Frame references validate the parent source
first. A bounded FIFO set of 128 explicit frame-removal markers proves explicit
removal while retained; evicted or never-admitted sequences return
`unknown-frame`. Source capacities are 8 current sources, 128 current frames,
512 current observations, and 128 removal markers. Dependent records must be
removed before their parent.

`crates/analysis/src/protocol.rs` defines the canonical serde request,
response, declaration, and rejection types and the `ProtocolHandler`. The
handler enforces the safe request-ID range and strict increase across
identified envelopes. A larger identified request ID advances the high-water
mark before command decoding, so later malformed-command or domain rejection
consumes that ID. Request IDs require canonical JSON integer tokens without fractional or
exponent notation. JSON number literals outside the finite `f64` range are
unidentifiable envelope faults. Unidentifiable envelopes return a protocol
fault without a response and do not advance the high-water mark. Domain revisions and request
IDs are separate counters.

`crates/analysis-wasm/src/lib.rs` wraps only `ProtocolHandler`. Its single
`handle(&str)` method delegates JSON text and maps unidentifiable protocol
faults to a `JsValue` code string. It holds no session state.

`crates/analysis/src/bin/protocol_vectors.rs` generates deterministic golden
vectors below `build/protocol-vectors/` from the actual Rust codec and handler.
Vectors cover every command, accepted result kind, declaration status,
rejection code, envelope fault, Unicode source-name boundary, and a browser
transport script. The generator validates the relative output path lexically,
rejects symbolic-link and non-directory components with filesystem metadata,
checks canonical containment below the repository build directory, and checks
the `manifest.json` target before writing. It writes only that manifest file.
The generator checks required coverage.

`crates/analysis/src/fixture.rs` and `crates/analysis/src/trace.rs` own canonical
fixture manifests and passive trace records. Fixture loaders validate decimal
strings, dimensions, paths, byte lengths, and SHA-256 digests. Planning fixtures
apply explicit `synthetic` sources through fresh `SessionOwner` and
`ProtocolHandler` instances. Trace events hold caller-measured counters and
monotonic non-negative timestamps with optional session and output revision
references. Pure byte parsers work on native and WASM targets. Native filesystem
loaders reject symbolic links and invalid paths. Trace records are measurement
data and are never replayed into session state.

## Build boundaries

The Cargo workspace contains the native analysis crate and the WASM adapter.
`npm run build:protocol` regenerates golden vectors with `--locked`.
`npm run build:wasm` compiles the adapter for `wasm32-unknown-unknown` and
writes generated bindings to `build/wasm/`. Vite uses that directory as its
public asset source and writes production files to `build/web/`. Generated
vectors stay outside public assets and Git. The worker fetches the generated
JavaScript as a public asset and imports a temporary object URL, which it
revokes after module loading.

Development and production-preview checks use independent Playwright-managed
Vite servers. Both require strict local ports and the Chromium executable set
by `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`.

`npm run build:fixtures` uses two Chromium WebCodecs software-encode passes over
an intercepted HTTPS origin and the native `fixture_vectors` MP4 muxer. It writes
three colour-panel videos, two literal RGBA files, a manifest, and planning and
trace golden vectors below the gitignored `build/fixtures/` directory.
`npm run test:unit` and `npm run test:browser` regenerate these files. Rust tests
build their own inputs and do not read them. This directory stays outside the
Vite `publicDir` and `build/web/`.

`app/src/fixtures.ts` and `app/src/trace.ts` are pure typechecked projections.
`app/src/main.ts` and `app/src/worker.ts` do not import them. Preview tests bundle
them in memory and use isolated WASM owners.

Vite bundles `app/src/video-input.ts` into the main browser asset. It adds no
worker or npm dependency. Preview tests compile `app/src/protocol.ts` and
`app/src/video-input.ts` with `tsc` into a temporary directory below `build/`,
serve the emitted modules in memory, and remove the temporary directory.
Generated MP4 fixtures stay outside public assets.

Manual `npm run inspect:real-wall` reads caller-supplied ignored local video and
metadata paths. It checks bounded MP4 container slices and a streaming SHA-256
digest, then writes one ignored JSON metadata file atomically. It creates no
derived media and makes no decoding or suitability claim.

## Current limitations

Only local desktop Chromium is tested. The Rust application session has
declaration outputs and evidence metadata only. Browser-side decoding does not
provide reconstruction, GPU execution, inference, planning, persistence, a
native host, or analysis results.

Count limits and the request byte cap are design bounds, not measured workload
or performance claims.

Decisions are recorded in [decisions](decisions/).

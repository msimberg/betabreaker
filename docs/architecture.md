# Architecture

## Current state

The application is a browser shell for one empty analysis session. It contains
no video, reconstruction, hold, route, or beta operations.

## Runtime boundaries

`app/src/main.ts` constructs one module Web Worker and one `AnalysisClient`.
The entry module exports this client for the page and browser tests. The DOM
shows initialization state and the current opaque session ID. It changes that
ID only after the corresponding worker response.

`app/src/analysis-client.ts` owns the worker listeners, startup promise, request
IDs, and pending operations. Create and dispose requests use the closed unions
in `app/src/protocol.ts`. Correlated responses match the operation and session
ID. Late responses for completed requests have no effect. Invalid correlation
and unexpected worker events terminate the client.

Before Ready, worker and protocol failures reject the startup promise and call
the initialization-error callback. After Ready, they reject pending work and
call the fatal-runtime callback. Expected adapter error codes reject only their
own operation. Intentional close uses no error callback. Every terminal path
removes the listeners and terminates the same worker. A read-only `readiness`
projection reports current startup, Ready, or closed state. The host checks this
projection when startup settles, so a late callback cannot restore Ready after
close or replace an existing terminal error.

A healthy `NotReadyError` remains visible until actual Ready enables the normal
controls. `ClientClosedError` and other non-adapter operation failures remain
visible and disable the controls. Adapter rejections, including `worker-error`,
remain nonfatal. On `pagehide`, the host closes the client only when
`event.persisted` is false. A document retained for back/forward cache keeps its
client, worker, Rust owner, startup result, and pending state. A fresh document
performs ordinary initialization.

`app/src/worker.ts` loads the generated web-target module and its WASM binary.
It constructs one adapter owner before it sends Ready or accepts requests.
Request exceptions become `rejected` responses. Adapter codes remain separate
from the caught `worker-error` code. Uncaught exceptions outside request
handling reach the client's fatal worker path.

## Rust ownership

`crates/analysis` has no external dependencies. `SessionOwner` contains one
optional empty session and the next session number. Rust generates decimal
session IDs in increasing order and does not reuse them in one owner. Create
rejects an active session. Dispose rejects a missing or mismatched session
without changing the active session. Successful disposal removes the session
before the worker sends its response.

`crates/analysis-wasm` wraps this owner with `wasm-bindgen` 0.2.130. It converts
native failures to stable error codes and rejects malformed decimal IDs. It
contains no session state beyond the wrapped native owner.

## Build boundaries

The Cargo workspace contains the native and adapter crates. `npm run build:wasm`
compiles the adapter for `wasm32-unknown-unknown` and writes generated bindings
to `build/wasm/`. Vite uses that directory as its public asset source and writes
production files to `build/web/`. The one HTML entry and explicit `main.ts`
JavaScript entry keep the exported client singleton after tree shaking. The
worker fetches the generated JavaScript as a public asset and imports a
temporary object URL, which it revokes after module loading. This keeps Vite's
development transform away from the generated public module. TypeScript loads
the generated declaration from the same WASM build output. Generated files are
not source inputs in Git.

Development and production-preview checks use independent Playwright-managed
Vite servers. Both require strict local ports and the Chromium executable set
by `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`.

## Current limitations

Only local desktop Chromium is tested. The session has no domain content. There
is no persistence, native host, media input, GPU execution, inference, worker
pool, or analysis result transport.

Decisions are recorded in [decisions](decisions/).

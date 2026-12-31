import assert from "node:assert/strict";
import test from "node:test";
import {
  AnalysisClient,
  ClientClosedError,
  InitializationError,
  NotReadyError,
  OperationRejectedError,
  RequestIdAllocator,
  WorkerProtocolError,
} from "../../app/src/analysis-client.ts";
import { MAX_REQUEST_ID, MAX_U64 } from "../../app/src/protocol.ts";

class WorkerStub {
  listeners = new Map();
  messages = [];
  additions = 0;
  removals = 0;
  terminations = 0;

  addEventListener(type, listener) {
    this.additions += 1;
    const listeners = this.listeners.get(type) ?? new Set();
    listeners.add(listener);
    this.listeners.set(type, listeners);
  }

  removeEventListener(type, listener) {
    this.removals += 1;
    this.listeners.get(type)?.delete(listener);
  }

  postMessage(message) {
    this.messages.push(message);
  }

  terminate() {
    this.terminations += 1;
  }

  emit(type, event) {
    for (const listener of [...(this.listeners.get(type) ?? [])]) {
      listener(event);
    }
  }

  respond(response) {
    this.emit("message", { data: JSON.stringify(response) });
  }

  respondText(text) {
    this.emit("message", { data: text });
  }

  parsedMessages() {
    return this.messages.map((message) => JSON.parse(message));
  }

  listenerCount() {
    return [...this.listeners.values()].reduce((count, listeners) => count + listeners.size, 0);
  }
}

function declarations() {
  return {
    evidence: { kind: "evidence", sources: [], frames: [], observations: [] },
    orientation: { kind: "orientation", status: "unknown" },
    gravity: { kind: "gravity", status: "unknown" },
    "nominal-scale": { kind: "nominal-scale", status: "undeclared" },
    "body-profile": { kind: "body-profile", status: "undeclared" },
    "route-boundaries": {
      kind: "route-boundaries",
      route: null,
      start: { status: "unresolved" },
      goal: { status: "unresolved" },
    },
  };
}

const KINDS = [
  "evidence",
  "orientation",
  "gravity",
  "nominal-scale",
  "body-profile",
  "route-boundaries",
];

function snapshot(sessionId, sessionRevision = "1", overrides = {}) {
  const baseDeclarations = declarations();
  const outputs = KINDS.map((kind) => {
    const override = overrides[kind] ?? {};
    const number = override.number ?? "1";
    let parent;
    if (override.parent !== undefined) {
      parent = override.parent;
    } else {
      parent = number === "1"
        ? null
        : { sessionId, kind, number: String(BigInt(number) - 1n) };
    }
    return {
      revision: { sessionId, kind, number },
      parent,
      declaration: override.declaration ?? baseDeclarations[kind],
    };
  });
  return { sessionId, sessionRevision, outputs };
}

function acceptedCreate(requestId, sessionId = "1", sessionRevision = "1") {
  const body = snapshot(sessionId, sessionRevision);
  return {
    type: "accepted",
    requestId,
    operation: "create",
    sessionId,
    sessionRevision,
    result: { kind: "snapshot", snapshot: body },
  };
}

function acceptedCurrent(requestId, sessionId, sessionRevision, overrides = {}) {
  return {
    type: "accepted",
    requestId,
    operation: "get-current",
    sessionId,
    sessionRevision,
    result: { kind: "snapshot", snapshot: snapshot(sessionId, sessionRevision, overrides) },
  };
}

function acceptedChanged(requestId, operation, sessionId, sessionRevision, kind, priorNumber, declaration) {
  const overrides = {
    [kind]: {
      number: String(BigInt(priorNumber) + 1n),
      declaration: declaration ?? declarations()[kind],
    },
  };
  const body = snapshot(sessionId, sessionRevision, overrides);
  return {
    type: "accepted",
    requestId,
    operation,
    sessionId,
    sessionRevision,
    result: { kind: "changed", change: kind, snapshot: body },
  };
}

function acceptedReplace(requestId, oldSessionId, newSessionId) {
  const body = snapshot(newSessionId, "1");
  return {
    type: "accepted",
    requestId,
    operation: "replace",
    sessionId: newSessionId,
    sessionRevision: "1",
    result: { kind: "replaced", replacedSessionId: oldSessionId, snapshot: body },
  };
}

function acceptedDispose(requestId, sessionId, sessionRevision) {
  return {
    type: "accepted",
    requestId,
    operation: "dispose",
    sessionId,
    sessionRevision,
    result: { kind: "disposed", disposedSessionId: sessionId },
  };
}

function rejected(requestId, code, operation = null, sessionId = null, currentRevision = null) {
  return {
    type: "rejected",
    requestId,
    operation,
    code,
    message: code,
    sessionId,
    currentRevision,
  };
}

function harness(requestIds) {
  const worker = new WorkerStub();
  const initializationErrors = [];
  const fatalErrors = [];
  const client = new AnalysisClient(worker, {
    onInitializationError: (error) => initializationErrors.push(error),
    onFatalError: (error) => fatalErrors.push(error),
  }, requestIds);
  return { worker, client, initializationErrors, fatalErrors };
}

async function startReady(context) {
  const startup = context.client.start();
  context.worker.respond({ type: "ready" });
  await startup;
  return startup;
}

function assertTerminal(context, phase) {
  assert.equal(context.worker.terminations, 1);
  assert.equal(context.worker.listenerCount(), 0);
  if (phase === "initialization") {
    assert.equal(context.initializationErrors.length, 1);
    assert.equal(context.fatalErrors.length, 0);
  } else {
    assert.equal(context.initializationErrors.length, 0);
    assert.equal(context.fatalErrors.length, 1);
  }
}

test("start returns one promise and adds one listener set", async () => {
  const context = harness();
  assert.equal(context.client.readiness, "starting");
  const startup = context.client.start();
  let resolved = false;
  void startup.then(() => { resolved = true; });
  assert.strictEqual(context.client.start(), startup);
  assert.equal(context.worker.additions, 3);
  await Promise.resolve();
  assert.equal(resolved, false);
  context.worker.respond({ type: "ready" });
  await startup;
  assert.equal(context.client.readiness, "ready");
  assert.equal(resolved, true);
  assert.strictEqual(context.client.start(), startup);
  assert.equal(context.worker.additions, 3);
  assert.deepEqual(context.worker.messages, []);
});

test("operations before Ready reject without IDs or messages", async () => {
  const context = harness();
  void context.client.start();
  await assert.rejects(context.client.createSession(), NotReadyError);
  await assert.rejects(context.client.disposeSession("1", "1"), NotReadyError);
  assert.deepEqual(context.worker.messages, []);
  context.worker.respond({ type: "ready" });
  const created = context.client.createSession();
  assert.deepEqual(context.worker.parsedMessages(), [
    { type: "operation", requestId: 1, command: { operation: "create" } },
  ]);
  context.worker.respond(acceptedCreate(1, "1"));
  const result = await created;
  assert.equal(result.kind, "snapshot");
  assert.equal(result.snapshot.sessionId, "1");
  assert.equal(context.client.currentSession.sessionId, "1");
});

test("initialization-error JSON text is terminal and suppresses later events", async () => {
  const context = harness();
  const startup = context.client.start();
  const rejection = assert.rejects(startup, (error) => {
    assert.ok(error instanceof InitializationError);
    assert.equal(error.message, "WASM request failed");
    return true;
  });
  context.worker.respond({ type: "initialization-error", message: "WASM request failed" });
  await rejection;
  assertTerminal(context, "initialization");
  await assert.rejects(context.client.createSession(), ClientClosedError);
  context.worker.respond({ type: "ready" });
  context.worker.emit("error", { message: "late" });
  context.client.close();
  assertTerminal(context, "initialization");
});

for (const failure of [
  { name: "worker error", emit: (worker) => worker.emit("error", { message: "startup crashed" }) },
  { name: "message error", emit: (worker) => worker.emit("messageerror", { data: null }) },
  { name: "malformed JSON response", emit: (worker) => worker.respondText("{") },
  { name: "non-text response", emit: (worker) => worker.emit("message", { data: { type: "ready" } }) },
  { name: "unknown response type", emit: (worker) => worker.respond({ type: "unknown" }) },
]) {
  test(`${failure.name} before Ready uses only initialization failure`, async () => {
    const context = harness();
    const startup = context.client.start();
    const rejection = assert.rejects(startup, InitializationError);
    failure.emit(context.worker);
    await rejection;
    assertTerminal(context, "initialization");
    context.client.close();
    assertTerminal(context, "initialization");
  });
}

test("close before Ready rejects startup without error callbacks", async () => {
  const context = harness();
  const startup = context.client.start();
  const rejection = assert.rejects(startup, ClientClosedError);
  context.client.close();
  context.client.close();
  await rejection;
  assert.equal(context.client.readiness, "closed");
  await assert.rejects(context.client.createSession(), ClientClosedError);
  assert.equal(context.worker.terminations, 1);
  assert.equal(context.worker.listenerCount(), 0);
  assert.deepEqual(context.initializationErrors, []);
  assert.deepEqual(context.fatalErrors, []);
  assert.deepEqual(context.worker.messages, []);
});

test("interleaved responses resolve only their own increasing request IDs", async () => {
  const context = harness();
  await startReady(context);
  const first = context.client.createSession();
  const second = context.client.createSession();
  assert.deepEqual(context.worker.parsedMessages().map((message) => message.requestId), [1, 2]);
  context.worker.respond(acceptedCreate(2, "8"));
  context.worker.respond(acceptedCreate(1, "7"));
  assert.equal((await first).snapshot.sessionId, "7");
  assert.equal((await second).snapshot.sessionId, "8");
  const disposed = context.client.disposeSession("7", "1");
  const third = context.client.createSession();
  assert.deepEqual(context.worker.parsedMessages().slice(2), [
    { type: "operation", requestId: 3, command: { operation: "dispose", sessionId: "7", expectedRevision: "1" } },
    { type: "operation", requestId: 4, command: { operation: "create" } },
  ]);
  context.worker.respond(acceptedCreate(4, "9"));
  context.worker.respond(acceptedDispose(3, "7", "1"));
  await disposed;
  assert.equal((await third).snapshot.sessionId, "9");
});

test("expected rejections including worker-error are nonfatal", async () => {
  const context = harness();
  await startReady(context);
  const rejectedPromise = context.client.createSession();
  context.worker.respond(rejected(1, "session-exists", "create", "1", "1"));
  await assert.rejects(rejectedPromise, (error) => {
    assert.ok(error instanceof OperationRejectedError);
    assert.equal(error.code, "session-exists");
    return true;
  });
  assert.equal(context.worker.terminations, 0);
  assert.equal(context.client.readiness, "ready");
  const workerError = context.client.getCurrent("1");
  context.worker.respond(rejected(2, "worker-error", null, null, null));
  await assert.rejects(workerError, (error) => error instanceof OperationRejectedError && error.code === "worker-error");
  assert.equal(context.client.readiness, "ready");
  assert.deepEqual(context.fatalErrors, []);
});

test("late and duplicate responses have no effect", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  assert.equal((await created).snapshot.sessionId, "1");
  context.worker.respond(acceptedCreate(1, "99"));
  context.worker.respond(rejected(1, "no-session"));
  assert.equal(context.worker.terminations, 0);
  assert.equal(context.client.currentSession.sessionId, "1");
});

for (const requestId of [0, -1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, "1", null]) {
  test(`malformed response ID ${String(requestId)} is fatal after Ready`, async () => {
    const context = harness();
    await startReady(context);
    const pending = context.client.createSession();
    const rejection = assert.rejects(pending, WorkerProtocolError);
    context.worker.respond({ ...acceptedCreate(1, "1"), requestId });
    await rejection;
    assertTerminal(context, "runtime");
  });
}

test("malformed JSON text response is fatal", async () => {
  const context = harness();
  await startReady(context);
  const pending = context.client.createSession();
  const rejection = assert.rejects(pending, WorkerProtocolError);
  context.worker.respondText("not json");
  await rejection;
  assertTerminal(context, "runtime");
});

test("future response ID rejects pending work and closes the client", async () => {
  const context = harness();
  await startReady(context);
  const pending = context.client.createSession();
  const rejection = assert.rejects(pending, WorkerProtocolError);
  context.worker.respond(acceptedCreate(2, "1"));
  await rejection;
  assertTerminal(context, "runtime");
});

test("wrong operation, session, result kind, and revision arithmetic are fatal", async () => {
  for (const makeResponse of [
    (requestId) => ({
      ...acceptedDispose(requestId, "7", "1"),
      operation: "create",
    }),
    (requestId) => acceptedDispose(requestId, "8", "1"),
    (requestId) => acceptedCreate(requestId, "7"),
    (requestId) => acceptedChanged(requestId, "set-orientation", "7", "9", "orientation", 1),
    (requestId) => acceptedChanged(requestId, "set-orientation", "7", "2", "orientation", 5),
  ]) {
    const context = harness();
    await startReady(context);
    const create = context.client.createSession();
    context.worker.respond(acceptedCreate(1, "7"));
    await create;
    const pending = context.client.disposeSession("7", "1");
    const rejection = assert.rejects(pending, WorkerProtocolError);
    const response = makeResponse(2);
    if (response.operation === "dispose") {
      // A wrong operation or wrong session in a dispose response.
    }
    context.worker.respond(response);
    await rejection;
    assertTerminal(context, "runtime");
  }
});

for (const failure of [
  { name: "worker error", emit: (worker) => worker.emit("error", { message: "runtime crashed" }) },
  { name: "message error", emit: (worker) => worker.emit("messageerror", { data: null }) },
  { name: "unexpected response", emit: (worker) => worker.respond({ type: "surprise" }) },
]) {
  test(`${failure.name} after Ready rejects pending work and is only fatal`, async () => {
    const context = harness();
    await startReady(context);
    const pending = context.client.createSession();
    const rejection = assert.rejects(pending, Error);
    failure.emit(context.worker);
    await rejection;
    assertTerminal(context, "runtime");
    await assert.rejects(context.client.createSession(), ClientClosedError);
    context.client.close();
    assertTerminal(context, "runtime");
  });
}

test("close rejects pending work and ignores later responses", async () => {
  const context = harness();
  await startReady(context);
  const pending = context.client.createSession();
  const rejection = assert.rejects(pending, ClientClosedError);
  context.client.close();
  await rejection;
  assert.equal(context.worker.terminations, 1);
  assert.equal(context.worker.listenerCount(), 0);
  assert.deepEqual(context.initializationErrors, []);
  assert.deepEqual(context.fatalErrors, []);
  context.worker.respond(acceptedCreate(1, "1"));
  context.worker.respond({ type: "ready" });
  await assert.rejects(context.client.disposeSession("1", "1"), ClientClosedError);
  assert.equal(context.worker.messages.length, 1);
});

test("stale rejection before accepted mutation preserves coherent cache", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const first = context.client.setOrientation("1", "1", { status: "unknown" });
  const second = context.client.setGravity("1", "1", { status: "unknown" });
  context.worker.respond(rejected(3, "stale-revision", "set-gravity", "1", "2"));
  await assert.rejects(second, OperationRejectedError);
  assert.equal(context.client.currentSession.sessionRevision, "1");
  context.worker.respond(acceptedChanged(2, "set-orientation", "1", "2", "orientation", 1));
  const result = await first;
  assert.equal(result.kind, "changed");
  assert.equal(result.snapshot.sessionRevision, "2");
  assert.equal(context.client.currentSession.sessionRevision, "2");
  assert.equal(context.client.currentSession.outputs[1].revision.number, "2");
});

test("rejected replacement is diagnostic and later accepted replacement installs global 1", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const rejectedReplace = context.client.replaceSession("1", "1");
  context.worker.respond(rejected(2, "stale-revision", "replace", "1", "1"));
  await assert.rejects(rejectedReplace, OperationRejectedError);
  assert.equal(context.client.currentSession.sessionId, "1");
  const acceptedReplacePromise = context.client.replaceSession("1", "1");
  context.worker.respond(acceptedReplace(3, "1", "2"));
  const result = await acceptedReplacePromise;
  assert.equal(result.replacedSessionId, "1");
  assert.equal(context.client.currentSession.sessionId, "2");
  assert.equal(context.client.currentSession.sessionRevision, "1");
  assert.deepEqual(context.client.currentSession.outputs.map((output) => output.revision.number), ["1", "1", "1", "1", "1", "1"]);
});

test("historical accepted response after replacement resolves caller without changing cache", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const current = context.client.getCurrent("1");
  const replaced = context.client.replaceSession("1", "1");
  context.worker.respond(acceptedReplace(3, "1", "2"));
  await replaced;
  context.worker.respond(acceptedCurrent(2, "1", "1"));
  const historical = await current;
  assert.equal(historical.kind, "snapshot");
  assert.equal(historical.snapshot.sessionId, "1");
  assert.equal(context.client.currentSession.sessionId, "2");
  assert.equal(context.client.currentSession.sessionRevision, "1");
  const disposed = context.client.disposeSession("2", "1");
  context.worker.respond(acceptedDispose(4, "2", "1"));
  await disposed;
  assert.equal(context.client.currentSession, null);
});

test("returned outputs are recursively frozen and not aliased by later updates", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  const createdResult = await created;
  const initialJson = JSON.stringify(createdResult);
  assert.equal(Object.isFrozen(createdResult), true);
  assert.equal(Object.isFrozen(createdResult.snapshot), true);
  assert.equal(Object.isFrozen(createdResult.snapshot.outputs), true);
  assert.equal(Object.isFrozen(createdResult.snapshot.outputs[0].declaration), true);
  assert.equal(Object.isFrozen(createdResult.snapshot.outputs[0].declaration.sources), true);
  assert.equal(Reflect.set(createdResult.snapshot.outputs[0].declaration, "kind", "other"), false);
  const update = context.client.setOrientation("1", "1", { status: "unknown" });
  context.worker.respond(acceptedChanged(2, "set-orientation", "1", "2", "orientation", 1));
  await update;
  assert.equal(JSON.stringify(createdResult), initialJson);
  const dispose = context.client.disposeSession("1", "2");
  context.worker.respond(acceptedDispose(3, "1", "2"));
  await dispose;
  assert.equal(JSON.stringify(createdResult), initialJson);
});

test("local stale and ceiling rejections send nothing and preserve client state", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  await assert.rejects(
    context.client.setOrientation("1", "2", { status: "unknown" }),
    (error) => error instanceof OperationRejectedError && error.code === "stale-revision",
  );
  assert.equal(context.worker.messages.length, 1);
  const gravity = context.client.setGravity("1", "1", { status: "unknown" });
  assert.equal(context.worker.parsedMessages().at(-1).requestId, 2);
  context.worker.respond(acceptedChanged(2, "set-gravity", "1", "2", "gravity", 1));
  await gravity;
  const maxCurrent = context.client.getCurrent("1");
  const overrides = Object.fromEntries(KINDS.map((kind) => [kind, {
    number: MAX_U64.toString(),
    parent: { sessionId: "1", kind, number: (MAX_U64 - 1n).toString() },
  }]));
  context.worker.respond(acceptedCurrent(3, "1", MAX_U64.toString(), overrides));
  await maxCurrent;
  assert.equal(context.worker.messages.length, 3);
  await assert.rejects(
    context.client.setOrientation("1", MAX_U64.toString(), { status: "unknown" }),
    (error) => error instanceof OperationRejectedError && error.code === "id-exhausted",
  );
  assert.equal(context.worker.messages.length, 3);
  const disposed = context.client.disposeSession("1", MAX_U64.toString());
  assert.equal(context.worker.parsedMessages().at(-1).requestId, 4);
  context.worker.respond(acceptedDispose(4, "1", MAX_U64.toString()));
  await disposed;
  assert.equal(context.client.currentSession, null);
});

test("local affected-kind ceiling rejects only that kind without consuming an ID", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "2"));
  await created;
  const current = context.client.getCurrent("2");
  const overrides = {
    orientation: {
      number: MAX_U64.toString(),
      parent: { sessionId: "2", kind: "orientation", number: (MAX_U64 - 1n).toString() },
    },
    gravity: {
      number: "2",
      parent: { sessionId: "2", kind: "gravity", number: "1" },
    },
  };
  context.worker.respond(acceptedCurrent(2, "2", "5", overrides));
  await current;
  await assert.rejects(
    context.client.setOrientation("2", "5", { status: "unknown" }),
    (error) => error instanceof OperationRejectedError && error.code === "id-exhausted",
  );
  assert.equal(context.worker.messages.length, 2);
  const gravity = context.client.setGravity("2", "5", { status: "unknown" });
  assert.equal(context.worker.parsedMessages().at(-1).requestId, 3);
  const gravityOverrides = { ...overrides, gravity: {
    number: "3",
    parent: { sessionId: "2", kind: "gravity", number: "2" },
  } };
  context.worker.respond({
    type: "accepted",
    requestId: 3,
    operation: "set-gravity",
    sessionId: "2",
    sessionRevision: "6",
    result: { kind: "changed", change: "gravity", snapshot: snapshot("2", "6", gravityOverrides) },
  });
  const result = await gravity;
  assert.equal(result.snapshot.sessionRevision, "6");
});

test("request ID allocator ceiling and local client exhaustion are nonfatal", async () => {
  const allocator = new RequestIdAllocator(MAX_REQUEST_ID - 1);
  assert.equal(allocator.next(), MAX_REQUEST_ID);
  assert.throws(() => allocator.next(), (error) => error instanceof OperationRejectedError && error.code === "id-exhausted");
  const context = harness(new RequestIdAllocator(MAX_REQUEST_ID - 1));
  await startReady(context);
  const created = context.client.createSession();
  assert.equal(context.worker.parsedMessages()[0].requestId, MAX_REQUEST_ID);
  context.worker.respond(acceptedCreate(MAX_REQUEST_ID, "1"));
  await created;
  await assert.rejects(
    context.client.getCurrent("1"),
    (error) => error instanceof OperationRejectedError && error.code === "id-exhausted",
  );
  assert.equal(context.worker.messages.length, 1);
  assert.equal(context.client.readiness, "ready");
  assert.equal(context.client.currentSession.sessionId, "1");
  assert.equal(context.worker.terminations, 0);
  assert.equal(context.worker.additions, 3);
});

test("accepted mutation must return global R+1 and affected-kind+1", async () => {
  for (const [sessionRevision, priorNumber] of [["3", 1], ["2", 2]]) {
    const context = harness();
    await startReady(context);
    const created = context.client.createSession();
    context.worker.respond(acceptedCreate(1, "1"));
    await created;
    const pending = context.client.setOrientation("1", "1", { status: "unknown" });
    const rejection = assert.rejects(pending, WorkerProtocolError);
    context.worker.respond(acceptedChanged(2, "set-orientation", "1", sessionRevision, "orientation", priorNumber));
    await rejection;
    assertTerminal(context, "runtime");
  }
});

test("wrong expected revision at global ceiling keeps cache and consumes no local request ID", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const current = context.client.getCurrent("1");
  const overrides = Object.fromEntries(KINDS.map((kind) => [kind, {
    number: MAX_U64.toString(),
    parent: { sessionId: "1", kind, number: (MAX_U64 - 1n).toString() },
  }]));
  context.worker.respond(acceptedCurrent(2, "1", MAX_U64.toString(), overrides));
  await current;
  const beforeSnapshot = JSON.stringify(context.client.currentSession);
  const messagesBefore = context.worker.messages.length;
  await assert.rejects(
    context.client.disposeSession("1", (MAX_U64 - 1n).toString()),
    (error) => error instanceof OperationRejectedError && error.code === "stale-revision",
  );
  assert.equal(context.worker.messages.length, messagesBefore);
  assert.equal(JSON.stringify(context.client.currentSession), beforeSnapshot);
  assert.equal(context.client.readiness, "ready");
  const disposed = context.client.disposeSession("1", MAX_U64.toString());
  assert.equal(context.worker.parsedMessages().at(-1).requestId, 3);
  context.worker.respond(acceptedDispose(3, "1", MAX_U64.toString()));
  await disposed;
  assert.equal(context.client.currentSession, null);
});

test("pipelined mutation without cached prior kind resolves and installs complete snapshot", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  const declared = context.client.declareSource("1", "1", { kind: "synthetic", name: "source" });
  assert.deepEqual(context.worker.parsedMessages().map((message) => message.requestId), [1, 2]);
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const declaration = {
    kind: "evidence",
    sources: [{ sourceId: "1", kind: "synthetic", name: "source" }],
    frames: [],
    observations: [],
  };
  context.worker.respond(acceptedChanged(2, "declare-source", "1", "2", "evidence", 1, declaration));
  const result = await declared;
  assert.equal(result.kind, "changed");
  assert.equal(result.change, "evidence");
  assert.equal(result.snapshot.sessionRevision, "2");
  assert.equal(result.snapshot.outputs[0].revision.number, "2");
  assert.deepEqual(result.snapshot.outputs[0].declaration, declaration);
  assert.equal(context.client.readiness, "ready");
  assert.equal(context.client.currentSession.sessionRevision, "2");
  assert.equal(JSON.stringify(context.client.currentSession), JSON.stringify(result.snapshot));
  assert.equal(Object.isFrozen(result), true);
  assert.equal(context.worker.terminations, 0);
  assert.deepEqual(context.fatalErrors, []);
});

test("pipelined mutation still rejects wrong change kind or revision as fatal", async () => {
  const declaration = {
    kind: "evidence",
    sources: [{ sourceId: "1", kind: "synthetic", name: "source" }],
    frames: [],
    observations: [],
  };
  for (const makeResponse of [
    (requestId) => acceptedChanged(requestId, "declare-source", "1", "2", "gravity", 1),
    (requestId) => acceptedChanged(requestId, "declare-source", "1", "3", "evidence", 1, declaration),
    (requestId) => ({
      ...acceptedChanged(requestId, "declare-source", "1", "2", "evidence", 1, declaration),
      sessionId: "2",
    }),
  ]) {
    const context = harness();
    await startReady(context);
    const created = context.client.createSession();
    const declared = context.client.declareSource("1", "1", { kind: "synthetic", name: "source" });
    context.worker.respond(acceptedCreate(1, "1"));
    await created;
    const rejection = assert.rejects(declared, WorkerProtocolError);
    context.worker.respond(makeResponse(2));
    await rejection;
    assertTerminal(context, "runtime");
  }
});

test("pipelined accepted mutation after replacement resolves without changing new cache", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  const declared = context.client.declareSource("1", "1", { kind: "synthetic", name: "source" });
  context.worker.respond(acceptedCreate(1, "1"));
  await created;
  const replaced = context.client.replaceSession("1", "1");
  context.worker.respond(acceptedReplace(3, "1", "2"));
  await replaced;
  const declaration = {
    kind: "evidence",
    sources: [{ sourceId: "1", kind: "synthetic", name: "source" }],
    frames: [],
    observations: [],
  };
  context.worker.respond(acceptedChanged(2, "declare-source", "1", "2", "evidence", 1, declaration));
  const historical = await declared;
  assert.equal(historical.snapshot.sessionId, "1");
  assert.equal(historical.snapshot.sessionRevision, "2");
  assert.deepEqual(historical.snapshot.outputs[0].declaration, declaration);
  assert.equal(context.client.currentSession.sessionId, "2");
  assert.equal(context.client.currentSession.sessionRevision, "1");
  assert.deepEqual(
    context.client.currentSession.outputs.map((output) => output.revision.number),
    ["1", "1", "1", "1", "1", "1"],
  );
  assert.equal(context.client.readiness, "ready");
  assert.equal(context.worker.terminations, 0);
  assert.deepEqual(context.fatalErrors, []);
});


test("client API rejects unpaired surrogate source names before posting and follows fatal cleanup", async () => {
  for (const name of ["\uD800", "\uDC00", "ok\uD800bad", "ok\uDC00bad"]) {
    const context = harness();
    await startReady(context);
    const created = context.client.createSession();
    context.worker.respond(acceptedCreate(1, "1"));
    await created;
    const other = context.client.getCurrent("1");
    const messagesBefore = context.worker.messages.length;
    const pending = context.client.declareSource("1", "1", { kind: "synthetic", name });
    await assert.rejects(
      pending,
      (error) => error instanceof TypeError
        && /invalid-request: request contains an unpaired UTF-16 surrogate/.test(error.message),
    );
    await assert.rejects(
      other,
      (error) => error instanceof TypeError
        && /invalid-request: request contains an unpaired UTF-16 surrogate/.test(error.message),
    );
    assert.equal(context.worker.messages.length, messagesBefore);
    assert.equal(context.worker.terminations, 1);
    assert.equal(context.client.readiness, "closed");
    assert.equal(context.client.currentSession, null);
    assert.equal(context.worker.listenerCount(), 0);
    assert.equal(context.fatalErrors.length, 1);
  }
});

import assert from "node:assert/strict";
import test from "node:test";
import {
  AnalysisClient,
  ClientClosedError,
  InitializationError,
  NotReadyError,
  OperationRejectedError,
  WorkerProtocolError,
} from "../../app/src/analysis-client.ts";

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
    this.emit("message", { data: response });
  }

  listenerCount() {
    return [...this.listeners.values()].reduce((count, listeners) => count + listeners.size, 0);
  }
}

function harness() {
  const worker = new WorkerStub();
  const initializationErrors = [];
  const fatalErrors = [];
  const client = new AnalysisClient(worker, {
    onInitializationError: (error) => initializationErrors.push(error),
    onFatalError: (error) => fatalErrors.push(error),
  });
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
  void startup.then(() => {
    resolved = true;
  });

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
  await assert.rejects(context.client.disposeSession("1"), NotReadyError);
  assert.deepEqual(context.worker.messages, []);

  context.worker.respond({ type: "ready" });
  const created = context.client.createSession();
  assert.deepEqual(context.worker.messages, [{ type: "create", requestId: 1 }]);
  context.worker.respond({ type: "created", requestId: 1, sessionId: "1" });
  assert.equal(await created, "1");
});

test("the real initialization error is terminal and suppresses later events", async () => {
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
  assert.strictEqual(context.client.start(), startup);
  await assert.rejects(startup, InitializationError);
  await assert.rejects(context.client.createSession(), ClientClosedError);

  context.worker.respond({ type: "ready" });
  context.worker.emit("error", { message: "late" });
  context.client.close();
  assertTerminal(context, "initialization");
});

for (const failure of [
  { name: "worker error", emit: (worker) => worker.emit("error", { message: "startup crashed" }) },
  { name: "message error", emit: (worker) => worker.emit("messageerror", { data: null }) },
  { name: "protocol failure", emit: (worker) => worker.respond({ type: "unknown" }) },
]) {
  test(`${failure.name} before Ready uses only initialization failure`, async () => {
    const context = harness();
    const startup = context.client.start();
    const rejection = assert.rejects(startup, InitializationError);

    failure.emit(context.worker);
    await rejection;
    assertTerminal(context, "initialization");
    assert.match(context.initializationErrors[0].message, /startup|message|response/);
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
  assert.strictEqual(context.client.start(), startup);
  await assert.rejects(startup, ClientClosedError);
  assert.equal(context.worker.terminations, 1);
  assert.equal(context.worker.listenerCount(), 0);
  assert.deepEqual(context.initializationErrors, []);
  assert.deepEqual(context.fatalErrors, []);

  context.worker.respond({ type: "ready" });
  await assert.rejects(context.client.createSession(), ClientClosedError);
  assert.deepEqual(context.worker.messages, []);
});

test("interleaved responses resolve only their own increasing request IDs", async () => {
  const context = harness();
  await startReady(context);
  const first = context.client.createSession();
  const second = context.client.createSession();

  assert.deepEqual(context.worker.messages.map((message) => message.requestId), [1, 2]);
  context.worker.respond({ type: "created", requestId: 2, sessionId: "8" });
  context.worker.respond({ type: "created", requestId: 1, sessionId: "7" });
  assert.equal(await first, "7");
  assert.equal(await second, "8");

  const disposed = context.client.disposeSession("7");
  const third = context.client.createSession();
  assert.deepEqual(context.worker.messages.slice(2), [
    { type: "dispose", requestId: 3, sessionId: "7" },
    { type: "create", requestId: 4 },
  ]);
  context.worker.respond({ type: "created", requestId: 4, sessionId: "9" });
  context.worker.respond({ type: "disposed", requestId: 3, sessionId: "7" });
  await disposed;
  assert.equal(await third, "9");
});

test("expected rejection is nonfatal and later requests still work", async () => {
  const context = harness();
  await startReady(context);
  const rejected = context.client.createSession();
  context.worker.respond({
    type: "rejected",
    requestId: 1,
    code: "session-exists",
    message: "A session is active",
  });

  await assert.rejects(rejected, (error) => {
    assert.ok(error instanceof OperationRejectedError);
    assert.equal(error.code, "session-exists");
    return true;
  });
  assert.equal(context.worker.terminations, 0);
  assert.equal(context.client.readiness, "ready");
  assert.deepEqual(context.initializationErrors, []);
  assert.deepEqual(context.fatalErrors, []);

  const created = context.client.createSession();
  context.worker.respond({ type: "created", requestId: 2, sessionId: "2" });
  assert.equal(await created, "2");
});

test("late and duplicate responses have no effect", async () => {
  const context = harness();
  await startReady(context);
  const created = context.client.createSession();
  context.worker.respond({ type: "created", requestId: 1, sessionId: "1" });
  assert.equal(await created, "1");

  context.worker.respond({ type: "created", requestId: 1, sessionId: "changed" });
  context.worker.respond({ type: "rejected", requestId: 1, code: "no-session", message: "late" });
  assert.equal(context.worker.terminations, 0);
  assert.deepEqual(context.initializationErrors, []);
  assert.deepEqual(context.fatalErrors, []);
});

for (const requestId of [0, -1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, "1", null]) {
  test(`malformed response ID ${String(requestId)} is fatal after Ready`, async () => {
    const context = harness();
    await startReady(context);
    const pending = context.client.createSession();
    const rejection = assert.rejects(pending, WorkerProtocolError);

    context.worker.respond({ type: "created", requestId, sessionId: "1" });
    await rejection;
    assertTerminal(context, "runtime");
  });
}

test("a future response ID rejects pending work and closes the client", async () => {
  const context = harness();
  const startup = await startReady(context);
  const pending = context.client.createSession();
  const rejection = assert.rejects(pending, WorkerProtocolError);

  context.worker.respond({ type: "created", requestId: 2, sessionId: "1" });
  await rejection;
  await startup;
  assertTerminal(context, "runtime");
  context.client.close();
  assertTerminal(context, "runtime");
});

test("a response for the wrong operation is fatal", async () => {
  const context = harness();
  await startReady(context);
  const pending = context.client.disposeSession("7");
  const rejection = assert.rejects(pending, WorkerProtocolError);

  context.worker.respond({ type: "created", requestId: 1, sessionId: "7" });
  await rejection;
  assertTerminal(context, "runtime");
});

test("a response for the wrong session is fatal", async () => {
  const context = harness();
  await startReady(context);
  const pending = context.client.disposeSession("7");
  const rejection = assert.rejects(pending, WorkerProtocolError);

  context.worker.respond({ type: "disposed", requestId: 1, sessionId: "8" });
  await rejection;
  assertTerminal(context, "runtime");
});

for (const failure of [
  { name: "worker error", emit: (worker) => worker.emit("error", { message: "runtime crashed" }) },
  { name: "message error", emit: (worker) => worker.emit("messageerror", { data: null }) },
  { name: "unexpected response", emit: (worker) => worker.respond({ type: "surprise" }) },
]) {
  test(`${failure.name} after Ready rejects pending work and is only fatal`, async () => {
    const context = harness();
    const startup = await startReady(context);
    const pending = context.client.createSession();
    const rejection = assert.rejects(pending, Error);

    failure.emit(context.worker);
    await rejection;
    await startup;
    assertTerminal(context, "runtime");
    await assert.rejects(context.client.createSession(), ClientClosedError);

    context.worker.respond({ type: "created", requestId: 1, sessionId: "1" });
    context.worker.emit("error", { message: "late" });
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

  context.worker.respond({ type: "created", requestId: 1, sessionId: "1" });
  context.worker.respond({ type: "ready" });
  await assert.rejects(context.client.disposeSession("1"), ClientClosedError);
  assert.equal(context.worker.messages.length, 1);
});

import assert from "node:assert/strict";
import test from "node:test";

let importCounter = 0;

function element() {
  const listeners = new Map();
  return {
    dataset: {},
    files: null,
    disabled: false,
    textContent: "",
    addEventListener(type, listener) {
      listeners.set(type, listener);
    },
    dispatch(type) {
      listeners.get(type)?.({ type });
    },
    removeAttribute() {},
    load() {},
  };
}

async function loadHost() {
  const elements = Object.fromEntries(
    ["status", "session", "error", "create", "dispose", "video-file", "video-preview", "video-status", "video-metadata"].map((id) => [id, element()]),
  );
  const workers = [];
  const eventListeners = new Map();

  class WorkerStub {
    listeners = new Map();
    terminations = 0;

    constructor() {
      workers.push(this);
    }

    addEventListener(type, listener) {
      const listeners = this.listeners.get(type) ?? new Set();
      listeners.add(listener);
      this.listeners.set(type, listeners);
    }

    removeEventListener(type, listener) {
      this.listeners.get(type)?.delete(listener);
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
  }

  globalThis.document = {
    getElementById(id) {
      return elements[id] ?? null;
    },
  };
  globalThis.Worker = WorkerStub;
  globalThis.addEventListener = (type, listener) => {
    eventListeners.set(type, listener);
  };

  importCounter += 1;
  const { analysisClient: client } = await import(
    `../../app/src/main.ts?host-test=${importCounter}`
  );
  return { client, elements, eventListeners, worker: workers[0] };
}

function settle() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

test("a fulfilled startup callback cannot reopen a closed host", async () => {
  const { client, elements, worker } = await loadHost();
  const startup = client.start();
  elements.create.dispatch("click");
  await settle();
  assert.match(elements.error.textContent, /NotReadyError/);
  assert.equal(elements.create.disabled, true);

  worker.respond({ type: "ready" });
  client.close();
  await startup;
  await settle();

  assert.equal(client.readiness, "closed");
  assert.equal(elements.status.dataset.state, "closed");
  assert.match(elements.status.textContent, /ClientClosedError/);
  assert.notEqual(elements.status.textContent, "Ready");
  assert.equal(elements.create.disabled, true);
  assert.equal(elements.dispose.disabled, true);
  assert.equal(worker.terminations, 1);
});

test("fatal state takes precedence over a fulfilled startup callback", async () => {
  const { client, elements, worker } = await loadHost();
  const startup = client.start();

  worker.respond({ type: "ready" });
  worker.emit("error", { message: "runtime failed before startup render" });
  await startup;
  await settle();

  assert.equal(client.readiness, "closed");
  assert.equal(elements.status.dataset.state, "fatal-runtime");
  assert.match(elements.status.textContent, /runtime failed before startup render/);
  assert.notEqual(elements.status.textContent, "Ready");
  assert.equal(elements.create.disabled, true);
  assert.equal(elements.dispose.disabled, true);
  assert.equal(worker.terminations, 1);
});

test("initialization failure replaces a transient not-ready error", async () => {
  const { client, elements, worker } = await loadHost();
  const startup = client.start();
  const rejection = assert.rejects(startup, /WASM initialization failed/);
  elements.create.dispatch("click");
  await settle();
  assert.match(elements.error.textContent, /NotReadyError/);

  worker.respond({ type: "initialization-error", message: "WASM initialization failed" });
  await rejection;
  await settle();

  assert.equal(client.readiness, "closed");
  assert.equal(elements.status.dataset.state, "initialization-error");
  assert.match(elements.status.textContent, /WASM initialization failed/);
  assert.equal(elements.error.textContent, "");
  assert.equal(elements.create.disabled, true);
  assert.equal(elements.dispose.disabled, true);
  assert.equal(worker.terminations, 1);
});

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";

const manifest = JSON.parse(
  readFileSync(new URL("../../../build/protocol-vectors/manifest.json", import.meta.url), "utf8"),
);
const transportScript = manifest.scripts.find((script) => script.name === "browser-transport");

async function entryModuleUrl(page) {
  const source = await page.locator('script[type="module"]').getAttribute("src");
  if (!source) {
    throw new Error("The entry module script is missing");
  }
  return new URL(source, page.url()).href;
}

async function installObserver(page) {
  await page.addInitScript(() => {
    const observation = {
      requests: [],
      responses: [],
      workerConstructions: 0,
      mode: "normal",
    };
    Object.defineProperty(globalThis, "__protocolObservation", { value: observation });
    const NativeWorker = globalThis.Worker;
    globalThis.Worker = new Proxy(NativeWorker, {
      construct(target, args) {
        const worker = Reflect.construct(target, args);
        if (args[1]?.name === "analysis") {
          observation.workerConstructions += 1;
          worker.addEventListener("message", (event) => {
            if (typeof event.data === "string") {
              observation.responses.push(event.data);
            }
          });
          return new Proxy(worker, {
            get(realWorker, property) {
              if (property === "postMessage") {
                return (message) => {
                  let outgoing = message;
                  if (typeof message === "string") {
                    observation.requests.push(message);
                    if (observation.mode === "malformed-command") {
                      observation.mode = "normal";
                      const value = JSON.parse(message);
                      if (value && typeof value.command === "object" && value.command !== null) {
                        value.command.extra = true;
                      }
                      outgoing = JSON.stringify(value);
                    } else if (observation.mode === "fractional-request-id") {
                      observation.mode = "normal";
                      outgoing = message.replace(/"requestId":([0-9]+)/, '"requestId":$1.0');
                    } else if (observation.mode === "exponent-request-id") {
                      observation.mode = "normal";
                      outgoing = message.replace(/"requestId":([0-9]+)/, '"requestId":$1e0');
                    } else if (
                      observation.mode === "out-of-range-scale-positive"
                      || observation.mode === "out-of-range-scale-negative"
                    ) {
                      const negative = observation.mode === "out-of-range-scale-negative";
                      observation.mode = "normal";
                      outgoing = message.replace(
                        /"sceneUnitsPerNominalUnit":-?[0-9.eE+]+/,
                        `"sceneUnitsPerNominalUnit":${negative ? "-" : ""}1e400`,
                      );
                    } else if (
                      observation.mode === "lone-high-surrogate"
                      || observation.mode === "lone-low-surrogate"
                      || observation.mode === "surrogate-pair-escape"
                    ) {
                      const mode = observation.mode;
                      observation.mode = "normal";
                      const name = mode === "lone-high-surrogate"
                        ? '"name":"ok\\ud800bad"'
                        : mode === "lone-low-surrogate"
                          ? '"name":"ok\\udc00bad"'
                          : '"name":"ok\\ud83d\\ude00岩"';
                      outgoing = message.replace(/"name":"[^"]*"/, name);
                    } else if (observation.mode === "missing-request-id") {
                      observation.mode = "normal";
                      const value = JSON.parse(message);
                      delete value.requestId;
                      outgoing = JSON.stringify(value);
                    }
                  }
                  return realWorker.postMessage(outgoing);
                };
              }
              const value = Reflect.get(realWorker, property, realWorker);
              return typeof value === "function" ? value.bind(realWorker) : value;
            },
          });
        }
        return worker;
      },
    });
  });
}

async function observation(page) {
  return page.evaluate(() => globalThis.__protocolObservation);
}

test("real browser transport replays canonical golden requests and responses", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const expectedResults = transportScript.steps.map((step) => JSON.parse(step.responseText).result);

  const outcome = await page.evaluate(async ({ moduleUrl, steps }) => {
    const module = await import(moduleUrl);
    const client = module.analysisClient;
    const results = [];
    const retained = [];
    let createdJson = null;
    let bodyJson = null;
    for (const step of steps) {
      const request = JSON.parse(step.requestText);
      const command = request.command;
      let result;
      switch (command.operation) {
        case "create": result = await client.createSession(); break;
        case "replace": result = await client.replaceSession(command.sessionId, command.expectedRevision); break;
        case "dispose": result = await client.disposeSession(command.sessionId, command.expectedRevision); break;
        case "get-current": result = await client.getCurrent(command.sessionId); break;
        case "get-output": result = await client.getOutput(command.sessionId, command.revision); break;
        case "declare-source": result = await client.declareSource(command.sessionId, command.expectedRevision, command.input); break;
        case "declare-frame": result = await client.declareFrame(command.sessionId, command.expectedRevision, command.input); break;
        case "declare-observation": result = await client.declareObservation(command.sessionId, command.expectedRevision, command.input); break;
        case "set-orientation": result = await client.setOrientation(command.sessionId, command.expectedRevision, command.input); break;
        case "set-gravity": result = await client.setGravity(command.sessionId, command.expectedRevision, command.input); break;
        case "set-nominal-scale": result = await client.setNominalScale(command.sessionId, command.expectedRevision, command.input); break;
        case "set-body-profile": result = await client.setBodyProfile(command.sessionId, command.expectedRevision, command.input); break;
        case "set-route-boundaries": result = await client.setRouteBoundaries(command.sessionId, command.expectedRevision, command.input); break;
        default: throw new Error(`Unsupported operation ${command.operation}`);
      }
      if (command.operation === "create") {
        createdJson = JSON.stringify(result);
      }
      if (command.operation === "set-body-profile") {
        bodyJson = JSON.stringify(result);
      }
      results.push(result);
      retained.push(result);
    }
    const refreeze = (value) => {
      if (value === null || typeof value !== "object") return true;
      if (!Object.isFrozen(value)) return false;
      return Object.values(value).every(refreeze);
    };
    const created = retained[0];
    const body = retained.find((result) => result.kind === "changed" && result.change === "body-profile");
    return {
      results,
      moduleKeys: Object.keys(module).sort(),
      frozen: retained.every(refreeze),
      mutationRejected: Reflect.set(created.snapshot.outputs[0].declaration, "kind", "other") === false,
      createdUnchanged: JSON.stringify(created) === createdJson,
      bodyUnchanged: JSON.stringify(body) === bodyJson,
      nestedInspectable: created.snapshot.outputs[0].declaration.kind === "evidence"
        && Array.isArray(created.snapshot.outputs[0].declaration.sources),
    };
  }, { moduleUrl: url, steps: transportScript.steps });

  const worker = await workerPromise;
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  assert.deepEqual(outcome.moduleKeys, ["analysisClient"]);
  assert.equal(outcome.frozen, true);
  assert.equal(outcome.mutationRejected, true);
  assert.equal(outcome.createdUnchanged, true);
  assert.equal(outcome.bodyUnchanged, true);
  assert.equal(outcome.nestedInspectable, true);
  assert.deepEqual(outcome.results, expectedResults);
  assert.equal(observed.responses[0], '{"type":"ready"}');
  assert.deepEqual(
    observed.responses.slice(1),
    transportScript.steps.map((step) => step.responseText),
  );
  assert.deepEqual(
    observed.requests.map((text) => JSON.parse(text)),
    transportScript.steps.map((step) => JSON.parse(step.requestText)),
  );
  expect(await worker.evaluate(() => self.name)).toBe("analysis");
  expect(page.workers().length).toBe(1);
});

test("identified malformed command is nonfatal and preserves the worker session", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const result = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    const declared = await client.declareSource(sessionId, created.snapshot.sessionRevision, {
      kind: "synthetic",
      name: "source",
    });
    const revision = declared.snapshot.sessionRevision;
    globalThis.__protocolObservation.mode = "malformed-command";
    let rejectedCode = null;
    try {
      await client.setOrientation(sessionId, revision, { status: "unknown" });
    } catch (error) {
      rejectedCode = error.code;
    }
    const current = await client.getCurrent(sessionId);
    return {
      rejectedCode,
      readiness: client.readiness,
      sessionRevision: current.snapshot.sessionRevision,
      cachedRevision: client.currentSession.sessionRevision,
    };
  }, url);
  assert.equal(result.rejectedCode, "invalid-request");
  assert.equal(result.readiness, "ready");
  assert.equal(result.sessionRevision, "2");
  assert.equal(result.cachedRevision, "2");
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  assert.ok(observed.responses.some((text) => text.includes('"code":"invalid-request"')));
  expect(page.workers().length).toBe(1);
  await workerPromise;
});

test("unidentifiable envelope rejects pending work and follows fatal runtime cleanup", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const worker = await workerPromise;
  const workerClosed = new Promise((resolve) => worker.once("close", resolve));
  const outcome = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    globalThis.__protocolObservation.mode = "missing-request-id";
    let pendingName = null;
    try {
      await client.getCurrent(sessionId);
    } catch (error) {
      pendingName = error.name;
    }
    return {
      pendingName,
      readiness: client.readiness,
      state: document.querySelector("#status").dataset.state,
      sessionText: document.querySelector("#session").textContent,
    };
  }, url);
  await workerClosed;
  assert.equal(outcome.readiness, "closed");
  assert.equal(outcome.state, "fatal-runtime");
  assert.equal(outcome.sessionText, "No session");
  assert.match(outcome.pendingName, /Error/);
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  assert.equal(observed.responses[0], '{"type":"ready"}');
  expect(page.workers().length).toBe(0);
});

test("old session commands stay rejected after replacement while retained values stay frozen", async ({ page }) => {
  await installObserver(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const result = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const oldSession = created.snapshot.sessionId;
    const declared = await client.declareSource(oldSession, created.snapshot.sessionRevision, {
      kind: "synthetic",
      name: "retained-source",
    });
    const oldSnapshot = declared.snapshot;
    const oldJson = JSON.stringify(oldSnapshot);
    const replaced = await client.replaceSession(oldSession, oldSnapshot.sessionRevision);
    let oldCode = null;
    try {
      await client.getCurrent(oldSession);
    } catch (error) {
      oldCode = error.code;
    }
    const newSession = replaced.snapshot.sessionId;
    const current = await client.getCurrent(newSession);
    const refreeze = (value) => {
      if (value === null || typeof value !== "object") return true;
      if (!Object.isFrozen(value)) return false;
      return Object.values(value).every(refreeze);
    };
    return {
      oldCode,
      newSession,
      newRevision: current.snapshot.sessionRevision,
      oldUnchanged: JSON.stringify(oldSnapshot) === oldJson,
      oldFrozen: refreeze(oldSnapshot),
      oldSource: oldSnapshot.outputs[0].declaration.sources[0].name,
      readiness: client.readiness,
    };
  }, url);
  assert.equal(result.oldCode, "session-mismatch");
  assert.equal(result.newRevision, "1");
  assert.equal(result.oldUnchanged, true);
  assert.equal(result.oldFrozen, true);
  assert.equal(result.oldSource, "retained-source");
  assert.equal(result.readiness, "ready");
  expect(page.workers().length).toBe(1);
});

for (const mode of [
  "fractional-request-id",
  "exponent-request-id",
  "out-of-range-scale-positive",
  "out-of-range-scale-negative",
]) {
  test(`unidentifiable raw numeric envelope ${mode} is fatal without a rejection response`, async ({ page }) => {
    await installObserver(page);
    const workerPromise = page.waitForEvent("worker");
    await page.goto("/");
    await expect(page.locator("#status")).toHaveText("Ready");
    const url = await entryModuleUrl(page);
    const worker = await workerPromise;
    const workerClosed = new Promise((resolve) => worker.once("close", resolve));
    const outcome = await page.evaluate(async ({ moduleUrl, mode }) => {
      const { analysisClient: client } = await import(moduleUrl);
      const created = await client.createSession();
      const sessionId = created.snapshot.sessionId;
      globalThis.__protocolObservation.mode = mode;
      let pendingName = null;
      let pendingMessage = null;
      try {
        if (mode.startsWith("out-of-range-scale")) {
          await client.setNominalScale(sessionId, created.snapshot.sessionRevision, {
            status: "declared",
            scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
            sceneUnitsPerNominalUnit: 0.25,
          });
        } else {
          await client.getCurrent(sessionId);
        }
      } catch (error) {
        pendingName = error.name;
        pendingMessage = error.message;
      }
      return {
        pendingName,
        pendingMessage,
        readiness: client.readiness,
        cached: client.currentSession,
        state: document.querySelector("#status").dataset.state,
        sessionText: document.querySelector("#session").textContent,
      };
    }, { moduleUrl: url, mode });
    await workerClosed;
    assert.equal(outcome.readiness, "closed");
    assert.equal(outcome.cached, null);
    assert.equal(outcome.state, "fatal-runtime");
    assert.equal(outcome.sessionText, "No session");
    assert.match(outcome.pendingName, /Error/);
    assert.notEqual(outcome.pendingName, "OperationRejectedError");
    const observed = await observation(page);
    assert.equal(observed.workerConstructions, 1);
    assert.equal(observed.responses[0], '{"type":"ready"}');
    assert.equal(observed.responses.length, 2);
    assert.equal(JSON.parse(observed.responses[1]).type, "accepted");
    assert.equal(observed.responses.some((text) => JSON.parse(text).type === "rejected"), false);
    assert.match(outcome.pendingMessage, /invalid-request/);
    expect(page.workers().length).toBe(0);
  });
}

test("identified finite domain-invalid values reject nonfatally with exact correlation and unchanged state", async ({ page }) => {
  await installObserver(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const result = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    const declared = await client.declareSource(sessionId, created.snapshot.sessionRevision, {
      kind: "synthetic",
      name: "source",
    });
    const before = JSON.stringify(declared.snapshot);
    const revision = declared.snapshot.sessionRevision;
    const rejected = [];
    for (const ratio of [0, -1]) {
      try {
        await client.setNominalScale(sessionId, revision, {
          status: "declared",
          scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
          sceneUnitsPerNominalUnit: ratio,
        });
      } catch (error) {
        rejected.push(error.code);
      }
    }
    const current = await client.getCurrent(sessionId);
    return {
      rejected,
      before,
      after: JSON.stringify(current.snapshot),
      cached: JSON.stringify(client.currentSession),
      readiness: client.readiness,
      sessionRevision: current.snapshot.sessionRevision,
    };
  }, url);
  assert.deepEqual(result.rejected, ["invalid-value", "invalid-value"]);
  assert.equal(result.after, result.before);
  assert.equal(result.cached, result.before);
  assert.equal(result.readiness, "ready");
  assert.equal(result.sessionRevision, "2");
  const observed = await observation(page);
  const requests = observed.requests.map((text) => JSON.parse(text));
  const responses = observed.responses.slice(1).map((text) => JSON.parse(text));
  const rejectedResponses = responses.filter((response) => response.type === "rejected");
  assert.equal(rejectedResponses.length, 2);
  for (const response of rejectedResponses) {
    assert.equal(response.code, "invalid-value");
    assert.equal(response.operation, "set-nominal-scale");
    assert.equal(response.sessionId, "1");
    assert.equal(response.currentRevision, "2");
  }
  for (let index = 0; index < rejectedResponses.length; index += 1) {
    const requestId = rejectedResponses[index].requestId;
    assert.equal(requests.some((request) => request.requestId === requestId), true);
  }
  const requestIds = requests.map((request) => request.requestId);
  assert.deepEqual(requestIds, [...requestIds].sort((left, right) => left - right));
  assert.equal(new Set(requestIds).size, requestIds.length);
  expect(page.workers().length).toBe(1);
});

test("disposed session retained output keeps every nested declaration field inspectable", async ({ page }) => {
  await installObserver(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const result = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    let revision = created.snapshot.sessionRevision;
    let last;
    last = await client.declareSource(sessionId, revision, { kind: "synthetic", name: "synthetic-wall" });
    revision = last.snapshot.sessionRevision;
    last = await client.declareSource(sessionId, revision, { kind: "recorded-video", name: "recorded-wall" });
    revision = last.snapshot.sessionRevision;
    last = await client.declareFrame(sessionId, revision, {
      sourceId: "1",
      sourceSequence: "1",
      timestampMicroseconds: "-9223372036854775808",
      width: 4,
      height: 3,
    });
    revision = last.snapshot.sessionRevision;
    last = await client.declareFrame(sessionId, revision, {
      sourceId: "1",
      sourceSequence: "3",
      timestampMicroseconds: "9223372036854775807",
      width: 4,
      height: 3,
    });
    revision = last.snapshot.sessionRevision;
    last = await client.declareObservation(sessionId, revision, {
      frameId: { sourceId: "1", sourceSequence: "1" },
      region: { x: 3, y: 2, width: 1, height: 1 },
    });
    revision = last.snapshot.sessionRevision;
    last = await client.declareObservation(sessionId, revision, {
      frameId: { sourceId: "1", sourceSequence: "3" },
      region: { x: 1, y: 1, width: 3, height: 2 },
    });
    revision = last.snapshot.sessionRevision;
    const scene = { binding: "deferred", sceneId: "scene-1", revision: "rev-1" };
    last = await client.setOrientation(sessionId, revision, {
      status: "declared",
      scene,
      up: [0, 1, 0],
      forward: [0, 0, 1],
      origin: "user-declared",
    });
    revision = last.snapshot.sessionRevision;
    last = await client.setGravity(sessionId, revision, {
      status: "declared",
      scene,
      down: [0, -1, 0],
      origin: "user-declared",
    });
    revision = last.snapshot.sessionRevision;
    last = await client.setNominalScale(sessionId, revision, {
      status: "declared",
      scene,
      sceneUnitsPerNominalUnit: 0.25,
    });
    revision = last.snapshot.sessionRevision;
    last = await client.setBodyProfile(sessionId, revision, {
      status: "declared",
      scene,
      shoulderWidth: 0.4,
      hipWidth: 0.3,
      torsoLength: 0.55,
      armReach: 0.7,
      legReach: 0.9,
      centerOfMassAboveHip: 0.12,
    });
    revision = last.snapshot.sessionRevision;
    last = await client.setRouteBoundaries(sessionId, revision, {
      route: { binding: "deferred", routeId: "route-1", revision: "rev-1" },
      start: {
        status: "declared",
        limbs: {
          leftHand: [{ kind: "hold", holdId: "hold-1" }],
          rightHand: [{ kind: "off-wall" }],
          leftFoot: [{ kind: "hold", holdId: "hold-2" }],
          rightFoot: [{ kind: "hold", holdId: "hold-3" }, { kind: "off-wall" }],
        },
      },
      goal: {
        status: "required-supports",
        limbs: {
          leftHand: [{ kind: "hold", holdId: "hold-1" }],
          rightHand: null,
          leftFoot: [{ kind: "off-wall" }],
          rightFoot: null,
        },
      },
    });
    const retained = last.snapshot;
    const retainedJson = JSON.stringify(retained);
    const oldRevision = retained.sessionRevision;
    const disposed = await client.disposeSession(sessionId, oldRevision);
    let disposedCode = null;
    try {
      await client.getCurrent(sessionId);
    } catch (error) {
      disposedCode = error.code;
    }
    const newSession = await client.createSession();
    let replacedOldCode = null;
    try {
      await client.getCurrent(sessionId);
    } catch (error) {
      replacedOldCode = error.code;
    }
    const evidence = retained.outputs[0].declaration;
    const orientation = retained.outputs[1].declaration;
    const gravity = retained.outputs[2].declaration;
    const scale = retained.outputs[3].declaration;
    const body = retained.outputs[4].declaration;
    const boundaries = retained.outputs[5].declaration;
    const refreeze = (value) => {
      if (value === null || typeof value !== "object") return true;
      if (!Object.isFrozen(value)) return false;
      return Object.values(value).every(refreeze);
    };
    return {
      disposedKind: disposed.kind,
      disposedSessionId: disposed.disposedSessionId,
      disposedCode,
      replacedOldCode,
      newSessionId: newSession.snapshot.sessionId,
      retainedJson,
      retainedUnchanged: JSON.stringify(retained) === retainedJson,
      retainedFrozen: refreeze(retained),
      retainedSessionId: retained.sessionId,
      outputRevisions: retained.outputs.map((output) => output.revision),
      sources: evidence.sources,
      frames: evidence.frames,
      observations: evidence.observations,
      orientation,
      gravity,
      scale,
      body,
      boundaries,
    };
  }, url);
  assert.equal(result.disposedKind, "disposed");
  assert.equal(result.disposedSessionId, "1");
  assert.equal(result.disposedCode, "no-session");
  assert.equal(result.replacedOldCode, "session-mismatch");
  assert.equal(result.newSessionId, "2");
  assert.equal(result.retainedUnchanged, true);
  assert.equal(result.retainedFrozen, true);
  assert.equal(result.retainedSessionId, "1");
  assert.deepEqual(result.outputRevisions.map((revision) => revision.sessionId), ["1", "1", "1", "1", "1", "1"]);
  assert.deepEqual(result.sources, [
    { sourceId: "1", kind: "synthetic", name: "synthetic-wall" },
    { sourceId: "2", kind: "recorded-video", name: "recorded-wall" },
  ]);
  assert.deepEqual(result.frames, [
    {
      frameId: { sourceId: "1", sourceSequence: "1" },
      timestampMicroseconds: "-9223372036854775808",
      width: 4,
      height: 3,
    },
    {
      frameId: { sourceId: "1", sourceSequence: "3" },
      timestampMicroseconds: "9223372036854775807",
      width: 4,
      height: 3,
    },
  ]);
  assert.deepEqual(result.observations, [
    {
      observationId: "1",
      frameId: { sourceId: "1", sourceSequence: "1" },
      region: { x: 3, y: 2, width: 1, height: 1 },
    },
    {
      observationId: "2",
      frameId: { sourceId: "1", sourceSequence: "3" },
      region: { x: 1, y: 1, width: 3, height: 2 },
    },
  ]);
  assert.deepEqual(result.orientation, {
    kind: "orientation",
    status: "declared",
    scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
    up: [0, 1, 0],
    forward: [0, 0, 1],
    origin: "user-declared",
  });
  assert.deepEqual(result.gravity, {
    kind: "gravity",
    status: "declared",
    scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
    down: [0, -1, 0],
    origin: "user-declared",
  });
  assert.deepEqual(result.scale, {
    kind: "nominal-scale",
    status: "declared",
    scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
    sceneUnitsPerNominalUnit: 0.25,
  });
  assert.deepEqual(result.body, {
    kind: "body-profile",
    status: "declared",
    scene: { binding: "deferred", sceneId: "scene-1", revision: "rev-1" },
    shoulderWidth: 0.4,
    hipWidth: 0.3,
    torsoLength: 0.55,
    armReach: 0.7,
    legReach: 0.9,
    centerOfMassAboveHip: 0.12,
  });
  assert.deepEqual(result.boundaries, {
    kind: "route-boundaries",
    route: { binding: "deferred", routeId: "route-1", revision: "rev-1" },
    start: {
      status: "declared",
      limbs: {
        leftHand: [{ kind: "hold", holdId: "hold-1" }],
        rightHand: [{ kind: "off-wall" }],
        leftFoot: [{ kind: "hold", holdId: "hold-2" }],
        rightFoot: [{ kind: "hold", holdId: "hold-3" }, { kind: "off-wall" }],
      },
    },
    goal: {
      status: "required-supports",
      limbs: {
        leftHand: [{ kind: "hold", holdId: "hold-1" }],
        rightHand: null,
        leftFoot: [{ kind: "off-wall" }],
        rightFoot: null,
      },
    },
  });
  expect(page.workers().length).toBe(1);
});

test("pipelined create and mutation without cached prior kind stay coherent and keep worker alive", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const outcome = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const createdPromise = client.createSession();
    const declaredPromise = client.declareSource("1", "1", {
      kind: "synthetic",
      name: "pipelined-source",
    });
    const [created, declared] = await Promise.all([createdPromise, declaredPromise]);
    const current = await client.getCurrent(created.snapshot.sessionId);
    const refreeze = (value) => {
      if (value === null || typeof value !== "object") return true;
      if (!Object.isFrozen(value)) return false;
      return Object.values(value).every(refreeze);
    };
    return {
      sessionId: created.snapshot.sessionId,
      declaredKind: declared.kind,
      declaredChange: declared.change,
      declaredRevision: declared.snapshot.sessionRevision,
      evidenceRevision: declared.snapshot.outputs[0].revision.number,
      sourceName: declared.snapshot.outputs[0].declaration.sources[0].name,
      declaredJson: JSON.stringify(declared.snapshot),
      currentJson: JSON.stringify(current.snapshot),
      cachedJson: JSON.stringify(client.currentSession),
      frozen: refreeze(declared),
      readiness: client.readiness,
    };
  }, url);
  const worker = await workerPromise;
  assert.equal(outcome.sessionId, "1");
  assert.equal(outcome.declaredKind, "changed");
  assert.equal(outcome.declaredChange, "evidence");
  assert.equal(outcome.declaredRevision, "2");
  assert.equal(outcome.evidenceRevision, "2");
  assert.equal(outcome.sourceName, "pipelined-source");
  assert.equal(outcome.currentJson, outcome.declaredJson);
  assert.equal(outcome.cachedJson, outcome.declaredJson);
  assert.equal(outcome.frozen, true);
  assert.equal(outcome.readiness, "ready");
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  const requests = observed.requests.map((text) => JSON.parse(text));
  assert.deepEqual(requests.map((request) => request.requestId), [1, 2, 3]);
  const responses = observed.responses.slice(1).map((text) => JSON.parse(text));
  assert.deepEqual(responses.map((response) => response.type), ["accepted", "accepted", "accepted"]);
  assert.deepEqual(responses.map((response) => response.requestId), [1, 2, 3]);
  expect(page.workers().length).toBe(1);
  expect(await worker.evaluate(() => self.name)).toBe("analysis");
});

test("latest opaque identifiers and exact revision alias errors preserve worker state", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const outcome = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    const orientation = await client.setOrientation(sessionId, "1", {
      status: "declared",
      scene: { binding: "deferred", sceneId: "latest", revision: "rev-scene" },
      up: [0, 1, 0],
      forward: [0, 0, 1],
      origin: "user-declared",
    });
    const boundaries = await client.setRouteBoundaries(sessionId, orientation.snapshot.sessionRevision, {
      route: { binding: "deferred", routeId: "latest", revision: "rev-route" },
      start: {
        status: "declared",
        limbs: {
          leftHand: [{ kind: "hold", holdId: "latest" }],
          rightHand: [{ kind: "off-wall" }],
          leftFoot: [{ kind: "off-wall" }],
          rightFoot: [{ kind: "off-wall" }],
        },
      },
      goal: { status: "unresolved" },
    });
    const before = JSON.stringify(boundaries.snapshot);
    const rejected = [];
    for (const operation of ["set-orientation", "set-route-boundaries"]) {
      try {
        if (operation === "set-orientation") {
          await client.setOrientation(sessionId, boundaries.snapshot.sessionRevision, {
            status: "declared",
            scene: { binding: "deferred", sceneId: "latest", revision: "latest" },
            up: [0, 1, 0],
            forward: [0, 0, 1],
            origin: "user-declared",
          });
        } else {
          await client.setRouteBoundaries(sessionId, boundaries.snapshot.sessionRevision, {
            route: { binding: "deferred", routeId: "latest", revision: "latest" },
            start: { status: "unresolved" },
            goal: { status: "unresolved" },
          });
        }
      } catch (error) {
        rejected.push({ operation, code: error.code, name: error.name });
      }
    }
    const current = await client.getCurrent(sessionId);
    const refreeze = (value) => {
      if (value === null || typeof value !== "object") return true;
      if (!Object.isFrozen(value)) return false;
      return Object.values(value).every(refreeze);
    };
    return {
      sessionId,
      rejected,
      before,
      currentJson: JSON.stringify(current.snapshot),
      cacheJson: JSON.stringify(client.currentSession),
      orientation: boundaries.snapshot.outputs[1].declaration,
      boundaries: boundaries.snapshot.outputs[5].declaration,
      frozen: refreeze(boundaries),
      readiness: client.readiness,
    };
  }, url);
  const worker = await workerPromise;
  assert.equal(outcome.sessionId, "1");
  assert.deepEqual(outcome.rejected, [
    { operation: "set-orientation", code: "invalid-value", name: "OperationRejectedError" },
    { operation: "set-route-boundaries", code: "invalid-value", name: "OperationRejectedError" },
  ]);
  assert.deepEqual(outcome.orientation, {
    kind: "orientation",
    status: "declared",
    scene: { binding: "deferred", sceneId: "latest", revision: "rev-scene" },
    up: [0, 1, 0],
    forward: [0, 0, 1],
    origin: "user-declared",
  });
  assert.deepEqual(outcome.boundaries, {
    kind: "route-boundaries",
    route: { binding: "deferred", routeId: "latest", revision: "rev-route" },
    start: {
      status: "declared",
      limbs: {
        leftHand: [{ kind: "hold", holdId: "latest" }],
        rightHand: [{ kind: "off-wall" }],
        leftFoot: [{ kind: "off-wall" }],
        rightFoot: [{ kind: "off-wall" }],
      },
    },
    goal: { status: "unresolved" },
  });
  assert.equal(outcome.currentJson, outcome.before);
  assert.equal(outcome.cacheJson, outcome.before);
  assert.equal(outcome.frozen, true);
  assert.equal(outcome.readiness, "ready");
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  const rejectedResponses = observed.responses
    .slice(1)
    .map((text) => JSON.parse(text))
    .filter((response) => response.type === "rejected");
  assert.deepEqual(rejectedResponses.map((response) => ({
    requestId: response.requestId,
    operation: response.operation,
    code: response.code,
    sessionId: response.sessionId,
    currentRevision: response.currentRevision,
  })), [
    {
      requestId: 4,
      operation: "set-orientation",
      code: "invalid-value",
      sessionId: "1",
      currentRevision: "3",
    },
    {
      requestId: 5,
      operation: "set-route-boundaries",
      code: "invalid-value",
      sessionId: "1",
      currentRevision: "3",
    },
  ]);
  expect(page.workers().length).toBe(1);
  expect(await worker.evaluate(() => self.name)).toBe("analysis");
});

test("source names preserve international text and byte boundaries while invalid names stay nonfatal", async ({ page }) => {
  await installObserver(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const outcome = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    const international = "sanctuary-岩-é-😀";
    const twoByte = "é".repeat(128);
    const fourByte = "😀".repeat(64);
    const accepted = [];
    let lastSnapshot = created.snapshot;
    let revision = created.snapshot.sessionRevision;
    for (const name of [international, twoByte, fourByte]) {
      const result = await client.declareSource(sessionId, revision, { kind: "synthetic", name });
      lastSnapshot = result.snapshot;
      revision = lastSnapshot.sessionRevision;
      accepted.push(lastSnapshot.outputs[0].declaration.sources.at(-1));
    }
    const before = JSON.stringify(lastSnapshot);
    const rejected = [];
    for (const name of ["", `${twoByte}a`, `${fourByte}a`, 7]) {
      try {
        await client.declareSource(sessionId, revision, { kind: "synthetic", name });
      } catch (error) {
        rejected.push({ code: error.code, name: error.name });
      }
    }
    const current = await client.getCurrent(sessionId);
    return {
      sessionId,
      accepted,
      acceptedNames: current.snapshot.outputs[0].declaration.sources.map((source) => source.name),
      before,
      currentJson: JSON.stringify(current.snapshot),
      cacheJson: JSON.stringify(client.currentSession),
      rejected,
      readiness: client.readiness,
      revision,
    };
  }, url);
  assert.equal(outcome.sessionId, "1");
  assert.deepEqual(outcome.accepted, [
    { sourceId: "1", kind: "synthetic", name: "sanctuary-岩-é-😀" },
    { sourceId: "2", kind: "synthetic", name: "é".repeat(128) },
    { sourceId: "3", kind: "synthetic", name: "😀".repeat(64) },
  ]);
  assert.deepEqual(outcome.acceptedNames, [
    "sanctuary-岩-é-😀",
    "é".repeat(128),
    "😀".repeat(64),
  ]);
  assert.deepEqual(outcome.rejected, [
    { code: "invalid-value", name: "OperationRejectedError" },
    { code: "invalid-value", name: "OperationRejectedError" },
    { code: "invalid-value", name: "OperationRejectedError" },
    { code: "invalid-request", name: "OperationRejectedError" },
  ]);
  assert.equal(outcome.revision, "4");
  assert.equal(outcome.currentJson, outcome.before);
  assert.equal(outcome.cacheJson, outcome.before);
  assert.equal(outcome.readiness, "ready");
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  const rejectedResponses = observed.responses
    .slice(1)
    .map((text) => JSON.parse(text))
    .filter((response) => response.type === "rejected");
  assert.deepEqual(
    rejectedResponses.map((response) => ({
      operation: response.operation,
      code: response.code,
      sessionId: response.sessionId,
      currentRevision: response.currentRevision,
    })),
    [
      { operation: "declare-source", code: "invalid-value", sessionId: "1", currentRevision: "4" },
      { operation: "declare-source", code: "invalid-value", sessionId: "1", currentRevision: "4" },
      { operation: "declare-source", code: "invalid-value", sessionId: "1", currentRevision: "4" },
      { operation: "declare-source", code: "invalid-request", sessionId: "1", currentRevision: "4" },
    ],
  );
  expect(page.workers().length).toBe(1);
});

for (const label of ["lone-high", "lone-low", "continuation"]) {
  test(`client API rejects ${label} source name before posting and follows fatal cleanup`, async ({ page }) => {
    await installObserver(page);
    const workerPromise = page.waitForEvent("worker");
    await page.goto("/");
    await expect(page.locator("#status")).toHaveText("Ready");
    const url = await entryModuleUrl(page);
    const worker = await workerPromise;
    const workerClosed = new Promise((resolve) => worker.once("close", resolve));
    const outcome = await page.evaluate(async ({ moduleUrl, label }) => {
      const { analysisClient: client } = await import(moduleUrl);
      const created = await client.createSession();
      const badName = label === "lone-high" ? "\uD800" : label === "lone-low" ? "\uDC00" : "ok\uD800bad";
      let pendingName = null;
      let pendingMessage = null;
      try {
        await client.declareSource(created.snapshot.sessionId, created.snapshot.sessionRevision, {
          kind: "synthetic",
          name: badName,
        });
      } catch (error) {
        pendingName = error.name;
        pendingMessage = error.message;
      }
      return {
        pendingName,
        pendingMessage,
        readiness: client.readiness,
        cached: client.currentSession,
        state: document.querySelector("#status").dataset.state,
        sessionText: document.querySelector("#session").textContent,
      };
    }, { moduleUrl: url, label });
    await workerClosed;
    assert.equal(outcome.readiness, "closed");
    assert.equal(outcome.cached, null);
    assert.equal(outcome.state, "fatal-runtime");
    assert.equal(outcome.sessionText, "No session");
    assert.equal(outcome.pendingName, "TypeError");
    assert.match(outcome.pendingMessage, /invalid-request: request contains an unpaired UTF-16 surrogate/);
    const observed = await observation(page);
    assert.equal(observed.workerConstructions, 1);
    assert.equal(observed.requests.length, 1);
    assert.equal(observed.responses.length, 2);
    assert.equal(JSON.parse(observed.responses[1]).type, "accepted");
    expect(page.workers().length).toBe(0);
  });
}

for (const mode of ["lone-high-surrogate", "lone-low-surrogate"]) {
  test(`raw JSON ${mode} source name reaches real worker as fatal invalid-request`, async ({ page }) => {
    await installObserver(page);
    const workerPromise = page.waitForEvent("worker");
    await page.goto("/");
    await expect(page.locator("#status")).toHaveText("Ready");
    const url = await entryModuleUrl(page);
    const worker = await workerPromise;
    const workerClosed = new Promise((resolve) => worker.once("close", resolve));
    const outcome = await page.evaluate(async ({ moduleUrl, mode }) => {
      const { analysisClient: client } = await import(moduleUrl);
      const created = await client.createSession();
      globalThis.__protocolObservation.mode = mode;
      let pendingName = null;
      let pendingMessage = null;
      try {
        await client.declareSource(created.snapshot.sessionId, created.snapshot.sessionRevision, {
          kind: "synthetic",
          name: "raw-source",
        });
      } catch (error) {
        pendingName = error.name;
        pendingMessage = error.message;
      }
      return {
        pendingName,
        pendingMessage,
        readiness: client.readiness,
        cached: client.currentSession,
        state: document.querySelector("#status").dataset.state,
        sessionText: document.querySelector("#session").textContent,
      };
    }, { moduleUrl: url, mode });
    await workerClosed;
    assert.equal(outcome.readiness, "closed");
    assert.equal(outcome.cached, null);
    assert.equal(outcome.state, "fatal-runtime");
    assert.equal(outcome.sessionText, "No session");
    assert.match(outcome.pendingName, /Error/);
    assert.notEqual(outcome.pendingName, "OperationRejectedError");
    assert.match(outcome.pendingMessage, /invalid-request/);
    const observed = await observation(page);
    assert.equal(observed.workerConstructions, 1);
    assert.equal(observed.requests.length, 2);
    assert.equal(observed.responses.length, 2);
    assert.equal(JSON.parse(observed.responses[1]).type, "accepted");
    assert.equal(observed.responses.some((text) => JSON.parse(text).type === "rejected"), false);
    expect(page.workers().length).toBe(0);
  });
}

test("raw JSON surrogate pair escape preserves astral source name through real worker", async ({ page }) => {
  await installObserver(page);
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);
  const outcome = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const created = await client.createSession();
    globalThis.__protocolObservation.mode = "surrogate-pair-escape";
    const declared = await client.declareSource(
      created.snapshot.sessionId,
      created.snapshot.sessionRevision,
      { kind: "synthetic", name: "raw-source" },
    );
    const current = await client.getCurrent(created.snapshot.sessionId);
    return {
      name: declared.snapshot.outputs[0].declaration.sources[0].name,
      currentName: current.snapshot.outputs[0].declaration.sources[0].name,
      revision: declared.snapshot.sessionRevision,
      readiness: client.readiness,
    };
  }, url);
  assert.equal(outcome.name, "ok😀岩");
  assert.equal(outcome.currentName, "ok😀岩");
  assert.equal(outcome.revision, "2");
  assert.equal(outcome.readiness, "ready");
  const observed = await observation(page);
  assert.equal(observed.workerConstructions, 1);
  assert.equal(observed.responses.slice(1).every((text) => JSON.parse(text).type === "accepted"), true);
  expect(page.workers().length).toBe(1);
  await workerPromise;
});

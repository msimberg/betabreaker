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

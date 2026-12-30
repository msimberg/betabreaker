import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  MAX_REQUEST_BYTES,
  encodeInitializationErrorResponse,
  encodeOperationRequest,
  encodeReadyResponse,
  parseResponseText,
  validateRequestText,
} from "../../app/src/protocol.ts";

const manifest = JSON.parse(
  readFileSync(new URL("../../build/protocol-vectors/manifest.json", import.meta.url), "utf8"),
);

test("manifest covers every required canonical variant", () => {
  assert.equal(manifest.format, 1);
  const coverage = new Set(manifest.coverage);
  for (const key of manifest.requiredCoverage) {
    assert.ok(coverage.has(key), `missing coverage ${key}`);
  }
  assert.ok(manifest.scripts.some((script) => script.name === "browser-transport"));
});

test("positive request vectors parse and match TypeScript request encoding", () => {
  assert.ok(manifest.positiveRequests.length > 0);
  for (const vector of manifest.positiveRequests) {
    const validation = validateRequestText(vector.text);
    assert.equal(validation.ok, true, `positive request rejected: ${vector.id}`);
    const parsed = JSON.parse(vector.text);
    const encoded = JSON.parse(encodeOperationRequest(parsed.requestId, parsed.command));
    assert.deepEqual(encoded, parsed, `encoded request mismatch: ${vector.id}`);
  }
});

test("negative request vectors fail with mapped codes", () => {
  assert.ok(manifest.negativeRequests.length > 0);
  for (const vector of manifest.negativeRequests) {
    const result = validateRequestText(vector.text);
    if (vector.layer === "decode") {
      assert.equal(result.ok, false, `negative request accepted: ${vector.id}`);
      assert.equal(result.code, vector.expected.code, `wrong code: ${vector.id}`);
      assert.equal(result.fatal, vector.expected.fatal, `wrong fatal flag: ${vector.id}`);
    } else {
      assert.equal(result.ok, true, `domain vector shape rejected: ${vector.id}`);
    }
  }
});

test("request byte cap is enforced before parsing", () => {
  const oversized = " ".repeat(MAX_REQUEST_BYTES + 1);
  const result = validateRequestText(oversized);
  assert.deepEqual(result, { ok: false, fatal: true, code: "invalid-request" });
  const padded = `{"type":"operation","requestId":1,"command":{"operation":"create"}}`;
  const exact = padded + " ".repeat(MAX_REQUEST_BYTES - padded.length);
  assert.equal(validateRequestText(exact).ok, true);
});

test("positive response vectors decode and re-encode identically", () => {
  for (const vector of manifest.responses) {
    const parsed = parseResponseText(vector.text);
    assert.equal(JSON.stringify(parsed), JSON.stringify(JSON.parse(vector.text)), vector.id);
  }
  const ready = manifest.responses.find((vector) => vector.id === "response-ready");
  assert.deepEqual(parseResponseText(encodeReadyResponse()), JSON.parse(ready.text));
  const init = manifest.responses.find((vector) => vector.id === "response-initialization-error");
  const initMessage = JSON.parse(init.text).message;
  assert.deepEqual(
    parseResponseText(encodeInitializationErrorResponse(initMessage)),
    JSON.parse(init.text),
  );
});

test("negative response vectors are rejected", () => {
  assert.ok(manifest.negativeResponses.length > 0);
  for (const vector of manifest.negativeResponses) {
    assert.throws(() => parseResponseText(vector.text), vector.id);
  }
});

test("browser transport script responses decode strictly", () => {
  const script = manifest.scripts.find((entry) => entry.name === "browser-transport");
  assert.ok(script.steps.length > 10);
  for (const step of script.steps) {
    assert.equal(validateRequestText(step.requestText).ok, true, step.id);
    assert.equal(parseResponseText(step.responseText).type, "accepted", step.id);
  }
});

test("deferred latest vectors preserve opaque IDs and classify exact revision aliases", () => {
  const positiveById = new Map(manifest.positiveRequests.map((vector) => [vector.id, vector]));
  const sceneVector = positiveById.get("request-orientation-scene-id-latest");
  const routeVector = positiveById.get("request-route-id-latest");
  const holdVector = positiveById.get("request-hold-id-latest");
  assert.ok(sceneVector);
  assert.ok(routeVector);
  assert.ok(holdVector);

  const sceneRequest = JSON.parse(sceneVector.text);
  assert.equal(validateRequestText(sceneVector.text).ok, true);
  assert.equal(sceneRequest.command.operation, "set-orientation");
  assert.equal(sceneRequest.command.sessionId, "1");
  assert.equal(sceneRequest.command.expectedRevision, "1");
  assert.deepEqual(sceneRequest.command.input.scene, {
    binding: "deferred",
    sceneId: "latest",
    revision: "rev-scene",
  });

  const routeRequest = JSON.parse(routeVector.text);
  assert.equal(validateRequestText(routeVector.text).ok, true);
  assert.equal(routeRequest.command.operation, "set-route-boundaries");
  assert.equal(routeRequest.command.sessionId, "1");
  assert.equal(routeRequest.command.expectedRevision, "1");
  assert.deepEqual(routeRequest.command.input.route, {
    binding: "deferred",
    routeId: "latest",
    revision: "rev-route",
  });

  const holdRequest = JSON.parse(holdVector.text);
  assert.equal(validateRequestText(holdVector.text).ok, true);
  assert.equal(holdRequest.command.operation, "set-route-boundaries");
  assert.equal(holdRequest.command.sessionId, "1");
  assert.equal(holdRequest.command.expectedRevision, "1");
  assert.deepEqual(holdRequest.command.input.route, {
    binding: "deferred",
    routeId: "route-1",
    revision: "rev-route",
  });
  assert.deepEqual(holdRequest.command.input.start.limbs.leftHand, [
    { kind: "hold", holdId: "latest" },
  ]);

  for (const [id, operation, revisionField] of [
    ["negative-scene-revision-latest", "set-orientation", "scene"],
    ["negative-route-revision-latest", "set-route-boundaries", "route"],
  ]) {
    const vector = manifest.negativeRequests.find((candidate) => candidate.id === id);
    assert.ok(vector, id);
    assert.equal(vector.expected.fatal, false);
    assert.equal(vector.expected.code, "invalid-value");
    const validation = validateRequestText(vector.text);
    assert.deepEqual(validation, { ok: false, fatal: false, code: "invalid-value" });
    const parsed = JSON.parse(vector.text);
    assert.equal(parsed.command.operation, operation);
    assert.equal(parsed.command.sessionId, "1");
    assert.equal(parsed.command.expectedRevision, "1");
    assert.equal(parsed.command.input[revisionField].revision, "latest");
  }

  const script = manifest.scripts.find((entry) => entry.name === "deferred-latest");
  assert.ok(script);
  assert.equal(script.steps.length, 9);
  const steps = script.steps;
  for (const index of [1, 2]) {
    assert.deepEqual(validateRequestText(steps[index].requestText), {
      ok: false,
      fatal: false,
      code: "invalid-value",
    });
    assert.equal(JSON.parse(steps[index].requestText).requestId, 2);
  }
  for (const index of [4, 5]) {
    assert.deepEqual(validateRequestText(steps[index].requestText), {
      ok: false,
      fatal: false,
      code: "invalid-value",
    });
    assert.equal(JSON.parse(steps[index].requestText).requestId, 3);
  }
  assert.equal(validateRequestText(steps[0].requestText).ok, true);
  assert.equal(validateRequestText(steps[3].requestText).ok, true);
  assert.equal(JSON.parse(steps[3].requestText).requestId, 1);
  assert.equal(validateRequestText(steps[6].requestText).ok, true);
  assert.equal(validateRequestText(steps[7].requestText).ok, true);
  assert.equal(validateRequestText(steps[8].requestText).ok, true);
  assert.equal(JSON.parse(steps[6].requestText).requestId, 4);
  assert.equal(JSON.parse(steps[7].requestText).requestId, 5);
  assert.equal(JSON.parse(steps[8].requestText).requestId, 6);

  const responses = steps.map((step) => parseResponseText(step.responseText));
  assert.deepEqual(responses.map((response) => response.type), [
    "accepted",
    "rejected",
    "rejected",
    "rejected",
    "rejected",
    "rejected",
    "accepted",
    "accepted",
    "accepted",
  ]);
  const [
    createResponse,
    sceneRejected,
    sceneDuplicate,
    staleRejected,
    routeRejected,
    routeDuplicate,
    sceneAccepted,
    routeAccepted,
    currentResponse,
  ] = responses;
  assert.equal(createResponse.requestId, 1);
  assert.equal(createResponse.sessionRevision, "1");
  for (const response of [sceneRejected, sceneDuplicate, staleRejected, routeRejected, routeDuplicate]) {
    assert.equal(response.sessionId, "1");
    assert.equal(response.currentRevision, "1");
  }
  assert.equal(sceneRejected.requestId, 2);
  assert.equal(sceneRejected.code, "invalid-value");
  assert.equal(sceneRejected.operation, "set-orientation");
  assert.equal(sceneDuplicate.requestId, 2);
  assert.equal(sceneDuplicate.code, "duplicate-request");
  assert.equal(sceneDuplicate.operation, null);
  assert.equal(staleRejected.requestId, 1);
  assert.equal(staleRejected.code, "stale-request");
  assert.equal(staleRejected.operation, null);
  assert.equal(routeRejected.requestId, 3);
  assert.equal(routeRejected.code, "invalid-value");
  assert.equal(routeRejected.operation, "set-route-boundaries");
  assert.equal(routeDuplicate.requestId, 3);
  assert.equal(routeDuplicate.code, "duplicate-request");
  assert.equal(routeDuplicate.operation, null);

  assert.equal(sceneAccepted.requestId, 4);
  assert.equal(sceneAccepted.operation, "set-orientation");
  assert.equal(sceneAccepted.sessionRevision, "2");
  const sceneDeclaration = sceneAccepted.result.snapshot.outputs[1].declaration;
  assert.deepEqual(sceneDeclaration.scene, {
    binding: "deferred",
    sceneId: "latest",
    revision: "rev-scene",
  });
  assert.equal(routeAccepted.requestId, 5);
  assert.equal(routeAccepted.operation, "set-route-boundaries");
  assert.equal(routeAccepted.sessionRevision, "3");
  const boundaries = routeAccepted.result.snapshot.outputs[5].declaration;
  assert.deepEqual(boundaries.route, {
    binding: "deferred",
    routeId: "latest",
    revision: "rev-route",
  });
  assert.deepEqual(boundaries.start, {
    status: "declared",
    limbs: {
      leftHand: [{ kind: "hold", holdId: "latest" }],
      rightHand: [{ kind: "off-wall" }],
      leftFoot: [{ kind: "off-wall" }],
      rightFoot: [{ kind: "off-wall" }],
    },
  });
  assert.equal(currentResponse.requestId, 6);
  assert.deepEqual(currentResponse.result.snapshot, routeAccepted.result.snapshot);
});

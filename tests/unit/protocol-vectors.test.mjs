import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  MAX_REQUEST_BYTES,
  decodeResponse,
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
    assert.throws(() => decodeResponse(JSON.parse(vector.text)), vector.id);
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

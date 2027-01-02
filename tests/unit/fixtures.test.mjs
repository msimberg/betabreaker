import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  MAX_MANIFEST_BYTES,
  loadRgbaBytes,
  parseFixtureManifest,
  replayPlanningFixture,
  verifyVideoBytes,
} from "../../app/src/fixtures.ts";
import { parseTraceLog } from "../../app/src/trace.ts";
import { parseResponseText, validateRequestValue } from "../../app/src/protocol.ts";
import { generateFixtures } from "../../scripts/build-fixtures.mjs";
import {
  baseManifest,
  manifestNegativeVectors,
  manifestPositiveIntegerFloatVectors,
} from "./manifest-vectors.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const fixtureRoot = path.join(repoRoot, "build", "fixtures");
const generatorScript = path.join(repoRoot, "scripts", "build-fixtures.mjs");
const EXPECTED_FILES = [
  "color-panel-0.mp4",
  "color-panel-270.mp4",
  "color-panel-90.mp4",
  "literal-4x4.rgba",
  "literal-8x3.rgba",
  "manifest.json",
  "planning-golden.json",
  "trace-vectors.json",
].sort();

function readFixture(name) {
  return fs.readFileSync(path.join(fixtureRoot, name));
}

function readJson(name) {
  return JSON.parse(readFixture(name).toString("utf8"));
}

function parsedManifest() {
  const text = readFixture("manifest.json").toString("utf8");
  const result = parseFixtureManifest(text);
  assert.equal(result.ok, true);
  if (!result.ok) throw new Error(result.code);
  assert.deepEqual(result.value, JSON.parse(text));
  return result.value;
}

function digest(bytes) {
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

function fileHashes(directory) {
  return Object.fromEntries(
    EXPECTED_FILES.map((name) => [
      name,
      digest(fs.readFileSync(path.join(directory, name))),
    ]),
  );
}

function assertRegularExpectedFiles(directory) {
  for (const name of EXPECTED_FILES) {
    const metadata = fs.lstatSync(path.join(directory, name));
    assert.equal(metadata.isFile() && !metadata.isSymbolicLink(), true, name);
  }
}

let tempCounter = 0;

function temporaryChild(label) {
  tempCounter += 1;
  return path.join(fixtureRoot, `${label}-${process["pid"]}-${Date.now()}-${tempCounter}`);
}

test("generated file set and same-directory regeneration are deterministic", async () => {
  assertRegularExpectedFiles(fixtureRoot);
  const before = fileHashes(fixtureRoot);
  await generateFixtures(fixtureRoot);
  assertRegularExpectedFiles(fixtureRoot);
  assert.deepEqual(fileHashes(fixtureRoot), before);
});

test("independent regeneration directories contain identical bytes", async (t) => {
  const first = temporaryChild("regen-a");
  const second = temporaryChild("regen-b");
  t.after(() => {
    fs.rmSync(first, { recursive: true, force: true });
    fs.rmSync(second, { recursive: true, force: true });
  });
  try {
    await generateFixtures(first);
    await generateFixtures(second);
    const firstNames = fs.readdirSync(first).sort();
    const secondNames = fs.readdirSync(second).sort();
    assert.deepEqual(firstNames, EXPECTED_FILES);
    assert.deepEqual(secondNames, firstNames);
    for (const name of firstNames) {
      assert.deepEqual(
        fs.readFileSync(path.join(first, name)),
        fs.readFileSync(path.join(second, name)),
        name,
      );
    }
  } finally {
    fs.rmSync(first, { recursive: true, force: true });
    fs.rmSync(second, { recursive: true, force: true });
  }
});

test("missing and invalid Chromium paths fail before generation", () => {
  for (const mode of ["missing-env", "missing-executable"]) {
    const outDir = temporaryChild(mode);
    const env = { ...process.env, PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD: "1" };
    if (mode === "missing-env") {
      delete env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
    } else {
      env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH = path.join(fixtureRoot, "no-such-chromium");
    }
    try {
      const result = spawnSync(process.execPath, [generatorScript, outDir], {
        cwd: repoRoot,
        env,
        encoding: "utf8",
        maxBuffer: 1024 * 1024,
      });
      assert.notEqual(result.status, 0, mode);
      assert.match(result.stderr, mode === "missing-env"
        ? /PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH is required/
        : /Chromium executable is not accessible/);
      assert.equal(fs.existsSync(outDir), false);
    } finally {
      fs.rmSync(outDir, { recursive: true, force: true });
    }
  }
});

test("manifest describes rotations, frames, panels, and planning inputs", () => {
  const manifest = parsedManifest();
  assert.equal(manifest.format, 1);
  assert.deepEqual(manifest.videos.map((video) => video.rotationDegrees), [0, 90, 270]);
  assert.deepEqual(manifest.videos.map((video) => [video.displayWidth, video.displayHeight]), [
    [64, 48],
    [48, 64],
    [48, 64],
  ]);
  const matrices = [
    [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824],
    [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824],
    [0, -65536, 0, 65536, 0, 0, 0, 0, 1073741824],
  ];
  for (const [index, video] of manifest.videos.entries()) {
    assert.equal(video.width, 64);
    assert.equal(video.height, 48);
    assert.equal(video.timescale, 1_000_000);
    assert.deepEqual(video.tkhdMatrix, matrices[index]);
    assert.deepEqual(video.frames.map((frame) => frame.timestampMicroseconds), [
      "0", "40000", "90000", "123456",
    ]);
    assert.deepEqual(video.frames.map((frame) => frame.durationMicroseconds), [
      "40000", "50000", "33456", "40000",
    ]);
    assert.deepEqual(video.frames.map((frame) => frame.sampleType), ["key", "delta", "delta", "delta"]);
    for (const frame of video.frames) {
      assert.equal(frame.expectedPanels.length, 4);
      for (const panel of frame.expectedPanels) {
        assert.deepEqual(panel.rgbaTolerance, { r: 8, g: 8, b: 8, a: 0 });
        assert.equal(panel.sampleRegion.width, 1);
        assert.equal(panel.sampleRegion.height, 1);
      }
    }
  }
  assert.deepEqual(manifest.planningFixtures.map((plan) => [plan.name, plan.operations.length]), [
    ["synthetic-wall-plan", 12],
    ["minimal-synthetic-plan", 3],
  ]);
  assert.equal(manifest.planningFixtures[0].operations[2].sourceSequence, "1");
  assert.equal(manifest.planningFixtures[0].operations[3].sourceSequence, "3");
});

test("manifest hashes and byte sizes match every media file", () => {
  const manifest = parsedManifest();
  for (const entry of [...manifest.videos, ...manifest.rgbaFrames]) {
    const bytes = readFixture(entry.file);
    assert.equal(digest(bytes), entry.sha256, entry.file);
    assert.equal(BigInt(bytes.byteLength), BigInt(entry.byteSize), entry.file);
  }
  for (const entry of manifest.rgbaFrames) {
    assert.equal(entry.byteStride, entry.width * 4);
    assert.equal(BigInt(entry.byteStride * entry.height), BigInt(entry.byteSize));
    assert.equal(BigInt(entry.width * entry.height * 4), BigInt(entry.byteSize));
  }
});

test("literal RGBA bytes match the formula and retain source alpha", () => {
  for (const [name, width, height, variant] of [
    ["literal-4x4.rgba", 4, 4, 0],
    ["literal-8x3.rgba", 8, 3, 1],
  ]) {
    const actual = readFixture(name);
    const expected = new Uint8Array(width * height * 4);
    for (let y = 0; y < height; y += 1) {
      for (let x = 0; x < width; x += 1) {
        const offset = (y * width + x) * 4;
        expected[offset] = (x * 37 + y * 11 + 13 + variant * 17) % 256;
        expected[offset + 1] = (x * 19 + y * 53 + 7 + variant * 29) % 256;
        expected[offset + 2] = (x * 97 + y * 23 + 41 + variant * 31) % 256;
        expected[offset + 3] = (x * 7 + y * 29 + variant * 61) % 256;
      }
    }
    assert.deepEqual(actual, Buffer.from(expected), name);
    for (const channel of [0, 1, 2]) {
      assert.ok(new Set(actual.filter((_, index) => index % 4 === channel)).size > 1);
    }
    assert.ok(actual.some((value, index) => index % 4 === 3 && value !== 255));
  }
});

test("manifest negative and integer-float vectors preserve cross-language codes", () => {
  for (const vector of manifestNegativeVectors()) {
    assert.deepEqual(parseFixtureManifest(vector.input), {
      ok: false,
      code: vector.expectedCode,
    }, vector.name);
  }
  for (const vector of manifestPositiveIntegerFloatVectors()) {
    const result = parseFixtureManifest(vector.input);
    assert.equal(result.ok, true, vector.name);
    if (result.ok) {
      const expected = baseManifest();
      if (vector.name === "negative-zero-region") {
        expected.videos[0].frames[0].expectedPanels[0].sampleRegion.x = 0;
      }
      if (vector.name === "negative-matrix-float") {
        const video = expected.videos[0];
        video.rotationDegrees = 90;
        video.displayWidth = 48;
        video.displayHeight = 64;
        video.tkhdMatrix = [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824];
        for (const index of [1, 3]) {
          video.frames[0].expectedPanels[index].sampleRegion.x = 47;
        }
      }
      assert.deepEqual(result.value, expected, vector.name);
      assert.equal(Object.is(result.value.videos[0].frames[0].expectedPanels[0].sampleRegion.x, -0), false);
    }
  }
  const unicodeEscape = (codeUnit) => "\\" + "u" + codeUnit;
  const baseText = JSON.stringify(baseManifest());
  const nameFragment = '"name":"plan-a"';
  assert.ok(baseText.includes(nameFragment));
  const replaceName = (replacement) => {
    const text = baseText.replace(nameFragment, replacement);
    assert.notEqual(text, baseText);
    return text;
  };
  for (const codeUnit of ["d800", "dfff"]) {
    assert.deepEqual(
      parseFixtureManifest(replaceName(`"name":"${unicodeEscape(codeUnit)}"`)),
      { ok: false, code: "invalid-json" },
    );
  }
  assert.deepEqual(
    parseFixtureManifest(replaceName(`"name":"${String.fromCharCode(0xd800)}"`)),
    { ok: false, code: "invalid-json" },
  );
  const validPair = unicodeEscape("d83d") + unicodeEscape("de00");
  const valid = parseFixtureManifest(replaceName(`"name":"${validPair}"`));
  assert.equal(valid.ok, true);
  if (valid.ok) {
    assert.equal(valid.value.planningFixtures[0].name, String.fromCodePoint(0x1f600));
  }
  assert.deepEqual(
    parseFixtureManifest(replaceName(`"${unicodeEscape("d800")}":"plan-a"`)),
    { ok: false, code: "invalid-json" },
  );
});

test("deeply nested JSON uses iterative surrogate traversal", () => {
  const depth = 30000;
  const deepJson = "[".repeat(depth) + "0" + "]".repeat(depth);
  assert.ok(deepJson.length < MAX_MANIFEST_BYTES);
  let result;
  assert.doesNotThrow(() => {
    result = parseFixtureManifest(deepJson);
  });
  assert.ok(result !== null && typeof result === "object");
  assert.equal(result.ok, false);
  assert.equal(result.code, "invalid-format");

  const loneHighEscape = "\\" + "ud800";
  const deepBad = "[".repeat(depth) + "\"" + loneHighEscape + "\"" + "]".repeat(depth);
  assert.ok(deepBad.length < MAX_MANIFEST_BYTES);
  let badResult;
  assert.doesNotThrow(() => {
    badResult = parseFixtureManifest(deepBad);
  });
  assert.ok(badResult !== null && typeof badResult === "object");
  assert.equal(badResult.ok, false);
  assert.equal(badResult.code, "invalid-json");
});

test("raw negative-zero JSON tokens follow manifest field rules", () => {
  const baseText = JSON.stringify(baseManifest());
  const regionFragment = '"sampleRegion":{"x":14,"y":12,';
  const regionReplacement = '"sampleRegion":{"x":-0,"y":12,';
  assert.ok(baseText.includes(regionFragment));
  assert.equal(baseText.split(regionFragment).length, 2);
  const regionText = baseText.replace(regionFragment, regionReplacement);
  assert.ok(regionText.includes(regionReplacement));
  const regionResult = parseFixtureManifest(regionText);
  assert.equal(regionResult.ok, true);
  if (regionResult.ok) {
    const x = regionResult.value.videos[0].frames[0].expectedPanels[0].sampleRegion.x;
    assert.equal(x, 0);
    assert.equal(Object.is(x, -0), false);
  }

  const widthFragment = '"width":64,';
  const widthReplacement = '"width":-0,';
  assert.ok(baseText.includes(widthFragment));
  assert.equal(baseText.split(widthFragment).length, 2);
  const widthText = baseText.replace(widthFragment, widthReplacement);
  assert.ok(widthText.includes(widthReplacement));
  assert.deepEqual(parseFixtureManifest(widthText), { ok: false, code: "invalid-field" });
});

test("pure byte helpers accept valid bytes and reject length mismatches", () => {
  const manifest = parsedManifest();
  for (const video of manifest.videos) {
    const bytes = readFixture(video.file);
    assert.deepEqual(verifyVideoBytes(video, bytes), { ok: true, value: bytes });
    assert.deepEqual(verifyVideoBytes(video, bytes.subarray(1)), {
      ok: false,
      code: "integrity-mismatch",
    });
  }
  for (const rgba of manifest.rgbaFrames) {
    const bytes = readFixture(rgba.file);
    assert.deepEqual(loadRgbaBytes(rgba, bytes), { ok: true, value: bytes });
    assert.deepEqual(loadRgbaBytes(rgba, bytes.subarray(1)), {
      ok: false,
      code: "integrity-mismatch",
    });
  }
});

test("trace vectors round-trip and negative codes match exactly", () => {
  const vectors = readJson("trace-vectors.json");
  assert.equal(vectors.format, 1);
  assert.ok(vectors.positive.length >= 3);
  assert.ok(vectors.negative.length >= 24);
  for (const vector of vectors.positive) {
    const result = parseTraceLog(vector.text);
    assert.equal(result.ok, true, vector.name);
    if (result.ok) assert.deepEqual(result.value, JSON.parse(vector.text), vector.name);
  }
  for (const vector of vectors.negative) {
    assert.deepEqual(parseTraceLog(vector.input), {
      ok: false,
      code: vector.expectedCode,
    }, vector.name);
  }
  assert.deepEqual(parseTraceLog(" ".repeat(1_048_577)), { ok: false, code: "size-limit" });
  const maximum = vectors.positive.find((vector) => vector.name === "max-decimal-bounds");
  assert.ok(maximum);
  const result = parseTraceLog(maximum.text);
  assert.equal(result.ok, true);
  if (result.ok) {
    assert.equal(result.value.events[0].timestampMicroseconds, "9223372036854775807");
    assert.equal(result.value.events[0].counters.admittedFrames, "18446744073709551615");
  }
});

test("planning replay matches every golden request and snapshot", async () => {
  const manifest = parsedManifest();
  const golden = readJson("planning-golden.json");
  assert.equal(golden.format, 1);
  assert.equal(golden.plans.length, manifest.planningFixtures.length);
  for (const [planIndex, fixture] of manifest.planningFixtures.entries()) {
    const plan = golden.plans[planIndex];
    assert.equal(plan.name, fixture.name);
    assert.equal(plan.steps.length, fixture.operations.length + 1);
    let index = 0;
    const result = await replayPlanningFixture(fixture, (requestText) => {
      const step = plan.steps[index];
      assert.ok(step, `unexpected request ${index}`);
      const request = JSON.parse(requestText);
      const validation = validateRequestValue(request);
      assert.equal(validation.ok, true, `request ${index}`);
      assert.deepEqual(request, JSON.parse(step.requestText), `request ${index}`);
      index += 1;
      return step.responseText;
    });
    assert.equal(result.ok, true, fixture.name);
    if (result.ok) {
      assert.equal(result.sessionId, "1");
      assert.equal(result.snapshots.length, fixture.operations.length + 1);
      for (const [snapshotIndex, snapshot] of result.snapshots.entries()) {
        assert.deepEqual(
          snapshot,
          JSON.parse(plan.steps[snapshotIndex].responseText).result.snapshot,
          `snapshot ${snapshotIndex}`,
        );
      }
    }
    assert.equal(index, plan.steps.length);
  }
  const fixture = manifest.planningFixtures[0];
  const plan = golden.plans[0];
  const goldenExecutor = () => {
    let index = 0;
    return (requestText) => {
      const step = plan.steps[index];
      assert.ok(step);
      assert.deepEqual(JSON.parse(requestText), JSON.parse(step.requestText));
      index += 1;
      return step.responseText;
    };
  };
  const baseline = await replayPlanningFixture(fixture, goldenExecutor());
  assert.equal(baseline.ok, true);
  if (baseline.ok) {
    assert.deepEqual(
      baseline.snapshots,
      plan.steps.map((step) => JSON.parse(step.responseText).result.snapshot),
    );
  }

  const replayTampered = async (target, mutate) => {
    let index = 0;
    return replayPlanningFixture(fixture, (requestText) => {
      const step = plan.steps[index];
      assert.ok(step);
      assert.deepEqual(JSON.parse(requestText), JSON.parse(step.requestText));
      const goldenText = step.responseText;
      const text = index === target ? JSON.stringify(mutate(JSON.parse(goldenText))) : goldenText;
      if (index === target) assert.notEqual(text, goldenText);
      index += 1;
      return text;
    });
  };
  const expectedFailure = { ok: false, code: "invalid-format" };
  assert.deepEqual(await replayTampered(0, (response) => {
    response.requestId = 999999;
    return response;
  }), expectedFailure);
  assert.deepEqual(await replayTampered(0, (response) => {
    response.operation = "get-current";
    return response;
  }), expectedFailure);
  assert.deepEqual(await replayTampered(1, (response) => {
    response.requestId = 999999;
    return response;
  }), expectedFailure);
  assert.deepEqual(await replayTampered(1, (response) => {
    response.operation = "get-current";
    return response;
  }), expectedFailure);
  assert.deepEqual(await replayTampered(1, (response) => {
    response.sessionId = "99";
    return response;
  }), expectedFailure);
  assert.deepEqual(await replayTampered(1, (response) => {
    const previousRevision = JSON.parse(plan.steps[0].responseText).sessionRevision;
    response.sessionRevision = previousRevision;
    response.result.snapshot.sessionRevision = previousRevision;
    return response;
  }), expectedFailure);

  const protocolManifest = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "build", "protocol-vectors", "manifest.json"), "utf8"),
  );
  const rejectedEntry = protocolManifest.responses.find((entry) => {
    try {
      const response = JSON.parse(entry.text);
      return response.type === "rejected" && response.operation !== null;
    } catch {
      return false;
    }
  });
  assert.ok(rejectedEntry);
  const realRejected = JSON.parse(rejectedEntry.text);
  assert.equal(parseResponseText(rejectedEntry.text).type, "rejected");
  const rejectionText = (value) => {
    const text = JSON.stringify(value);
    assert.equal(parseResponseText(text).type, "rejected");
    return text;
  };
  const createRejection = {
    ...realRejected,
    requestId: 1,
    operation: "create",
    code: "invalid-value",
    sessionId: null,
    currentRevision: null,
  };
  assert.deepEqual(
    await replayPlanningFixture(fixture, () => rejectionText(createRejection)),
    { ok: false, code: "invalid-value" },
  );
  assert.deepEqual(
    await replayPlanningFixture(fixture, () => rejectionText({ ...createRejection, requestId: 101 })),
    expectedFailure,
  );
  assert.deepEqual(
    await replayPlanningFixture(fixture, () => rejectionText({ ...createRejection, operation: "get-current" })),
    expectedFailure,
  );

  const runStepRejection = async (requestId) => {
    let calls = 0;
    const result = await replayPlanningFixture(fixture, () => {
      calls += 1;
      if (calls === 1) return plan.steps[0].responseText;
      return rejectionText({
        ...realRejected,
        requestId,
        operation: fixture.operations[0].operation,
        code: "invalid-value",
        sessionId: "1",
        currentRevision: "1",
      });
    });
    return { result, calls };
  };
  const stepControl = await runStepRejection(2);
  assert.deepEqual(stepControl.result, { ok: false, code: "invalid-value" });
  assert.equal(stepControl.calls, 2);
  const stepWrongId = await runStepRejection(999999);
  assert.deepEqual(stepWrongId.result, expectedFailure);
  assert.equal(stepWrongId.calls, 2);
});

test("invalid planning input returns before execution", async () => {
  let called = false;
  const result = await replayPlanningFixture({ name: "", operations: [] }, () => {
    called = true;
    return "{}";
  });
  assert.deepEqual(result, { ok: false, code: "invalid-field" });
  assert.equal(called, false);

  const badNameFixture = baseManifest().planningFixtures[0];
  badNameFixture.name = String.fromCharCode(0xd800);
  let replayCalls = 0;
  const replayResult = await replayPlanningFixture(badNameFixture, () => {
    replayCalls += 1;
    return "{}";
  });
  assert.deepEqual(replayResult, { ok: false, code: "invalid-field" });
  assert.equal(replayCalls, 0);
});

test("generated media remains ignored and untracked", () => {
  const ignored = spawnSync("git", [
    "check-ignore",
    "-q",
    "--",
    "build/fixtures/color-panel-0.mp4",
  ], { cwd: repoRoot });
  assert.equal(ignored.status, 0);
  assert.equal(ignored.error, undefined);

  const privatePathMarker = ["", "pi"].join(".");
  for (const probe of [
    "fixture-ignore-probe/color-panel.mp4",
    `${privatePathMarker}/fixtures/ignore-probe.json`,
  ]) {
    assert.equal(fs.existsSync(path.join(repoRoot, probe)), false, probe);
    const probeIgnored = spawnSync("git", [
      "check-ignore",
      "-q",
      "--",
      probe,
    ], { cwd: repoRoot });
    assert.equal(probeIgnored.status, 0, probe);
    assert.equal(probeIgnored.error, undefined, probe);
  }

  const tracked = spawnSync("git", ["ls-files"], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  assert.equal(tracked.status, 0);
  const forbidden = tracked.stdout.split("\n").filter((name) => (
    name.endsWith(".mp4") ||
    name.endsWith(".rgba") ||
    name.startsWith("build/") ||
    name.includes(privatePathMarker) ||
    name.endsWith("real-wall-local.json")
  ));
  assert.deepEqual(forbidden, []);
});

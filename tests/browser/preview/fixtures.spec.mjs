import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import {
  manifestNegativeVectors,
  manifestPositiveIntegerFloatVectors,
  baseManifest,
} from "../../unit/manifest-vectors.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const fixtureRoot = path.join(repoRoot, "build", "fixtures");
const buildRoot = path.join(repoRoot, "build");
fs.mkdirSync(buildRoot, { recursive: true });
const tmpOutDir = fs.mkdtempSync(path.join(buildRoot, "fixture-tsc-"));
let protocolJs;
let traceJs;
let fixturesJs;
try {
  const transpile = spawnSync("./node_modules/.bin/tsc", [
    "app/src/protocol.ts",
    "app/src/trace.ts",
    "app/src/fixtures.ts",
    "--outDir",
    tmpOutDir,
    "--rootDir",
    "app/src",
    "--module",
    "esnext",
    "--target",
    "es2023",
    "--strict",
    "--skipLibCheck",
    "--allowImportingTsExtensions",
    "--rewriteRelativeImportExtensions",
  ], { cwd: repoRoot, encoding: "utf8" });
  assert.equal(transpile.error, undefined);
  assert.equal(transpile.status, 0, transpile.stderr.slice(0, 2000));
  protocolJs = fs.readFileSync(path.join(tmpOutDir, "protocol.js"), "utf8");
  traceJs = fs.readFileSync(path.join(tmpOutDir, "trace.js"), "utf8");
  fixturesJs = fs.readFileSync(path.join(tmpOutDir, "fixtures.js"), "utf8");
} finally {
  fs.rmSync(tmpOutDir, { recursive: true, force: true });
}

const manifestText = fs.readFileSync(path.join(fixtureRoot, "manifest.json"), "utf8");
const manifest = JSON.parse(manifestText);
const traceVectors = JSON.parse(fs.readFileSync(path.join(fixtureRoot, "trace-vectors.json"), "utf8"));
const planningGolden = JSON.parse(fs.readFileSync(path.join(fixtureRoot, "planning-golden.json"), "utf8"));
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
const rejectedResponse = JSON.parse(rejectedEntry.text);
const negativeVectors = manifestNegativeVectors();
const positiveFloatVectors = manifestPositiveIntegerFloatVectors();

async function registerModuleRoutes(page) {
  await page.route("**/__fixture_modules__/protocol.js", (route) => route.fulfill({
    status: 200,
    contentType: "application/javascript",
    body: protocolJs,
  }));
  await page.route("**/__fixture_modules__/trace.js", (route) => route.fulfill({
    status: 200,
    contentType: "application/javascript",
    body: traceJs,
  }));
  await page.route("**/__fixture_modules__/fixtures.js", (route) => route.fulfill({
    status: 200,
    contentType: "application/javascript",
    body: fixturesJs,
  }));
}

function assertClose(actual, expected, tolerance, label) {
  for (const channel of ["r", "g", "b", "a"]) {
    assert.ok(
      Math.abs(actual[channel] - expected[channel]) <= tolerance[channel],
      `${label} ${channel}: actual ${actual[channel]}, expected ${expected[channel]}, tolerance ${tolerance[channel]}`,
    );
  }
}

test("pure loaders and isolated WASM planning match golden vectors", async ({ page }) => {
  await registerModuleRoutes(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const result = await page.evaluate(async (input) => {
    const fixtureMod = await import("/__fixture_modules__/fixtures.js");
    const traceMod = await import("/__fixture_modules__/trace.js");
    const oversizedTrace = traceMod.parseTraceLog(" ".repeat(traceMod.MAX_TRACE_BYTES + 1));
    const manifestResult = fixtureMod.parseFixtureManifest(input.manifestText);
    const positiveTraces = input.traceVectors.positive.map((vector) => ({
      name: vector.name,
      result: traceMod.parseTraceLog(vector.text),
    }));
    const negativeTraces = input.traceVectors.negative.map((vector) => ({
      name: vector.name,
      result: traceMod.parseTraceLog(vector.input),
    }));
    const negativeManifests = input.negativeVectors.map((vector) => ({
      name: vector.name,
      result: fixtureMod.parseFixtureManifest(vector.input),
    }));
    const positiveManifests = input.positiveFloatVectors.map((vector) => ({
      name: vector.name,
      result: fixtureMod.parseFixtureManifest(vector.input),
    }));

    const baseText = JSON.stringify(input.baseManifest);
    const regionFragment = '"sampleRegion":{"x":14,"y":12,';
    const regionReplacement = '"sampleRegion":{"x":-0,"y":12,';
    const widthFragment = '"width":64,';
    const widthReplacement = '"width":-0,';
    for (const fragment of [regionFragment, widthFragment]) {
      if (!baseText.includes(fragment) || baseText.split(fragment).length !== 2) {
        throw new Error(`Expected one manifest fragment: ${fragment}`);
      }
    }
    const regionText = baseText.replace(regionFragment, regionReplacement);
    const widthText = baseText.replace(widthFragment, widthReplacement);
    if (!regionText.includes(regionReplacement) || !widthText.includes(widthReplacement)) {
      throw new Error("Raw negative-zero replacement failed");
    }
    const rawNegativeZero = {
      region: fixtureMod.parseFixtureManifest(regionText),
      width: fixtureMod.parseFixtureManifest(widthText),
    };

    const response = await fetch("/analysis.js");
    const jsText = await response.text();
    const blobUrl = URL.createObjectURL(new Blob([jsText], { type: "text/javascript" }));
    const plans = [];
    try {
      const wasm = await import(blobUrl);
      await wasm.default({ module_or_path: "/analysis_bg.wasm" });
      for (const [planIndex, fixture] of input.manifest.planningFixtures.entries()) {
        const owner = new wasm.AnalysisOwner();
        const requests = [];
        let replay;
        try {
          replay = await fixtureMod.replayPlanningFixture(fixture, (requestText) => {
            requests.push(requestText);
            return owner.handle(requestText);
          });
        } finally {
          owner.free();
        }
        const tamperResults = [];
        if (planIndex === 0) {
          for (const mode of ["requestId", "sessionId"]) {
            const tamperOwner = new wasm.AnalysisOwner();
            try {
              let index = 0;
              const result = await fixtureMod.replayPlanningFixture(fixture, (requestText) => {
                const responseText = tamperOwner.handle(requestText);
                const current = index;
                index += 1;
                if (current !== 1) return responseText;
                const response = JSON.parse(responseText);
                if (mode === "requestId") {
                  response.requestId = 999999;
                } else {
                  response.sessionId = "99";
                }
                const tamperedText = JSON.stringify(response);
                if (tamperedText === responseText) throw new Error("response tamper was vacuous");
                return tamperedText;
              });
              tamperResults.push({ mode, result });
            } finally {
              tamperOwner.free();
            }
          }
        }
        plans.push({ name: fixture.name, replay, requests, tamperResults });
      }
    } finally {
      URL.revokeObjectURL(blobUrl);
    }
    const rejectedResults = {};
    const rejectionText = (value) => JSON.stringify(value);
    const createRejection = {
      ...input.rejectedResponse,
      requestId: 1,
      operation: "create",
      code: "invalid-value",
      sessionId: null,
      currentRevision: null,
    };
    rejectedResults.createControl = await fixtureMod.replayPlanningFixture(
      input.manifest.planningFixtures[0],
      () => rejectionText(createRejection),
    );
    rejectedResults.createWrongId = await fixtureMod.replayPlanningFixture(
      input.manifest.planningFixtures[0],
      () => rejectionText({ ...createRejection, requestId: 101 }),
    );
    const runStepRejection = async (requestId) => {
      let calls = 0;
      const result = await fixtureMod.replayPlanningFixture(
        input.manifest.planningFixtures[0],
        () => {
          calls += 1;
          if (calls === 1) return input.planningGolden.plans[0].steps[0].responseText;
          return rejectionText({
            ...input.rejectedResponse,
            requestId,
            operation: input.manifest.planningFixtures[0].operations[0].operation,
            code: "invalid-value",
            sessionId: "1",
            currentRevision: "1",
          });
        },
      );
      return { result, calls };
    };
    rejectedResults.stepControl = await runStepRejection(2);
    rejectedResults.stepWrongId = await runStepRejection(999999);
    return {
      manifestResult,
      positiveTraces,
      negativeTraces,
      negativeManifests,
      positiveManifests,
      rawNegativeZero,
      oversizedTrace,
      plans,
      rejectedResults,
    };
  }, {
    manifestText,
    manifest,
    baseManifest: baseManifest(),
    traceVectors,
    planningGolden,
    rejectedResponse,
    negativeVectors,
    positiveFloatVectors,
  });

  assert.equal(result.manifestResult.ok, true);
  if (result.manifestResult.ok) assert.deepEqual(result.manifestResult.value, manifest);
  for (const vector of result.positiveTraces) {
    assert.equal(vector.result.ok, true, vector.name);
    if (vector.result.ok) {
      const expected = traceVectors.positive.find((candidate) => candidate.name === vector.name);
      assert.deepEqual(vector.result.value, JSON.parse(expected.text), vector.name);
    }
  }
  for (const vector of result.negativeTraces) {
    const expected = traceVectors.negative.find((candidate) => candidate.name === vector.name);
    assert.deepEqual(vector.result, { ok: false, code: expected.expectedCode }, vector.name);
  }

  assert.deepEqual(result.oversizedTrace, { ok: false, code: "size-limit" });

  for (const vector of result.negativeManifests) {
    const expected = negativeVectors.find((candidate) => candidate.name === vector.name);
    assert.deepEqual(vector.result, { ok: false, code: expected.expectedCode }, vector.name);
  }
  for (const vector of result.positiveManifests) {
    assert.equal(vector.result.ok, true, vector.name);
    if (vector.result.ok) {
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
      assert.deepEqual(vector.result.value, expected, vector.name);
    }
  }

  assert.equal(result.rawNegativeZero.region.ok, true);
  if (result.rawNegativeZero.region.ok) {
    const x = result.rawNegativeZero.region.value.videos[0].frames[0].expectedPanels[0].sampleRegion.x;
    assert.equal(x, 0);
    assert.equal(Object.is(x, -0), false);
  }
  assert.deepEqual(result.rawNegativeZero.width, { ok: false, code: "invalid-field" });

  for (const [planIndex, plan] of result.plans.entries()) {
    assert.equal(plan.replay.ok, true, plan.name);
    assert.equal(plan.tamperResults.length, planIndex === 0 ? 2 : 0);
    for (const tamper of plan.tamperResults) {
      assert.deepEqual(tamper.result, { ok: false, code: "invalid-format" }, `${plan.name} ${tamper.mode}`);
    }
    const golden = planningGolden.plans[planIndex];
    assert.equal(plan.requests.length, golden.steps.length);
    for (const [stepIndex, requestText] of plan.requests.entries()) {
      assert.deepEqual(JSON.parse(requestText), JSON.parse(golden.steps[stepIndex].requestText));
    }
    if (plan.replay.ok) {
      assert.equal(plan.replay.snapshots.length, golden.steps.length);
      for (const [stepIndex, snapshot] of plan.replay.snapshots.entries()) {
        assert.deepEqual(snapshot, JSON.parse(golden.steps[stepIndex].responseText).result.snapshot);
      }
    }
  }
  assert.deepEqual(result.rejectedResults.createControl, { ok: false, code: "invalid-value" });
  assert.deepEqual(result.rejectedResults.createWrongId, { ok: false, code: "invalid-format" });
  assert.deepEqual(result.rejectedResults.stepControl.result, { ok: false, code: "invalid-value" });
  assert.equal(result.rejectedResults.stepControl.calls, 2);
  assert.deepEqual(result.rejectedResults.stepWrongId.result, { ok: false, code: "invalid-format" });
  assert.equal(result.rejectedResults.stepWrongId.calls, 2);
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#create")).toBeEnabled();
});

test("HTML video applies display rotation duration and expected panel colours", async ({ page }) => {
  await page.goto("/");
  for (const video of manifest.videos) {
    const bytes = Array.from(fs.readFileSync(path.join(fixtureRoot, video.file)));
    const measured = await page.evaluate(async (input) => {
      const bytes = Uint8Array.from(input.bytes);
      const url = URL.createObjectURL(new Blob([bytes], { type: "video/mp4" }));
      const element = document.createElement("video");
      element.muted = true;
      element.playsInline = true;
      try {
        const metadata = new Promise((resolve, reject) => {
          element.addEventListener("loadedmetadata", resolve, { once: true });
          element.addEventListener("error", () => reject(new Error("video metadata failed")), { once: true });
        });
        element.src = url;
        await metadata;
        if (element.readyState < 2) {
          await new Promise((resolve) => element.addEventListener("loadeddata", resolve, { once: true }));
        }
        element.currentTime = 0;
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        element.pause();
        const canvas = document.createElement("canvas");
        canvas.width = input.video.displayWidth;
        canvas.height = input.video.displayHeight;
        const context = canvas.getContext("2d", { willReadFrequently: true });
        context.drawImage(element, 0, 0);
        const panels = input.video.frames[0].expectedPanels.map((panel) => {
          const region = panel.sampleRegion;
          const pixel = context.getImageData(region.x, region.y, 1, 1).data;
          return {
            actual: { r: pixel[0], g: pixel[1], b: pixel[2], a: pixel[3] },
            expected: { r: panel.rgba[0], g: panel.rgba[1], b: panel.rgba[2], a: panel.rgba[3] },
            tolerance: panel.rgbaTolerance,
          };
        });
        return {
          width: element.videoWidth,
          height: element.videoHeight,
          duration: element.duration,
          panels,
        };
      } finally {
        element.pause();
        element.removeAttribute("src");
        element.load();
        URL.revokeObjectURL(url);
      }
    }, { bytes, video });
    assert.equal(measured.width, video.displayWidth, video.file);
    assert.equal(measured.height, video.displayHeight, video.file);
    assert.ok(Math.abs(measured.duration - 0.163456) <= 1e-6, video.file);
    for (const [index, panel] of measured.panels.entries()) {
      assertClose(panel.actual, panel.expected, panel.tolerance, `${video.file} panel ${index}`);
    }
  }
});

test("VideoDecoder reads sample tables timestamps and coded panel colours", async ({ page }) => {
  await page.goto("/");
  const timingFields = (timing) => timing.map((sample) => ({
    timestampMicroseconds: sample.timestampMicroseconds,
    durationMicroseconds: sample.durationMicroseconds,
    sampleType: sample.sampleType,
  }));
  for (const video of manifest.videos) {
    const bytes = Array.from(fs.readFileSync(path.join(fixtureRoot, video.file)));
    const decoded = await page.evaluate(async (input) => {
      const bytes = Uint8Array.from(input.bytes);
      const deriveSampleTiming = (inputBytes) => {
        const view = new DataView(inputBytes.buffer, inputBytes.byteOffset, inputBytes.byteLength);
        const u32 = (offset) => view.getUint32(offset);
        const ascii = (offset) => String.fromCharCode(...inputBytes.subarray(offset, offset + 4));
        const boxes = (start, end) => {
          const result = [];
          let position = start;
          while (position + 8 <= end) {
            const size = u32(position);
            if (size < 8 || position + size > end) throw new Error("invalid MP4 box size");
            result.push({ start: position, size, type: ascii(position + 4) });
            position += size;
          }
          if (position !== end) throw new Error("truncated MP4 box");
          return result;
        };
        const child = (start, end, kind) => {
          const found = boxes(start, end).find((box) => box.type === kind);
          if (!found) throw new Error(`missing MP4 box ${kind}`);
          return found;
        };
        const moov = child(0, inputBytes.byteLength, "moov");
        const tracks = boxes(moov.start + 8, moov.start + moov.size)
          .filter((box) => box.type === "trak");
        let selected = null;
        for (const trak of tracks) {
          const mdia = child(trak.start + 8, trak.start + trak.size, "mdia");
          const minf = child(mdia.start + 8, mdia.start + mdia.size, "minf");
          const stbl = child(minf.start + 8, minf.start + minf.size, "stbl");
          const stsd = child(stbl.start + 8, stbl.start + stbl.size, "stsd");
          const avc1 = boxes(stsd.start + 16, stsd.start + stsd.size)
            .find((box) => box.type === "avc1");
          if (avc1) {
            selected = { mdia, stbl, avc1 };
            break;
          }
        }
        if (!selected) throw new Error("missing avc1 video track");
        const { mdia, stbl, avc1 } = selected;
        const mdhd = child(mdia.start + 8, mdia.start + mdia.size, "mdhd");
        if (inputBytes[mdhd.start + 8] !== 0) throw new Error("unsupported mdhd version");
        const timescale = u32(mdhd.start + 20);
        if (timescale === 0) throw new Error("invalid mdhd timescale");
        const stblEnd = stbl.start + stbl.size;
        const stco = child(stbl.start + 8, stblEnd, "stco");
        const stsz = child(stbl.start + 8, stblEnd, "stsz");
        const stts = child(stbl.start + 8, stblEnd, "stts");
        const avcc = child(avc1.start + 86, avc1.start + avc1.size, "avcC");
        const description = inputBytes.slice(avcc.start + 8, avcc.start + avcc.size);
        const chunkOffset = u32(stco.start + 16);
        const sampleCount = u32(stsz.start + 16);
        const sampleSizes = Array.from(
          { length: sampleCount },
          (_, index) => u32(stsz.start + 20 + index * 4),
        );
        const deltas = [];
        const sttsEntries = u32(stts.start + 12);
        for (let index = 0; index < sttsEntries; index += 1) {
          const count = u32(stts.start + 16 + index * 8);
          const delta = u32(stts.start + 20 + index * 8);
          for (let sample = 0; sample < count; sample += 1) deltas.push(delta);
        }
        if (deltas.length !== sampleCount) throw new Error("stts and stsz sample counts differ");
        const stss = boxes(stbl.start + 8, stblEnd).find((box) => box.type === "stss");
        const syncSamples = stss === undefined ? null : new Set(
          Array.from(
            { length: u32(stss.start + 12) },
            (_, index) => u32(stss.start + 16 + index * 4),
          ),
        );
        const scale = BigInt(timescale);
        let ticks = 0n;
        const timing = deltas.map((delta, index) => {
          const duration = BigInt(delta) * 1_000_000n / scale;
          const timestamp = ticks * 1_000_000n / scale;
          ticks += BigInt(delta);
          return {
            timestampMicroseconds: String(timestamp),
            durationMicroseconds: String(duration),
            sampleType: syncSamples === null || syncSamples.has(index + 1) ? "key" : "delta",
            timestamp: Number(timestamp),
            duration: Number(duration),
          };
        });
        const samples = [];
        let sampleOffset = chunkOffset;
        for (const size of sampleSizes) {
          samples.push(inputBytes.slice(sampleOffset, sampleOffset + size));
          sampleOffset += size;
        }
        return {
          timing,
          samples,
          description,
          firstDeltaOffset: stts.start + 20,
          firstSyncOffset: stss === undefined ? null : stss.start + 16,
        };
      };
      const derived = deriveSampleTiming(bytes);
      const expected = input.video.frames.map((frame) => ({
        timestampMicroseconds: frame.timestampMicroseconds,
        durationMicroseconds: frame.durationMicroseconds,
        sampleType: frame.sampleType,
      }));
      const corruptedDelta = bytes.slice();
      new DataView(
        corruptedDelta.buffer,
        corruptedDelta.byteOffset,
        corruptedDelta.byteLength,
      ).setUint32(derived.firstDeltaOffset, 41000);
      const corruptedTiming = deriveSampleTiming(corruptedDelta).timing;
      if (derived.firstSyncOffset === null) throw new Error("missing stss");
      const corruptedSync = bytes.slice();
      new DataView(
        corruptedSync.buffer,
        corruptedSync.byteOffset,
        corruptedSync.byteLength,
      ).setUint32(derived.firstSyncOffset, 2);
      const corruptedTypes = deriveSampleTiming(corruptedSync).timing
        .map((sample) => sample.sampleType);
      const canvas = document.createElement("canvas");
      canvas.width = 64;
      canvas.height = 48;
      const context = canvas.getContext("2d", { willReadFrequently: true });
      const frames = [];
      let callbackError = null;
      let decoderError = null;
      const decoder = new VideoDecoder({
        output(frame) {
          try {
            const index = frames.length;
            const expectedFrame = input.video.frames[index];
            context.drawImage(frame, 0, 0);
            const panels = expectedFrame.expectedPanels.map((panel) => {
              const region = panel.sampleRegion;
              let x = region.x;
              let y = region.y;
              if (input.video.rotationDegrees === 90) {
                x = region.y;
                y = 47 - region.x;
              } else if (input.video.rotationDegrees === 270) {
                x = 63 - region.y;
                y = region.x;
              }
              const pixel = context.getImageData(x, y, 1, 1).data;
              return {
                actual: { r: pixel[0], g: pixel[1], b: pixel[2], a: pixel[3] },
                expected: { r: panel.rgba[0], g: panel.rgba[1], b: panel.rgba[2], a: panel.rgba[3] },
                tolerance: panel.rgbaTolerance,
              };
            });
            frames.push({ timestamp: frame.timestamp, duration: frame.duration, panels });
          } catch (error) {
            callbackError = error;
          } finally {
            frame.close();
          }
        },
        error(error) {
          decoderError = error;
        },
      });
      try {
        decoder.configure({
          codec: "avc1.42001f",
          codedWidth: 64,
          codedHeight: 48,
          description: derived.description,
        });
        for (const [index, data] of derived.samples.entries()) {
          const sample = derived.timing[index];
          const chunk = new EncodedVideoChunk({
            type: sample.sampleType,
            timestamp: sample.timestamp,
            duration: sample.duration,
            data,
          });
          decoder.decode(chunk);
        }
        await decoder.flush();
        if (callbackError) throw callbackError;
        if (decoderError) throw decoderError;
        return {
          frames,
          derived: derived.timing,
          expected,
          corruptedTiming,
          originalTypes: derived.timing.map((sample) => sample.sampleType),
          corruptedTypes,
        };
      } finally {
        if (decoder.state !== "closed") decoder.close();
      }
    }, { bytes, video });

    assert.equal(decoded.frames.length, 4, video.file);
    assert.deepEqual(timingFields(decoded.derived), decoded.expected, video.file);
    assert.notDeepEqual(timingFields(decoded.corruptedTiming), decoded.expected, video.file);
    assert.notDeepEqual(decoded.corruptedTypes, decoded.originalTypes, video.file);
    assert.deepEqual(decoded.frames.map((frame) => frame.timestamp), [0, 40000, 90000, 123456]);
    assert.deepEqual(decoded.frames.map((frame) => frame.duration), [40000, 50000, 33456, 40000]);
    for (const [frameIndex, frame] of decoded.frames.entries()) {
      for (const [panelIndex, panel] of frame.panels.entries()) {
        assertClose(panel.actual, panel.expected, panel.tolerance, `${video.file} frame ${frameIndex} panel ${panelIndex}`);
      }
    }
  }
});

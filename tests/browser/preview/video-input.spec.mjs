import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";

import { entryModuleUrl } from "../entry-module.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const fixtureRoot = path.join(repoRoot, "build", "fixtures");
const buildRoot = path.join(repoRoot, "build");
fs.mkdirSync(buildRoot, { recursive: true });
const tmpOutDir = fs.mkdtempSync(path.join(buildRoot, "video-input-tsc-"));
let protocolJs;
let videoInputJs;
try {
  const transpile = spawnSync("./node_modules/.bin/tsc", [
    "app/src/protocol.ts",
    "app/src/video-input.ts",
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
  videoInputJs = fs.readFileSync(path.join(tmpOutDir, "video-input.js"), "utf8");
} finally {
  fs.rmSync(tmpOutDir, { recursive: true, force: true });
}

const manifest = JSON.parse(fs.readFileSync(path.join(fixtureRoot, "manifest.json"), "utf8"));
test.setTimeout(90_000);

async function registerModuleRoutes(page) {
  await page.route("**/__video_input_modules__/protocol.js", (route) => route.fulfill({
    status: 200,
    contentType: "application/javascript",
    body: protocolJs,
  }));
  await page.route("**/__video_input_modules__/video-input.js", (route) => route.fulfill({
    status: 200,
    contentType: "application/javascript",
    body: videoInputJs,
  }));
}

async function openPage(page) {
  await registerModuleRoutes(page);
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
}

function evidenceOf(snapshot) {
  const output = snapshot.outputs.find((candidate) => candidate.revision.kind === "evidence");
  assert.ok(output);
  assert.equal(output.declaration.kind, "evidence");
  return output.declaration;
}

function assertClose(actual, expected, tolerance, label) {
  for (const [index, channel] of ["r", "g", "b", "a"].entries()) {
    assert.ok(
      Math.abs(actual[index] - expected[index]) <= tolerance[channel],
      `${label} ${channel}: actual ${actual[index]}, expected ${expected[index]}, tolerance ${tolerance[channel]}`,
    );
  }
}

function childBox(bytes, start, end, type) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let position = start;
  while (position + 8 <= end) {
    const size = view.getUint32(position);
    const boxType = String.fromCharCode(...bytes.subarray(position + 4, position + 8));
    assert.ok(size >= 8 && position + size <= end, `Invalid MP4 box at ${position}`);
    if (boxType === type) return { start: position, size };
    position += size;
  }
  assert.fail(`Missing MP4 box ${type}`);
}

function sampleTable(bytes) {
  let range = childBox(bytes, 0, bytes.byteLength, "moov");
  for (const type of ["trak", "mdia", "minf", "stbl"]) {
    range = childBox(bytes, range.start + 8, range.start + range.size, type);
  }
  const end = range.start + range.size;
  return {
    stco: childBox(bytes, range.start + 8, end, "stco"),
    stsz: childBox(bytes, range.start + 8, end, "stsz"),
  };
}

function mp4SampleRanges(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const { stco, stsz } = sampleTable(bytes);
  assert.equal(view.getUint32(stco.start + 12), 1);
  assert.equal(view.getUint32(stsz.start + 12), 0);
  const sampleCount = view.getUint32(stsz.start + 16);
  let offset = view.getUint32(stco.start + 16);
  const ranges = [];
  for (let index = 0; index < sampleCount; index += 1) {
    const length = view.getUint32(stsz.start + 20 + index * 4);
    ranges.push({ offset, length });
    offset += length;
  }
  return ranges;
}

async function installUrlObservation(page) {
  await page.addInitScript(() => {
    const observation = { created: [], revoked: [], elements: [] };
    Object.defineProperty(globalThis, "__videoUrlObservation", { value: observation });
    const create = URL.createObjectURL.bind(URL);
    const revoke = URL.revokeObjectURL.bind(URL);
    URL.createObjectURL = (blob) => {
      const url = create(blob);
      observation.created.push({ url, type: blob.type });
      return url;
    };
    URL.revokeObjectURL = (url) => {
      observation.revoked.push(url);
      revoke(url);
    };
    const createElement = document.createElement.bind(document);
    document.createElement = (name, ...args) => {
      const element = createElement(name, ...args);
      if (name.toLowerCase() === "video") observation.elements.push(element);
      return element;
    };
  });
}

async function urlObservation(page) {
  return page.evaluate(() => ({
    created: globalThis.__videoUrlObservation.created,
    revoked: globalThis.__videoUrlObservation.revoked,
  }));
}

async function installFakeVideos(page) {
  await page.evaluate(() => {
    class FakeNativeFrame {
      constructor(spec) {
        this.timestamp = spec.timestamp ?? 0;
        this.duration = spec.duration === undefined ? 40_000 : spec.duration;
        this.displayWidth = spec.displayWidth ?? spec.width ?? 2;
        this.displayHeight = spec.displayHeight ?? spec.height ?? 1;
        this.codedWidth = spec.codedWidth ?? spec.width ?? 2;
        this.codedHeight = spec.codedHeight ?? spec.height ?? 1;
        this.rotationDegrees = spec.rotationDegrees ?? 0;
        this.pixels = spec.pixels ?? new Uint8Array(this.displayWidth * this.displayHeight * 4);
        if (spec.pixels === undefined) {
          for (let index = 0; index < this.pixels.length; index += 4) {
            this.pixels[index] = 10;
            this.pixels[index + 1] = 20;
            this.pixels[index + 2] = 30;
          }
        }
        this.closeCount = 0;
      }

      extractPixels() {
        return this.pixels.slice();
      }

      close() {
        this.closeCount += 1;
      }
    }

    class FakeVideo {
      constructor(frameSpecs, options) {
        this.frameSpecs = frameSpecs;
        this.metadataSpec = options.metadataSpec ?? null;
        this.duration = options.duration ?? 1;
        this.failCaptureAt = options.failCaptureAt ?? -1;
        this.failureCode = options.failureCode ?? 3;
        this.readyState = 4;
        this.error = null;
        this.currentTime = 0;
        this.index = 0;
        this.captureCount = 0;
        this.nativeFrames = [];
        this.seekTargets = [];
        this.releaseCount = 0;
        this.metadataHandler = null;
        this.dataHandler = null;
        this.seekHandler = null;
      }

      waitLoadedMetadata() {
        return this.metadataHandler === null ? Promise.resolve() : this.metadataHandler(this);
      }

      waitLoadedData() {
        return this.dataHandler === null ? Promise.resolve() : this.dataHandler(this);
      }

      seek(target) {
        this.seekTargets.push(target);
        this.index = target === 0.000001 ? 0 : this.index + 1;
        this.currentTime = target;
        return this.seekHandler === null ? Promise.resolve() : this.seekHandler(target, this);
      }

      captureFrame() {
        const call = this.captureCount;
        this.captureCount += 1;
        if (call === this.failCaptureAt) {
          this.error = { code: this.failureCode };
          throw new Error("Injected media failure");
        }
        const spec = call === 0
          ? (this.metadataSpec ?? this.frameSpecs[0])
          : (this.frameSpecs[this.index] ?? this.frameSpecs.at(-1));
        const frame = new FakeNativeFrame(spec);
        this.nativeFrames.push(frame);
        return frame;
      }

      release() {
        this.releaseCount += 1;
      }
    }

    globalThis.__createFakeVideo = (frameSpecs, options = {}) => {
      const video = new FakeVideo(frameSpecs, options);
      const created = [];
      const revoked = [];
      const env = {
        createObjectURL(bytes, type) {
          created.push({ bytes: bytes.slice(), type });
          return `blob:fake-${created.length}`;
        },
        revokeObjectURL(url) {
          revoked.push(url);
        },
        openVideo() {
          return video;
        },
      };
      return { video, env, created, revoked };
    };
  });
}

test("generated videos decode to canonical display pixels and metadata", async ({ page }) => {
  await openPage(page);
  for (const video of manifest.videos) {
    const bytes = Array.from(fs.readFileSync(path.join(fixtureRoot, video.file)));
    const result = await page.evaluate(async (input) => {
      const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
      const created = [];
      const revoked = [];
      const adapter = new VideoInput({
        timeoutMs: 5000,
        env: {
          createObjectURL(bytes, type) {
            const url = URL.createObjectURL(new Blob([bytes], { type }));
            created.push({ url, type });
            return url;
          },
          revokeObjectURL(url) {
            revoked.push(url);
            URL.revokeObjectURL(url);
          },
        },
      });
      const handles = [];
      try {
        const file = new File([Uint8Array.from(input.bytes)], input.video.file, { type: "video/mp4" });
        const loaded = await adapter.loadFile(file);
        const frames = [];
        const drain = await adapter.readFrames("1", (frame) => {
          const pixels = frame.pixels.readPixels();
          handles.push(frame.pixels);
          let alpha255 = true;
          for (let index = 3; index < pixels.length; index += 4) {
            if (pixels[index] !== 255) alpha255 = false;
          }
          const expected = input.video.frames[frames.length];
          const panels = expected.expectedPanels.map((panel) => {
            const offset = (panel.sampleRegion.y * frame.frame.width + panel.sampleRegion.x) * 4;
            return {
              actual: Array.from(pixels.slice(offset, offset + 4)),
              expected: panel.rgba,
              tolerance: panel.rgbaTolerance,
            };
          });
          frames.push({
            frame: frame.frame,
            byteStride: frame.byteStride,
            pixelFormat: frame["pixelFormat"],
            rowOrder: frame.rowOrder,
            sourceDimensions: frame.sourceDimensions,
            displayDimensions: frame.displayDimensions,
            normalization: frame.normalization,
            camera: frame.camera,
            byteLength: pixels.byteLength,
            alpha255,
            panels,
          });
          return "continue";
        });
        const readErrors = handles.map((handle) => {
          try {
            handle.readPixels();
            return null;
          } catch (error) {
            return {
              instance: error instanceof VideoInputError,
              name: error.name,
              code: error.code,
              decodedFrames: error.decodedFrames,
            };
          }
        });
        const revokedBeforeClose = [...revoked];
        const currentUrl = adapter.currentUrl;
        adapter.close();
        adapter.close();
        return {
          loaded,
          drain,
          frames,
          handlesClosed: handles.map((handle) => handle.closed),
          readErrors,
          created,
          revokedBeforeClose,
          revokedAfterClose: [...revoked],
          currentUrl,
        };
      } finally {
        adapter.close();
      }
    }, { bytes, video });

    assert.deepEqual(result.loaded, {
      kind: "recorded-video",
      name: video.file,
      durationMicroseconds: "163456",
      sourceDimensions: { width: 64, height: 48 },
      displayDimensions: { width: video.displayWidth, height: video.displayHeight },
      rotationDegrees: video.rotationDegrees,
    });
    assert.deepEqual(result.drain, { status: "complete", decodedFrames: 4 });
    assert.equal(result.frames.length, 4);
    assert.deepEqual(
      result.frames.map((frame) => frame.frame.frameId.sourceSequence),
      ["1", "2", "3", "4"],
    );
    assert.deepEqual(
      result.frames.map((frame) => frame.frame.timestampMicroseconds),
      video.frames.map((frame) => frame.timestampMicroseconds),
    );
    for (const [index, frame] of result.frames.entries()) {
      const label = `${video.file} frame ${index}`;
      assert.equal(frame.frame.frameId.sourceId, "1");
      assert.equal(frame.frame.width, video.displayWidth);
      assert.equal(frame.frame.height, video.displayHeight);
      assert.equal(frame["pixelFormat"], "rgba8");
      assert.equal(frame.rowOrder, "top-to-bottom");
      assert.equal(frame.byteStride, frame.frame.width * 4);
      assert.equal(frame.byteLength, frame.frame.width * frame.frame.height * 4);
      assert.equal(frame.alpha255, true);
      assert.deepEqual(frame.sourceDimensions, { width: 64, height: 48 });
      assert.deepEqual(frame.displayDimensions, {
        width: frame.frame.width,
        height: frame.frame.height,
      });
      assert.deepEqual(frame.normalization, {
        alpha: "force-255",
        rotationDegrees: video.rotationDegrees,
        scaling: "none",
      });
      assert.deepEqual(frame.camera, { status: "unavailable" });
      for (const [panelIndex, panel] of frame.panels.entries()) {
        assertClose(panel.actual, panel.expected, panel.tolerance, `${label} panel ${panelIndex}`);
      }
    }
    assert.deepEqual(result.handlesClosed, [true, true, true, true]);
    for (const error of result.readErrors) {
      assert.deepEqual(error, {
        instance: true,
        name: "VideoInputError",
        code: "pixel-handle-closed",
        decodedFrames: 0,
      });
    }
    assert.equal(result.created.length, 1);
    assert.equal(result.created[0].type, "video/mp4");
    assert.equal(result.currentUrl, result.created[0].url);
    assert.match(result.currentUrl, /^blob:/);
    assert.deepEqual(result.revokedBeforeClose, []);
    assert.deepEqual(result.revokedAfterClose, [result.created[0].url]);
  }
});

test("the shell exposes local video controls and only the client export", async ({ page }) => {
  await openPage(page);
  await expect(page.locator("#video-file")).toBeVisible();
  await expect(page.locator("#video-preview")).toBeVisible();
  await expect(page.locator("#video-status")).toHaveAttribute("data-video-state", "idle");
  await expect(page.locator("#video-status")).toHaveText("No video selected");
  await expect(page.locator("#video-metadata")).toHaveText("");
  const moduleUrl = entryModuleUrl(page);
  const moduleKeys = await page.evaluate(async (url) => Object.keys(await import(url)).sort(), moduleUrl);
  assert.deepEqual(moduleKeys, ["analysisClient"]);
  expect(page.workers()).toHaveLength(1);
});

for (const scenario of ["complete", "stop", "throw", "early-close"]) {
  test(`real pixel handles and URLs follow the ${scenario} path`, async ({ page }) => {
    await openPage(page);
    const bytes = Array.from(fs.readFileSync(path.join(fixtureRoot, "color-panel-0.mp4")));
    const result = await page.evaluate(async (input) => {
      const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
      const created = [];
      const revoked = [];
      const adapter = new VideoInput({
        timeoutMs: 5000,
        env: {
          createObjectURL(bytes, type) {
            const url = URL.createObjectURL(new Blob([bytes], { type }));
            created.push(url);
            return url;
          },
          revokeObjectURL(url) {
            revoked.push(url);
            URL.revokeObjectURL(url);
          },
        },
      });
      const handles = [];
      const expected = new Error("Consumer failed");
      let retainedAlpha = null;
      let drain = null;
      let caught = null;
      try {
        await adapter.loadFile(new File([Uint8Array.from(input.bytes)], "clip.mp4", { type: "video/mp4" }));
        try {
          drain = await adapter.readFrames("1", (frame) => {
            handles.push(frame.pixels);
            const pixels = frame.pixels.readPixels();
            if (input.scenario === "early-close" && handles.length === 1) {
              retainedAlpha = pixels[3];
              frame.pixels.close();
              frame.pixels.close();
            }
            if (input.scenario === "throw" && handles.length === 1) throw expected;
            if (input.scenario === "stop" && handles.length === 2) return "stop";
            return "continue";
          });
        } catch (error) {
          caught = error;
        }
        const readErrors = handles.map((handle) => {
          try {
            handle.readPixels();
            return null;
          } catch (error) {
            return {
              instance: error instanceof VideoInputError,
              code: error.code,
              decodedFrames: error.decodedFrames,
            };
          }
        });
        const revokedBeforeClose = [...revoked];
        adapter.close();
        adapter.close();
        return {
          drain,
          caughtName: caught === null ? null : caught.name,
          sameConsumerError: caught === expected,
          handlesClosed: handles.map((handle) => handle.closed),
          readErrors,
          retainedAlpha,
          created,
          revokedBeforeClose,
          revokedAfterClose: [...revoked],
        };
      } finally {
        adapter.close();
      }
    }, { bytes, scenario });

    if (scenario === "complete" || scenario === "early-close") {
      assert.deepEqual(result.drain, { status: "complete", decodedFrames: 4 });
      assert.equal(result.caughtName, null);
    } else if (scenario === "stop") {
      assert.deepEqual(result.drain, {
        status: "incomplete",
        decodedFrames: 2,
        reason: "consumer-stop",
      });
      assert.equal(result.caughtName, null);
    } else {
      assert.equal(result.drain, null);
      assert.equal(result.caughtName, "Error");
      assert.equal(result.sameConsumerError, true);
    }
    assert.ok(result.handlesClosed.length > 0);
    assert.ok(result.handlesClosed.every(Boolean));
    for (const error of result.readErrors) {
      assert.deepEqual(error, { instance: true, code: "pixel-handle-closed", decodedFrames: 0 });
    }
    if (scenario === "early-close") assert.equal(result.retainedAlpha, 255);
    assert.equal(result.created.length, 1);
    assert.deepEqual(result.revokedBeforeClose, []);
    assert.deepEqual(result.revokedAfterClose, result.created);
  });
}

test("replacement and close revoke each active object URL once", async ({ page }) => {
  await openPage(page);
  const videos = manifest.videos.slice(0, 2).map((video) => ({
    name: video.file,
    bytes: Array.from(fs.readFileSync(path.join(fixtureRoot, video.file))),
  }));
  const result = await page.evaluate(async (input) => {
    const { VideoInput } = await import("/__video_input_modules__/video-input.js");
    const created = [];
    const revoked = [];
    const adapter = new VideoInput({
      timeoutMs: 5000,
      env: {
        createObjectURL(bytes, type) {
          const url = URL.createObjectURL(new Blob([bytes], { type }));
          created.push(url);
          return url;
        },
        revokeObjectURL(url) {
          revoked.push(url);
          URL.revokeObjectURL(url);
        },
      },
    });
    try {
      const first = await adapter.loadFile(new File(
        [Uint8Array.from(input.videos[0].bytes)],
        input.videos[0].name,
        { type: "video/mp4" },
      ));
      const firstUrl = adapter.currentUrl;
      const revokedAfterFirst = [...revoked];
      const second = await adapter.loadFile(new File(
        [Uint8Array.from(input.videos[1].bytes)],
        input.videos[1].name,
        { type: "video/mp4" },
      ));
      const secondUrl = adapter.currentUrl;
      const revokedAfterReplacement = [...revoked];
      adapter.close();
      adapter.close();
      return {
        first,
        second,
        firstUrl,
        secondUrl,
        created,
        revokedAfterFirst,
        revokedAfterReplacement,
        revokedAfterClose: [...revoked],
        currentUrl: adapter.currentUrl,
      };
    } finally {
      adapter.close();
    }
  }, { videos });
  assert.equal(result.first.displayDimensions.width, 64);
  assert.equal(result.first.displayDimensions.height, 48);
  assert.equal(result.second.displayDimensions.width, 48);
  assert.equal(result.second.displayDimensions.height, 64);
  assert.equal(result.created.length, 2);
  assert.equal(result.firstUrl, result.created[0]);
  assert.equal(result.secondUrl, result.created[1]);
  assert.deepEqual(result.revokedAfterFirst, []);
  assert.deepEqual(result.revokedAfterReplacement, [result.firstUrl]);
  assert.deepEqual(result.revokedAfterClose, [result.firstUrl, result.secondUrl]);
  assert.equal(result.currentUrl, null);
});

test("domain evidence preserves source order and rejects duplicate sequences", async ({ page }) => {
  await openPage(page);
  await installFakeVideos(page);
  const moduleUrl = entryModuleUrl(page);
  const result = await page.evaluate(async (url) => {
    const { analysisClient: client } = await import(url);
    const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
    const evidenceOf = (snapshot) => snapshot.outputs.find(
      (output) => output.revision.kind === "evidence",
    ).declaration;
    const capture = async (promise) => {
      try {
        await promise;
        return null;
      } catch (error) {
        return { name: error.name, code: error.code };
      }
    };
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    let revision = created.snapshot.sessionRevision;
    const declared = await client.declareSource(sessionId, revision, {
      kind: "recorded-video",
      name: "ordered.mp4",
    });
    revision = declared.snapshot.sessionRevision;
    const sourceId = evidenceOf(declared.snapshot).sources[0].sourceId;
    const specs = [0, 40_000, 40_000, -100].map((timestamp) => ({
      timestamp,
      duration: 40_000,
      width: 2,
      height: 1,
    }));
    const fake = globalThis.__createFakeVideo(specs, { metadataSpec: specs[0], duration: 1 });
    const adapter = new VideoInput({ env: fake.env });
    const handles = [];
    const sequences = [];
    const timestamps = [];
    await adapter.loadFile(new File([Uint8Array.of(1)], "ordered.mp4", { type: "video/mp4" }));
    const drain = await adapter.readFrames(sourceId, async (frame) => {
      handles.push(frame.pixels);
      sequences.push(frame.frame.frameId.sourceSequence);
      timestamps.push(frame.frame.timestampMicroseconds);
      const changed = await client.declareFrame(sessionId, revision, {
        sourceId: frame.frame.frameId.sourceId,
        sourceSequence: frame.frame.frameId.sourceSequence,
        timestampMicroseconds: frame.frame.timestampMicroseconds,
        width: frame.frame.width,
        height: frame.frame.height,
      });
      revision = changed.snapshot.sessionRevision;
      return sequences.length === 4 ? "stop" : "continue";
    });
    const readErrors = handles.map((handle) => {
      try {
        handle.readPixels();
        return null;
      } catch (error) {
        return {
          instance: error instanceof VideoInputError,
          code: error.code,
          decodedFrames: error.decodedFrames,
        };
      }
    });
    const revokedBeforeClose = [...fake.revoked];
    adapter.close();
    adapter.close();
    const current = await client.getCurrent(sessionId);
    const duplicate = await capture(client.declareFrame(sessionId, revision, {
      sourceId,
      sourceSequence: "4",
      timestampMicroseconds: "40000",
      width: 2,
      height: 1,
    }));
    const stale = await capture(client.declareFrame(sessionId, revision, {
      sourceId,
      sourceSequence: "3",
      timestampMicroseconds: "40000",
      width: 2,
      height: 1,
    }));
    const afterRejections = await client.getCurrent(sessionId);
    return {
      drain,
      sequences,
      timestamps,
      handlesClosed: handles.map((handle) => handle.closed),
      readErrors,
      nativeCloseCounts: fake.video.nativeFrames.map((frame) => frame.closeCount),
      createdCount: fake.created.length,
      revokedBeforeClose,
      revokedAfterClose: [...fake.revoked],
      snapshot: current.snapshot,
      afterRejections: afterRejections.snapshot,
      duplicate,
      stale,
    };
  }, moduleUrl);

  assert.deepEqual(result.drain, {
    status: "incomplete",
    decodedFrames: 4,
    reason: "consumer-stop",
  });
  assert.deepEqual(result.sequences, ["1", "2", "3", "4"]);
  assert.deepEqual(result.timestamps, ["0", "40000", "40000", "-100"]);
  const evidence = evidenceOf(result.snapshot);
  assert.deepEqual(evidence.sources, [
    { sourceId: "1", kind: "recorded-video", name: "ordered.mp4" },
  ]);
  assert.deepEqual(evidence.frames.map((frame) => frame.frameId.sourceSequence), ["1", "2", "3", "4"]);
  assert.deepEqual(
    evidence.frames.map((frame) => frame.timestampMicroseconds),
    ["0", "40000", "40000", "-100"],
  );
  assert.deepEqual(result.afterRejections, result.snapshot);
  assert.deepEqual(result.duplicate, { name: "OperationRejectedError", code: "duplicate-frame" });
  assert.deepEqual(result.stale, { name: "OperationRejectedError", code: "stale-frame-sequence" });
  assert.deepEqual(result.handlesClosed, [true, true, true, true]);
  for (const error of result.readErrors) {
    assert.deepEqual(error, { instance: true, code: "pixel-handle-closed", decodedFrames: 0 });
  }
  assert.ok(result.nativeCloseCounts.every((count) => count === 1));
  assert.equal(result.createdCount, 1);
  assert.deepEqual(result.revokedBeforeClose, []);
  assert.deepEqual(result.revokedAfterClose, ["blob:fake-1"]);
});

test("a partial media failure retains declared evidence and closes handles", async ({ page }) => {
  await openPage(page);
  await installFakeVideos(page);
  const moduleUrl = entryModuleUrl(page);
  const result = await page.evaluate(async (url) => {
    const { analysisClient: client } = await import(url);
    const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
    const created = await client.createSession();
    const sessionId = created.snapshot.sessionId;
    let revision = created.snapshot.sessionRevision;
    const declared = await client.declareSource(sessionId, revision, {
      kind: "recorded-video",
      name: "partial.mp4",
    });
    revision = declared.snapshot.sessionRevision;
    const evidence = declared.snapshot.outputs.find(
      (output) => output.revision.kind === "evidence",
    ).declaration;
    const sourceId = evidence.sources[0].sourceId;
    const specs = [
      { timestamp: 0, duration: 40_000, width: 2, height: 1 },
      { timestamp: 40_000, duration: 40_000, width: 2, height: 1 },
    ];
    const fake = globalThis.__createFakeVideo(specs, {
      metadataSpec: specs[0],
      duration: 1,
      failCaptureAt: 2,
    });
    const adapter = new VideoInput({ env: fake.env });
    const handles = [];
    let caught = null;
    await adapter.loadFile(new File([Uint8Array.of(1)], "partial.mp4", { type: "video/mp4" }));
    try {
      await adapter.readFrames(sourceId, async (frame) => {
        handles.push(frame.pixels);
        const changed = await client.declareFrame(sessionId, revision, {
          sourceId: frame.frame.frameId.sourceId,
          sourceSequence: frame.frame.frameId.sourceSequence,
          timestampMicroseconds: frame.frame.timestampMicroseconds,
          width: frame.frame.width,
          height: frame.frame.height,
        });
        revision = changed.snapshot.sessionRevision;
        return "continue";
      });
    } catch (error) {
      caught = error;
    }
    const readErrors = handles.map((handle) => {
      try {
        handle.readPixels();
        return null;
      } catch (error) {
        return {
          instance: error instanceof VideoInputError,
          code: error.code,
          decodedFrames: error.decodedFrames,
        };
      }
    });
    const revokedBeforeClose = [...fake.revoked];
    adapter.close();
    adapter.close();
    const current = await client.getCurrent(sessionId);
    return {
      error: caught === null ? null : {
        instance: caught instanceof VideoInputError,
        name: caught.name,
        code: caught.code,
        decodedFrames: caught.decodedFrames,
      },
      handlesClosed: handles.map((handle) => handle.closed),
      readErrors,
      nativeCloseCounts: fake.video.nativeFrames.map((frame) => frame.closeCount),
      revokedBeforeClose,
      revokedAfterClose: [...fake.revoked],
      snapshot: current.snapshot,
    };
  }, moduleUrl);

  assert.deepEqual(result.error, {
    instance: true,
    name: "VideoInputError",
    code: "decode-failed",
    decodedFrames: 1,
  });
  const evidence = evidenceOf(result.snapshot);
  assert.deepEqual(evidence.sources, [
    { sourceId: "1", kind: "recorded-video", name: "partial.mp4" },
  ]);
  assert.deepEqual(evidence.frames, [{
    frameId: { sourceId: "1", sourceSequence: "1" },
    timestampMicroseconds: "0",
    width: 2,
    height: 1,
  }]);
  assert.deepEqual(result.handlesClosed, [true]);
  assert.deepEqual(result.readErrors, [
    { instance: true, code: "pixel-handle-closed", decodedFrames: 0 },
  ]);
  assert.ok(result.nativeCloseCounts.every((count) => count === 1));
  assert.deepEqual(result.revokedBeforeClose, []);
  assert.deepEqual(result.revokedAfterClose, ["blob:fake-1"]);
});

test("close wakes a pending seek and waits for a pending consumer", async ({ page }) => {
  await openPage(page);
  await installFakeVideos(page);
  const result = await page.evaluate(async () => {
    const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
    const deferred = () => {
      let resolve;
      const promise = new Promise((resolvePromise) => {
        resolve = resolvePromise;
      });
      return { promise, resolve };
    };
    const within = async (promise) => {
      let timer;
      try {
        return await Promise.race([
          promise,
          new Promise((_, reject) => {
            timer = setTimeout(() => reject(new Error("The drain did not settle")), 1000);
          }),
        ]);
      } finally {
        clearTimeout(timer);
      }
    };
    const capture = async (promise) => {
      try {
        await promise;
        return null;
      } catch (error) {
        return {
          instance: error instanceof VideoInputError,
          code: error.code,
          decodedFrames: error.decodedFrames,
        };
      }
    };
    const spec = { timestamp: 0, duration: 40_000, width: 2, height: 1 };
    const seekFake = globalThis.__createFakeVideo([spec], { metadataSpec: spec, duration: 1 });
    const seekAdapter = new VideoInput({ env: seekFake.env });
    await seekAdapter.loadFile(new File([Uint8Array.of(1)], "seek.mp4", { type: "video/mp4" }));
    const seekStarted = deferred();
    const seekPending = deferred();
    seekFake.video.seekHandler = () => {
      seekStarted.resolve();
      return seekPending.promise;
    };
    const seeking = seekAdapter.readFrames("1", () => "continue");
    await seekStarted.promise;
    seekAdapter.close();
    const seekResult = await within(seeking);
    const seekRevokedAfterClose = [...seekFake.revoked];
    seekAdapter.close();

    const consumeFake = globalThis.__createFakeVideo([spec], { metadataSpec: spec, duration: 1 });
    const consumeAdapter = new VideoInput({ env: consumeFake.env });
    await consumeAdapter.loadFile(new File([Uint8Array.of(1)], "consume.mp4", { type: "video/mp4" }));
    const consumeStarted = deferred();
    const consumePending = deferred();
    let handle;
    let settled = false;
    const consuming = consumeAdapter.readFrames("1", (frame) => {
      handle = frame.pixels;
      consumeStarted.resolve();
      return consumePending.promise;
    }).then((value) => {
      settled = true;
      return value;
    });
    await consumeStarted.promise;
    const busy = await capture(consumeAdapter.readFrames("1", () => "continue"));
    consumeAdapter.close();
    await Promise.resolve();
    const settledBeforeConsumer = settled;
    consumePending.resolve("continue");
    const consumeResult = await within(consuming);
    const closedRead = await capture(consumeAdapter.readFrames("1", () => "continue"));
    const closedLoad = await capture(consumeAdapter.loadFile(
      new File([Uint8Array.of(1)], "closed.mp4", { type: "video/mp4" }),
    ));
    const consumeRevokedAfterClose = [...consumeFake.revoked];
    consumeAdapter.close();
    let handleRead = null;
    try {
      handle.readPixels();
    } catch (error) {
      handleRead = {
        instance: error instanceof VideoInputError,
        code: error.code,
        decodedFrames: error.decodedFrames,
      };
    }
    return {
      seekResult,
      seekRevokedAfterClose,
      seekRevokedAfterSecondClose: [...seekFake.revoked],
      seekReleaseCount: seekFake.video.releaseCount,
      seekNativeCloseCounts: seekFake.video.nativeFrames.map((frame) => frame.closeCount),
      consumeResult,
      settledBeforeConsumer,
      busy,
      closedRead,
      closedLoad,
      handleClosed: handle.closed,
      handleRead,
      consumeNativeCloseCounts: consumeFake.video.nativeFrames.map((frame) => frame.closeCount),
      consumeRevokedAfterClose,
      consumeRevokedAfterSecondClose: [...consumeFake.revoked],
      consumeReleaseCount: consumeFake.video.releaseCount,
      consumeCreatedCount: consumeFake.created.length,
    };
  });

  assert.deepEqual(result.seekResult, {
    status: "incomplete",
    decodedFrames: 0,
    reason: "adapter-closed",
  });
  assert.deepEqual(result.seekRevokedAfterClose, ["blob:fake-1"]);
  assert.deepEqual(result.seekRevokedAfterSecondClose, ["blob:fake-1"]);
  assert.equal(result.seekReleaseCount, 1);
  assert.ok(result.seekNativeCloseCounts.every((count) => count === 1));
  assert.deepEqual(result.consumeResult, {
    status: "incomplete",
    decodedFrames: 1,
    reason: "adapter-closed",
  });
  assert.equal(result.settledBeforeConsumer, false);
  assert.deepEqual(result.busy, { instance: true, code: "busy", decodedFrames: 0 });
  assert.deepEqual(result.closedRead, { instance: true, code: "closed", decodedFrames: 0 });
  assert.deepEqual(result.closedLoad, { instance: true, code: "closed", decodedFrames: 0 });
  assert.equal(result.handleClosed, true);
  assert.deepEqual(result.handleRead, {
    instance: true,
    code: "pixel-handle-closed",
    decodedFrames: 0,
  });
  assert.ok(result.consumeNativeCloseCounts.every((count) => count === 1));
  assert.deepEqual(result.consumeRevokedAfterClose, ["blob:fake-1"]);
  assert.deepEqual(result.consumeRevokedAfterSecondClose, ["blob:fake-1"]);
  assert.equal(result.consumeReleaseCount, 1);
  assert.equal(result.consumeCreatedCount, 1);
});

test("garbage and truncated media fail before source declaration", async ({ page }) => {
  await openPage(page);
  const original = fs.readFileSync(path.join(fixtureRoot, "color-panel-0.mp4"));
  const cases = [
    {
      name: "garbage.mp4",
      bytes: Array.from(Uint8Array.from({ length: 64 }, (_, index) => (index * 37 + 11) & 0xff)),
    },
    {
      name: "half.mp4",
      bytes: Array.from(original.subarray(0, Math.floor(original.length * 0.5))),
    },
    {
      name: "three-quarter.mp4",
      bytes: Array.from(original.subarray(0, Math.floor(original.length * 0.75))),
    },
  ];
  const moduleUrl = entryModuleUrl(page);
  const results = await page.evaluate(async (input) => {
    const { analysisClient: client } = await import(input.moduleUrl);
    const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
    const createdSession = await client.createSession();
    const sessionId = createdSession.snapshot.sessionId;
    let revision = createdSession.snapshot.sessionRevision;
    const results = [];
    for (const item of input.cases) {
      const created = [];
      const revoked = [];
      const adapter = new VideoInput({
        timeoutMs: 5000,
        env: {
          createObjectURL(bytes, type) {
            const url = URL.createObjectURL(new Blob([bytes], { type }));
            created.push(url);
            return url;
          },
          revokeObjectURL(url) {
            revoked.push(url);
            URL.revokeObjectURL(url);
          },
        },
      });
      const read = adapter.readFrames.bind(adapter);
      let readStarts = 0;
      adapter.readFrames = (...args) => {
        readStarts += 1;
        return read(...args);
      };
      let caught = null;
      try {
        const loaded = await adapter.loadFile(new File(
          [Uint8Array.from(item.bytes)],
          item.name,
          { type: "video/mp4" },
        ));
        const declared = await client.declareSource(sessionId, revision, {
          kind: loaded.kind,
          name: loaded.name,
        });
        revision = declared.snapshot.sessionRevision;
        const evidence = declared.snapshot.outputs.find(
          (output) => output.revision.kind === "evidence",
        ).declaration;
        const sourceId = evidence.sources.at(-1).sourceId;
        await adapter.readFrames(sourceId, () => "continue");
      } catch (error) {
        caught = error;
      }
      const current = await client.getCurrent(sessionId);
      const evidence = current.snapshot.outputs.find(
        (output) => output.revision.kind === "evidence",
      ).declaration;
      const revokedBeforeClose = [...revoked];
      adapter.close();
      adapter.close();
      results.push({
        name: item.name,
        error: caught === null ? null : {
          instance: caught instanceof VideoInputError,
          code: caught.code,
          decodedFrames: caught.decodedFrames,
        },
        readStarts,
        sourceCount: evidence.sources.length,
        frameCount: evidence.frames.length,
        created,
        revokedBeforeClose,
        revokedAfterClose: [...revoked],
      });
    }
    return results;
  }, { moduleUrl, cases });

  assert.equal(results.length, 3);
  for (const result of results) {
    assert.deepEqual(result.error, {
      instance: true,
      code: "unsupported-media",
      decodedFrames: 0,
    }, result.name);
    assert.equal(result.readStarts, 0, result.name);
    assert.equal(result.sourceCount, 0, result.name);
    assert.equal(result.frameCount, 0, result.name);
    assert.equal(result.created.length, 1, result.name);
    assert.deepEqual(result.revokedBeforeClose, result.created, result.name);
    assert.deepEqual(result.revokedAfterClose, result.created, result.name);
  }
});

test("corrupting the computed sample header fails before reading frames", async ({ page }) => {
  const original = fs.readFileSync(path.join(fixtureRoot, "color-panel-0.mp4"));
  const ranges = mp4SampleRanges(original);
  assert.deepEqual(ranges, [
    { offset: 36, length: 368 },
    { offset: 404, length: 414 },
    { offset: 818, length: 375 },
    { offset: 1193, length: 376 },
  ]);
  const corruptionStart = ranges[1].offset + 4;
  const corruptionEnd = corruptionStart + 12;
  assert.equal(corruptionStart, 408);
  assert.equal(corruptionEnd - 1, 419);
  assert.equal(corruptionEnd - corruptionStart, 12);
  const corrupted = original.slice();
  corrupted.fill(0xff, corruptionStart, corruptionEnd);
  for (let index = 0; index < original.length; index += 1) {
    const expected = index >= corruptionStart && index < corruptionEnd ? 0xff : original[index];
    assert.equal(corrupted[index], expected);
  }

  await openPage(page);
  const moduleUrl = entryModuleUrl(page);
  const result = await page.evaluate(async (input) => {
    const { analysisClient: client } = await import(input.moduleUrl);
    const { VideoInput, VideoInputError } = await import("/__video_input_modules__/video-input.js");
    const createdSession = await client.createSession();
    const sessionId = createdSession.snapshot.sessionId;
    let revision = createdSession.snapshot.sessionRevision;
    const created = [];
    const revoked = [];
    const adapter = new VideoInput({
      timeoutMs: 5000,
      env: {
        createObjectURL(bytes, type) {
          const url = URL.createObjectURL(new Blob([bytes], { type }));
          created.push(url);
          return url;
        },
        revokeObjectURL(url) {
          revoked.push(url);
          URL.revokeObjectURL(url);
        },
      },
    });
    const read = adapter.readFrames.bind(adapter);
    let readStarts = 0;
    adapter.readFrames = (...args) => {
      readStarts += 1;
      return read(...args);
    };
    let caught = null;
    try {
      const loaded = await adapter.loadFile(new File(
        [Uint8Array.from(input.bytes)],
        "corrupted.mp4",
        { type: "video/mp4" },
      ));
      const declared = await client.declareSource(sessionId, revision, {
        kind: loaded.kind,
        name: loaded.name,
      });
      revision = declared.snapshot.sessionRevision;
      const evidence = declared.snapshot.outputs.find(
        (output) => output.revision.kind === "evidence",
      ).declaration;
      await adapter.readFrames(evidence.sources.at(-1).sourceId, () => "continue");
    } catch (error) {
      caught = error;
    }
    const current = await client.getCurrent(sessionId);
    const evidence = current.snapshot.outputs.find(
      (output) => output.revision.kind === "evidence",
    ).declaration;
    const revokedBeforeClose = [...revoked];
    adapter.close();
    adapter.close();
    return {
      error: caught === null ? null : {
        instance: caught instanceof VideoInputError,
        code: caught.code,
        decodedFrames: caught.decodedFrames,
      },
      readStarts,
      sourceCount: evidence.sources.length,
      frameCount: evidence.frames.length,
      created,
      revokedBeforeClose,
      revokedAfterClose: [...revoked],
      revision: current.snapshot.sessionRevision,
    };
  }, { moduleUrl, bytes: Array.from(corrupted) });

  assert.deepEqual(result.error, {
    instance: true,
    code: "decode-failed",
    decodedFrames: 0,
  });
  assert.equal(result.readStarts, 0);
  assert.equal(result.sourceCount, 0);
  assert.equal(result.frameCount, 0);
  assert.equal(result.revision, "1");
  assert.equal(result.created.length, 1);
  assert.deepEqual(result.revokedBeforeClose, result.created);
  assert.deepEqual(result.revokedAfterClose, result.created);
});

test("the UI reports media failure without a terminal host error", async ({ page }) => {
  const original = fs.readFileSync(path.join(fixtureRoot, "color-panel-0.mp4"));
  const ranges = mp4SampleRanges(original);
  const corrupted = original.slice();
  corrupted.fill(0xff, ranges[1].offset + 4, ranges[1].offset + 16);
  await installUrlObservation(page);
  await openPage(page);
  await page.locator("#video-file").setInputFiles({
    name: "color-panel-0.mp4",
    mimeType: "video/mp4",
    buffer: corrupted,
  });
  await expect(page.locator("#video-status")).toHaveAttribute("data-video-state", "error");
  await expect(page.locator("#video-status")).toHaveText("Video input error: VideoInputError: decode-failed");
  await expect(page.locator("#error")).toHaveText("");
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#video-metadata")).toHaveText("");
  assert.equal(await page.locator("#video-preview").getAttribute("src"), null);
  const moduleUrl = entryModuleUrl(page);
  const clientState = await page.evaluate(async (url) => {
    const { analysisClient } = await import(url);
    return { readiness: analysisClient.readiness, current: analysisClient.currentSession };
  }, moduleUrl);
  assert.deepEqual(clientState, { readiness: "ready", current: null });
  const observation = await urlObservation(page);
  const created = observation.created.filter((entry) => entry.type === "video/mp4");
  assert.equal(created.length, 1);
  assert.deepEqual(observation.revoked, [created[0].url]);
  expect(page.workers()).toHaveLength(1);
});

test("native frame transfer closes the sender and preserves the receiver", async ({ page }) => {
  await openPage(page);
  const result = await page.evaluate(async () => {
    const source = document.createElement("canvas");
    source.width = 2;
    source.height = 2;
    const sourceContext = source.getContext("2d");
    sourceContext.fillStyle = "rgb(12, 34, 56)";
    sourceContext.fillRect(0, 0, 2, 2);
    const sender = new VideoFrame(source, { timestamp: 0, duration: 40_000 });
    const channel = new MessageChannel();
    let receiver = null;
    const errorName = async (operation) => {
      try {
        await operation();
        return null;
      } catch (error) {
        return error.name;
      }
    };
    try {
      const received = new Promise((resolve) => {
        channel.port1.onmessage = (event) => resolve(event.data);
      });
      channel.port2.postMessage(sender, [sender]);
      receiver = await received;
      const senderWidth = sender.codedWidth;
      const allocationError = await errorName(() => sender.allocationSize());
      const copyError = await errorName(() => sender.copyTo(new Uint8Array(16)));
      sender.close();
      sender.close();

      const target = document.createElement("canvas");
      target.width = receiver.displayWidth;
      target.height = receiver.displayHeight;
      const targetContext = target.getContext("2d", { willReadFrequently: true });
      targetContext.drawImage(receiver, 0, 0);
      const drawable = targetContext.getImageData(0, 0, target.width, target.height).data;
      const receiverWidth = receiver.codedWidth;
      const receiverHeight = receiver.codedHeight;
      const pixel = Array.from(drawable.slice(0, 4));
      receiver.close();
      receiver.close();

      let lateMessages = 0;
      channel.port2.onmessage = () => {
        lateMessages += 1;
      };
      channel.port1.close();
      channel.port2.postMessage("after-close");
      await new Promise((resolve) => setTimeout(resolve, 20));
      channel.port2.close();
      return {
        senderWidth,
        allocationError,
        copyError,
        receiverWidth,
        receiverHeight,
        pixel,
        lateMessages,
      };
    } finally {
      sender.close();
      receiver?.close();
      channel.port1.close();
      channel.port2.close();
    }
  });
  assert.equal(result.senderWidth, 0);
  assert.equal(result.allocationError, "InvalidStateError");
  assert.equal(result.copyError, "InvalidStateError");
  assert.equal(result.receiverWidth, 2);
  assert.equal(result.receiverHeight, 2);
  assert.deepEqual(result["pixel"], [12, 34, 56, 255]);
  assert.equal(result.lateMessages, 0);
});

test("real file input loads replaces and disposes a local video", async ({ page }) => {
  const requests = [];
  page.on("request", (request) => {
    requests.push({ method: request.method(), url: request.url(), resourceType: request.resourceType() });
  });
  await installUrlObservation(page);
  await openPage(page);
  const moduleUrl = entryModuleUrl(page);
  const readCurrent = () => page.evaluate(async (url) => {
    const { analysisClient } = await import(url);
    return analysisClient.currentSession;
  }, moduleUrl);
  const videoSources = () => page.evaluate(() => {
    const elements = [
      ...document.querySelectorAll("video"),
      ...globalThis.__videoUrlObservation.elements,
    ];
    return [...new Set(elements)].map((element) => element.src).filter((value) => value !== "");
  });
  const videoUrlCounts = async () => {
    const observation = await urlObservation(page);
    const created = observation.created
      .filter((entry) => entry.type === "video/mp4")
      .map((entry) => entry.url);
    return {
      created,
      revoked: observation.revoked.filter((url) => created.includes(url)),
    };
  };

  await page.locator("#video-file").setInputFiles(path.join(fixtureRoot, "color-panel-0.mp4"));
  await expect(page.locator("#video-status")).toHaveAttribute("data-video-state", "complete");
  await expect(page.locator("#video-status")).toHaveText("Video loaded");
  await expect(page.locator("#video-metadata")).toHaveText(
    "decoded=4 selected=1 ts=0 size=64x48 stride=256 camera=unavailable",
  );
  await expect(page.locator("#status")).toHaveText("Session created");
  assert.match(await page.locator("#video-preview").evaluate((video) => video.src), /^blob:/);
  await expect.poll(() => page.locator("#video-preview").evaluate(
    (video) => [video.videoWidth, video.videoHeight],
  )).toEqual([64, 48]);
  const firstSources = await videoSources();
  assert.ok(firstSources.length > 0);
  assert.ok(firstSources.every((url) => url.startsWith("blob:")));
  const firstSnapshot = await readCurrent();
  assert.ok(firstSnapshot);
  const firstEvidence = evidenceOf(firstSnapshot);
  assert.deepEqual(firstEvidence.sources, [
    { sourceId: "1", kind: "recorded-video", name: "color-panel-0.mp4" },
  ]);
  assert.deepEqual(firstEvidence.frames, [{
    frameId: { sourceId: "1", sourceSequence: "1" },
    timestampMicroseconds: "0",
    width: 64,
    height: 48,
  }]);
  assert.deepEqual(await videoUrlCounts(), { created: [firstSources[0]], revoked: [] });

  await page.locator("#video-file").setInputFiles(path.join(fixtureRoot, "color-panel-90.mp4"));
  await expect(page.locator("#video-status")).toHaveAttribute("data-video-state", "complete");
  await expect(page.locator("#video-status")).toHaveText("Video loaded");
  await expect(page.locator("#video-metadata")).toHaveText(
    "decoded=4 selected=1 ts=0 size=48x64 stride=192 camera=unavailable",
  );
  assert.match(await page.locator("#video-preview").evaluate((video) => video.src), /^blob:/);
  await expect.poll(() => page.locator("#video-preview").evaluate(
    (video) => [video.videoWidth, video.videoHeight],
  )).toEqual([48, 64]);
  const secondSources = await videoSources();
  assert.ok(secondSources.length > 0);
  assert.ok(secondSources.every((url) => url.startsWith("blob:")));
  const secondSnapshot = await readCurrent();
  assert.ok(secondSnapshot);
  assert.notEqual(secondSnapshot.sessionId, firstSnapshot.sessionId);
  const secondEvidence = evidenceOf(secondSnapshot);
  assert.deepEqual(secondEvidence.sources, [
    { sourceId: "1", kind: "recorded-video", name: "color-panel-90.mp4" },
  ]);
  assert.deepEqual(secondEvidence.frames, [{
    frameId: { sourceId: "1", sourceSequence: "1" },
    timestampMicroseconds: "0",
    width: 48,
    height: 64,
  }]);
  const replacedUrls = await videoUrlCounts();
  assert.equal(replacedUrls.created.length, 2);
  assert.deepEqual(replacedUrls.revoked, [replacedUrls.created[0]]);

  await expect(page.locator("#dispose")).toBeEnabled();
  await page.locator("#dispose").click();
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#video-status")).toHaveAttribute("data-video-state", "idle");
  await expect(page.locator("#video-status")).toHaveText("No video selected");
  await expect(page.locator("#video-metadata")).toHaveText("");
  assert.equal(await page.locator("#video-preview").getAttribute("src"), null);
  const disposedUrls = await videoUrlCounts();
  assert.equal(disposedUrls.created.length, 2);
  assert.deepEqual(disposedUrls.revoked, disposedUrls.created);
  const clientState = await page.evaluate(async (url) => {
    const { analysisClient } = await import(url);
    return { readiness: analysisClient.readiness, current: analysisClient.currentSession };
  }, moduleUrl);
  assert.deepEqual(clientState, { readiness: "ready", current: null });
  expect(page.workers()).toHaveLength(1);

  assert.ok(requests.length > 0);
  assert.ok(requests.every((request) => request.method === "GET"));
  const networkVideoRequests = requests.filter((request) => {
    const url = new URL(request.url);
    return (url.protocol === "http:" || url.protocol === "https:")
      && url.pathname.toLowerCase().endsWith(".mp4");
  });
  assert.deepEqual(networkVideoRequests, []);
});

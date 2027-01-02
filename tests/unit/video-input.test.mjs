import assert from "node:assert/strict";
import test from "node:test";

import {
  CanonicalPixelHandle,
  VideoInput,
  VideoInputError,
} from "../../app/src/video-input.ts";

const INITIAL_SEEK = 0.000001;

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

function flush() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

async function waitUntil(predicate) {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    if (predicate()) return;
    await flush();
  }
  assert.fail("The expected asynchronous state was not reached");
}

async function within(promise, milliseconds = 200) {
  let timer;
  try {
    return await Promise.race([
      promise,
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error("The operation did not settle promptly")), milliseconds);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

async function captureError(promise) {
  let captured = null;
  try {
    await promise;
  } catch (error) {
    captured = error;
  }
  assert.ok(captured !== null, "The operation should reject");
  return captured;
}

function assertInputError(error, code, decodedFrames) {
  assert.ok(error instanceof VideoInputError);
  assert.equal(error.name, "VideoInputError");
  assert.equal(error.code, code);
  assert.equal(error.decodedFrames, decodedFrames);
}

function defaultPixels(width, height) {
  const pixels = new Uint8Array(width * height * 4);
  for (let index = 0; index < pixels.length; index += 4) {
    pixels[index] = 10;
    pixels[index + 1] = 20;
    pixels[index + 2] = 30;
    pixels[index + 3] = 0;
  }
  return pixels;
}

class FakeNativeFrame {
  constructor(spec) {
    this.timestamp = spec.timestamp ?? 0;
    this.duration = spec.duration === undefined ? 40_000 : spec.duration;
    this.displayWidth = spec.displayWidth ?? spec.width ?? 2;
    this.displayHeight = spec.displayHeight ?? spec.height ?? 1;
    this.codedWidth = spec.codedWidth ?? spec.width ?? 2;
    this.codedHeight = spec.codedHeight ?? spec.height ?? 1;
    this.rotationDegrees = spec.rotationDegrees ?? 0;
    this.pixels = spec.pixels ?? defaultPixels(this.displayWidth, this.displayHeight);
    this.extractError = spec.extractError ?? null;
    this.extractCount = 0;
    this.closeCount = 0;
  }

  extractPixels() {
    this.extractCount += 1;
    if (this.extractError !== null) throw this.extractError;
    return this.pixels.slice();
  }

  close() {
    this.closeCount += 1;
  }
}

class FakeVideo {
  constructor(frameSpecs, options = {}) {
    assert.ok(frameSpecs.length > 0);
    this.frameSpecs = frameSpecs;
    this.metadataSpec = options.metadataSpec ?? null;
    this.duration = options.duration ?? Math.max(
      ...frameSpecs.map((frame) => (frame.timestamp ?? 0) + (frame.duration ?? 40_000)),
    ) / 1_000_000;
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
    this.index = target === INITIAL_SEEK ? 0 : this.index + 1;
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

function makeEnv(videos) {
  const created = [];
  const revoked = [];
  let openCount = 0;
  const env = {
    createObjectURL(bytes, type) {
      created.push({ bytes: bytes.slice(), type });
      return `blob:fake-${created.length}`;
    },
    revokeObjectURL(url) {
      revoked.push(url);
    },
    openVideo(url) {
      const video = videos[openCount];
      openCount += 1;
      assert.ok(video, "A fake video is available for each open");
      video.openedUrl = url;
      return video;
    },
  };
  return { env, created, revoked };
}

function makeAdapter(videos, options = {}) {
  const spies = makeEnv(Array.isArray(videos) ? videos : [videos]);
  const adapter = new VideoInput({ timeoutMs: 25, ...options, env: spies.env });
  return { adapter, ...spies };
}

function makeFile(name = "clip.mp4", bytes = Uint8Array.of(1, 2, 3), type = "video/mp4") {
  return new File([bytes], name, { type });
}

function validSpec(overrides = {}) {
  return { timestamp: 0, duration: 40_000, width: 2, height: 1, ...overrides };
}

test("module import and construction do not access browser media globals", () => {
  assert.equal(typeof globalThis.VideoFrame, "undefined");
  assert.equal(typeof globalThis.HTMLVideoElement, "undefined");
  const adapter = new VideoInput();
  assert.equal(adapter.currentUrl, null);
  adapter.close();
  adapter.close();
});

test("argument checks and inactive reads fail before media side effects", async () => {
  const video = new FakeVideo([validSpec()]);
  const { adapter, created } = makeAdapter(video);
  await assert.rejects(adapter.loadFile({}), TypeError);
  await assert.rejects(adapter.readFrames("0", () => "continue"), TypeError);
  await assert.rejects(adapter.readFrames("01", () => "continue"), TypeError);
  await assert.rejects(adapter.readFrames("1", null), TypeError);
  assertInputError(
    await captureError(adapter.readFrames("1", () => "continue")),
    "unsupported-media",
    0,
  );
  assert.equal(created.length, 0);
  assert.equal(video.captureCount, 0);
});

test("load validates size, media duration, dimensions, and initial native cleanup", async () => {
  const empty = new FakeVideo([validSpec()]);
  const emptySetup = makeAdapter(empty);
  assertInputError(await captureError(emptySetup.adapter.loadFile(makeFile("empty.mp4", new Uint8Array()))), "unsupported-media", 0);
  assert.equal(emptySetup.created.length, 0);

  const oversized = new FakeVideo([validSpec()]);
  const oversizedSetup = makeAdapter(oversized, { maxInputBytes: 2 });
  const file = makeFile();
  let arrayReads = 0;
  file.arrayBuffer = async () => {
    arrayReads += 1;
    return Uint8Array.of(1, 2, 3).buffer;
  };
  assertInputError(await captureError(oversizedSetup.adapter.loadFile(file)), "unsupported-media", 0);
  assert.equal(arrayReads, 0);
  assert.equal(oversizedSetup.created.length, 0);

  for (const duration of [0, -1, NaN, Infinity]) {
    const video = new FakeVideo([validSpec()], { duration });
    const setup = makeAdapter(video);
    assertInputError(await captureError(setup.adapter.loadFile(makeFile())), "unsupported-media", 0);
    assert.equal(video.nativeFrames[0].closeCount, 1);
    assert.deepEqual(setup.revoked, ["blob:fake-1"]);
  }

  const narrow = new FakeVideo([validSpec()]);
  const narrowSetup = makeAdapter(narrow, { maxDimension: 1 });
  assertInputError(await captureError(narrowSetup.adapter.loadFile(makeFile())), "unsupported-media", 0);
  assert.equal(narrow.nativeFrames[0].closeCount, 1);
  assert.equal(narrowSetup.created.length, 1);
  assert.deepEqual(narrowSetup.revoked, ["blob:fake-1"]);
});

test("name normalization preserves scalar boundaries and enforces the UTF-8 cap", async () => {
  const replacement = String.fromCharCode(0xfffd);
  const accented = String.fromCharCode(0xe9);
  const cjk = String.fromCharCode(0x6c34);
  const pair = String.fromCharCode(0xd83d, 0xde00);
  const cases = [
    { name: "", expected: "local-video" },
    { name: String.fromCharCode(0xd800), expected: replacement },
    { name: String.fromCharCode(0xdc00), expected: replacement },
    { name: `A${accented}${cjk}${pair}`, expected: `A${accented}${cjk}${pair}` },
    { name: `${"a".repeat(254)}${accented}b`, expected: `${"a".repeat(254)}${accented}` },
    { name: `${"a".repeat(253)}${String.fromCharCode(0xd800)}`, expected: `${"a".repeat(253)}${replacement}` },
    { name: `${"a".repeat(254)}${String.fromCharCode(0xd800)}`, expected: "a".repeat(254) },
  ];
  for (const item of cases) {
    const video = new FakeVideo([validSpec()]);
    const { adapter } = makeAdapter(video);
    const loaded = await adapter.loadFile(makeFile(item.name));
    assert.equal(loaded.name, item.expected);
    assert.ok(Buffer.byteLength(loaded.name, "utf8") <= 256);
    adapter.close();
  }
});

test("load records metadata, MIME fallback, replacement cleanup, and failed-load retention", async () => {
  const first = new FakeVideo([validSpec()], { duration: 0.163456 });
  const second = new FakeVideo([validSpec({ rotationDegrees: 90, displayWidth: 1, displayHeight: 2 })]);
  const failed = new FakeVideo([validSpec()]);
  failed.metadataHandler = () => {
    failed.error = { code: 4 };
    return Promise.reject(new Error("Unsupported metadata"));
  };
  const { adapter, created, revoked } = makeAdapter([first, second, failed]);
  const loaded = await adapter.loadFile(makeFile("clip.mp4", Uint8Array.of(1), ""));
  assert.deepEqual(loaded, {
    kind: "recorded-video",
    name: "clip.mp4",
    durationMicroseconds: "163456",
    sourceDimensions: { width: 2, height: 1 },
    displayDimensions: { width: 2, height: 1 },
    rotationDegrees: 0,
  });
  assert.equal(created[0].type, "video/mp4");
  assert.equal(adapter.currentUrl, "blob:fake-1");
  await adapter.loadFile(makeFile("next.mp4"));
  assert.equal(adapter.currentUrl, "blob:fake-2");
  assert.deepEqual(revoked, ["blob:fake-1"]);
  assert.equal(first.releaseCount, 1);
  assert.equal(second.releaseCount, 0);

  assertInputError(await captureError(adapter.loadFile(makeFile("bad.mp4"))), "unsupported-media", 0);
  assert.equal(adapter.currentUrl, "blob:fake-2");
  assert.deepEqual(revoked, ["blob:fake-1", "blob:fake-3"]);
  assert.equal(second.releaseCount, 0);
  assert.equal(failed.releaseCount, 1);
  adapter.close();
  adapter.close();
  assert.deepEqual(revoked, ["blob:fake-1", "blob:fake-3", "blob:fake-2"]);
  assert.equal(second.releaseCount, 1);
});

test("complete drains emit canonical pixels, ordering, timestamps, and exact cleanup", async () => {
  const timing = [
    [0, 40_000],
    [40_000, 50_000],
    [90_000, 33_456],
    [123_456, 40_000],
  ];
  const video = new FakeVideo(timing.map(([timestamp, duration]) => validSpec({ timestamp, duration })), {
    duration: 0.163456,
  });
  const { adapter, revoked } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const handles = [];
  const copies = [];
  const sequences = [];
  const timestamps = [];
  const nativeCloseCounts = [];
  const result = await adapter.readFrames("7", (frame) => {
    const native = video.nativeFrames.at(-1);
    nativeCloseCounts.push(native.closeCount);
    assert.equal(frame["pixelFormat"], "rgba8");
    assert.equal(frame.rowOrder, "top-to-bottom");
    assert.equal(frame.byteStride, frame.frame.width * 4);
    assert.deepEqual(frame.displayDimensions, { width: frame.frame.width, height: frame.frame.height });
    assert.deepEqual(frame.sourceDimensions, { width: 2, height: 1 });
    assert.deepEqual(frame.normalization, { alpha: "force-255", rotationDegrees: 0, scaling: "none" });
    assert.deepEqual(frame.camera, { status: "unavailable" });
    assert.equal(frame.pixels.closed, false);
    const first = frame.pixels.readPixels();
    const second = frame.pixels.readPixels();
    assert.notEqual(first.buffer, second.buffer);
    assert.equal(first.byteLength, frame.frame.width * frame.frame.height * 4);
    for (let index = 3; index < first.length; index += 4) assert.equal(first[index], 255);
    first[0] = 99;
    assert.equal(second[0], 10);
    handles.push(frame.pixels);
    copies.push(second);
    sequences.push(frame.frame.frameId.sourceSequence);
    timestamps.push(frame.frame.timestampMicroseconds);
    assert.equal(frame.frame.frameId.sourceId, "7");
    return "continue";
  });
  assert.deepEqual(result, { status: "complete", decodedFrames: 4 });
  assert.deepEqual(sequences, ["1", "2", "3", "4"]);
  assert.deepEqual(timestamps, ["0", "40000", "90000", "123456"]);
  assert.deepEqual(nativeCloseCounts, [1, 1, 1, 1]);
  assert.ok(handles.every((handle) => handle.closed));
  assert.equal(video.nativeFrames.length, 5);
  assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
  assert.ok(copies.every((pixels) => pixels[0] === 10 && pixels[3] === 255));
  assert.deepEqual(revoked, []);
  adapter.close();
});

test("consumer stop counts repeated and decreasing timestamps in source order", async () => {
  const timestamps = [0, 40_000, 40_000, -100];
  const video = new FakeVideo(timestamps.map((timestamp) => validSpec({ timestamp })), { duration: 1 });
  const { adapter, revoked } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const sequences = [];
  const observed = [];
  const handles = [];
  const result = await adapter.readFrames("1", (frame) => {
    sequences.push(frame.frame.frameId.sourceSequence);
    observed.push(frame.frame.timestampMicroseconds);
    handles.push(frame.pixels);
    return sequences.length === 4 ? "stop" : "continue";
  });
  assert.deepEqual(result, { status: "incomplete", decodedFrames: 4, reason: "consumer-stop" });
  assert.deepEqual(sequences, ["1", "2", "3", "4"]);
  assert.deepEqual(observed, ["0", "40000", "40000", "-100"]);
  assert.ok(handles.every((handle) => handle.closed));
  assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
  assert.deepEqual(revoked, []);
  adapter.close();
});

test("timestamp validation accepts negative zero and rejects invalid numbers", async () => {
  for (const timestamp of [NaN, Infinity, 1.5, Number.MAX_SAFE_INTEGER + 2]) {
    const video = new FakeVideo([validSpec({ timestamp })], { metadataSpec: validSpec(), duration: 1 });
    const { adapter, revoked } = makeAdapter(video);
    await adapter.loadFile(makeFile());
    assertInputError(
      await captureError(adapter.readFrames("1", () => "continue")),
      "invalid-timestamp",
      0,
    );
    assert.equal(video.nativeFrames.at(-1).closeCount, 1);
    assert.deepEqual(revoked, []);
    adapter.close();
  }

  const negativeZero = new FakeVideo([validSpec({ timestamp: -0 })], {
    metadataSpec: validSpec(),
    duration: 0.04,
  });
  const setup = makeAdapter(negativeZero);
  await setup.adapter.loadFile(makeFile());
  let observed;
  const result = await setup.adapter.readFrames("1", (frame) => {
    observed = frame.frame.timestampMicroseconds;
    return "continue";
  });
  assert.equal(observed, "0");
  assert.deepEqual(result, { status: "complete", decodedFrames: 1 });
  setup.adapter.close();
});

test("invalid data after a valid frame reports the successful-consume count", async () => {
  const video = new FakeVideo([
    validSpec(),
    validSpec({ timestamp: 40_000 }),
    validSpec({ timestamp: NaN }),
  ], { metadataSpec: validSpec(), duration: 1 });
  const { adapter } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  let consumed = 0;
  const error = await captureError(adapter.readFrames("1", () => {
    consumed += 1;
    return "continue";
  }));
  assertInputError(error, "invalid-timestamp", 2);
  assert.equal(consumed, 2);
  assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
  adapter.close();
});

test("partial media failure preserves earlier evidence and reports one decoded frame", async () => {
  const video = new FakeVideo([validSpec(), validSpec({ timestamp: 40_000 })], {
    metadataSpec: validSpec(),
    duration: 1,
    failCaptureAt: 2,
  });
  const { adapter, revoked } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const evidence = [];
  const handles = [];
  const error = await captureError(adapter.readFrames("1", (frame) => {
    evidence.push(frame.frame);
    handles.push(frame.pixels);
    return "continue";
  }));
  assertInputError(error, "decode-failed", 1);
  assert.equal(evidence.length, 1);
  assert.equal(evidence[0].frameId.sourceSequence, "1");
  assert.ok(handles.every((handle) => handle.closed));
  assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
  assert.deepEqual(revoked, []);
  adapter.close();
});

test("any media error during a drain maps to decode-failed", async () => {
  const video = new FakeVideo([validSpec()], {
    metadataSpec: validSpec(),
    failCaptureAt: 1,
    failureCode: 4,
  });
  const { adapter } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  assertInputError(
    await captureError(adapter.readFrames("1", () => "continue")),
    "decode-failed",
    0,
  );
  adapter.close();
});

test("consumer throw, early handle close, and extraction failure clean every path", async () => {
  const thrownVideo = new FakeVideo([validSpec()]);
  const thrownSetup = makeAdapter(thrownVideo);
  await thrownSetup.adapter.loadFile(makeFile());
  const expected = new Error("Consumer failed");
  let thrownHandle;
  const thrown = await captureError(thrownSetup.adapter.readFrames("1", (frame) => {
    thrownHandle = frame.pixels;
    assert.equal(thrownVideo.nativeFrames.at(-1).closeCount, 1);
    throw expected;
  }));
  assert.equal(thrown, expected);
  assert.equal(thrownHandle.closed, true);
  assert.equal(thrownVideo.nativeFrames.at(-1).closeCount, 1);
  assert.deepEqual(thrownSetup.revoked, []);
  thrownSetup.adapter.close();

  const earlyVideo = new FakeVideo([validSpec()], { duration: 0.04 });
  const earlySetup = makeAdapter(earlyVideo);
  await earlySetup.adapter.loadFile(makeFile());
  let retainedCopy;
  const earlyResult = await earlySetup.adapter.readFrames("1", (frame) => {
    retainedCopy = frame.pixels.readPixels();
    frame.pixels.close();
    frame.pixels.close();
    assert.equal(frame.pixels.closed, true);
    return "continue";
  });
  assert.deepEqual(earlyResult, { status: "complete", decodedFrames: 1 });
  assert.equal(retainedCopy[3], 255);
  assert.deepEqual(earlySetup.revoked, []);
  earlySetup.adapter.close();

  const extractVideo = new FakeVideo([validSpec({ extractError: new Error("Pixel read failed") })], {
    metadataSpec: validSpec(),
  });
  const extractSetup = makeAdapter(extractVideo);
  await extractSetup.adapter.loadFile(makeFile());
  assertInputError(
    await captureError(extractSetup.adapter.readFrames("1", () => "continue")),
    "decode-failed",
    0,
  );
  assert.equal(extractVideo.nativeFrames.at(-1).closeCount, 1);
  assert.deepEqual(extractSetup.revoked, []);
  extractSetup.adapter.close();
});

test("pixel handles return independent copies and reject reads after idempotent close", () => {
  const handle = new CanonicalPixelHandle(Uint8Array.of(1, 2, 3, 4));
  const first = handle.readPixels();
  first[0] = 9;
  assert.deepEqual([...handle.readPixels()], [1, 2, 3, 4]);
  handle.close();
  handle.close();
  assert.equal(handle.closed, true);
  assert.deepEqual([...first], [9, 2, 3, 4]);
  assertInputError(captureSync(() => handle.readPixels()), "pixel-handle-closed", 0);
});

function captureSync(operation) {
  try {
    operation();
  } catch (error) {
    return error;
  }
  assert.fail("The operation should throw");
}

test("dimension mismatches, pixel lengths, and read-time caps reject with cleanup", async () => {
  const mismatch = new FakeVideo([validSpec({ displayWidth: 3 })], { metadataSpec: validSpec() });
  const mismatchSetup = makeAdapter(mismatch);
  await mismatchSetup.adapter.loadFile(makeFile());
  assertInputError(
    await captureError(mismatchSetup.adapter.readFrames("1", () => "continue")),
    "decode-failed",
    0,
  );
  assert.equal(mismatch.nativeFrames.at(-1).closeCount, 1);
  mismatchSetup.adapter.close();

  const shortPixels = new FakeVideo([validSpec({ pixels: new Uint8Array(3) })], { metadataSpec: validSpec() });
  const shortSetup = makeAdapter(shortPixels);
  await shortSetup.adapter.loadFile(makeFile());
  assertInputError(
    await captureError(shortSetup.adapter.readFrames("1", () => "continue")),
    "decode-failed",
    0,
  );
  assert.equal(shortPixels.nativeFrames.at(-1).closeCount, 1);
  shortSetup.adapter.close();

  const capped = new FakeVideo([validSpec({ width: 2 })], {
    metadataSpec: validSpec({ width: 1 }),
  });
  const cappedSetup = makeAdapter(capped, { maxDimension: 1 });
  await cappedSetup.adapter.loadFile(makeFile());
  assertInputError(
    await captureError(cappedSetup.adapter.readFrames("1", () => "continue")),
    "unsupported-media",
    0,
  );
  assert.equal(capped.nativeFrames.at(-1).closeCount, 1);
  cappedSetup.adapter.close();
});

test("non-advancing scripted stream hits 32-frame stall guard with strictly increasing targets", async () => {
  const video = new FakeVideo([validSpec()], { duration: 1 });
  const { adapter } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const handles = [];
  const closes = [];
  const sequences = [];
  const originalClose = CanonicalPixelHandle.prototype.close;
  CanonicalPixelHandle.prototype.close = function () {
    closes.push(this);
    return originalClose.call(this);
  };
  let error;
  try {
    error = await captureError(adapter.readFrames("1", (frame) => {
      sequences.push(frame.frame.frameId.sourceSequence);
      handles.push(frame.pixels);
      return "continue";
    }));
  } finally {
    CanonicalPixelHandle.prototype.close = originalClose;
  }
  assertInputError(error, "decode-failed", 32);
  assert.equal(sequences.length, 32);
  assert.equal(sequences[0], "1");
  assert.equal(sequences.at(-1), "32");
  assert.ok(handles.every((handle) => handle.closed));
  assert.equal(closes.length, 33);
  assert.ok(closes.every((handle) => handle.closed));
  assert.equal(video.nativeFrames.length, 34);
  assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
  assert.deepEqual(video.seekTargets.slice(0, 2), [0.000001, 0.000001]);
  const readTargets = video.seekTargets.slice(1);
  assert.ok(readTargets.every((target, index) => index === 0 || target > readTargets[index - 1]));
  adapter.close();
});

test("frame duration hints on the metadata frame never reject loadFile", async () => {
  for (const duration of [null, 0, -1, 1.5, Infinity, NaN]) {
    const video = new FakeVideo([validSpec()], {
      metadataSpec: validSpec({ duration }),
      duration: 0.04,
    });
    const { adapter, revoked } = makeAdapter(video);
    const loaded = await adapter.loadFile(makeFile());
    assert.equal(loaded.durationMicroseconds, "40000");
    assert.deepEqual(
      await adapter.readFrames("1", () => "continue"),
      { status: "complete", decodedFrames: 1 },
    );
    assert.ok(video.nativeFrames.every((frame) => frame.closeCount === 1));
    assert.deepEqual(revoked, []);
    adapter.close();
    assert.deepEqual(revoked, ["blob:fake-1"]);
  }
});

test("readFrames tolerates null and zero duration hints on advancing time-seek frames", async () => {
  const intervals = [
    { startUs: 0, endUs: 40_000, duration: 0 },
    { startUs: 40_000, endUs: 80_000, duration: null },
    { startUs: 80_000, endUs: 121_000, duration: 40_000 },
  ];
  let currentTime = 0;
  const nativeFrames = [];
  const seekTargets = [];
  const video = {
    timeSeek: true,
    readyState: 4,
    duration: 0.121,
    error: null,
    get currentTime() { return currentTime; },
    set currentTime(value) { currentTime = value; },
    waitLoadedMetadata: () => Promise.resolve(),
    waitLoadedData: () => Promise.resolve(),
    seek: (target) => {
      seekTargets.push(target);
      currentTime = target;
      return Promise.resolve();
    },
    captureFrame: () => {
      const targetUs = Math.round(currentTime * 1_000_000);
      const interval = [...intervals].reverse().find((item) => targetUs >= item.startUs) ?? intervals[0];
      const frame = new FakeNativeFrame({
        timestamp: interval.startUs,
        duration: interval.duration,
        width: 2,
        height: 1,
      });
      nativeFrames.push(frame);
      return frame;
    },
    release() {},
  };
  const { adapter } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const timestamps = [];
  const sequences = [];
  const handles = [];
  const drain = await adapter.readFrames("1", (frame) => {
    timestamps.push(frame.frame.timestampMicroseconds);
    sequences.push(frame.frame.frameId.sourceSequence);
    handles.push(frame.pixels);
    return "continue";
  });
  assert.deepEqual(drain, { status: "complete", decodedFrames: 3 });
  assert.deepEqual(timestamps, ["0", "40000", "80000"]);
  assert.deepEqual(sequences, ["1", "2", "3"]);
  assert.ok(nativeFrames.length > 3);
  assert.ok(nativeFrames.slice(1).some((frame) => frame.extractCount === 0));
  assert.ok(nativeFrames.every((frame) => frame.closeCount === 1));
  assert.ok(handles.every((handle) => handle.closed));
  assert.deepEqual(seekTargets.slice(0, 2), [INITIAL_SEEK, INITIAL_SEEK]);
  const readTargets = seekTargets.slice(2);
  assert.ok(readTargets.every((target, index) => index === 0 || target > readTargets[index - 1]));
  adapter.close();
});

test("time-seek drain handles a negative first timestamp and null durations", async () => {
  const intervals = [
    { startUs: -100, endUs: 40_000, duration: null },
    { startUs: 40_000, endUs: 80_000, duration: null },
  ];
  let currentTime = 0;
  const nativeFrames = [];
  const seekTargets = [];
  const video = {
    timeSeek: true,
    readyState: 4,
    duration: 0.08,
    error: null,
    get currentTime() { return currentTime; },
    set currentTime(value) { currentTime = value; },
    waitLoadedMetadata: () => Promise.resolve(),
    waitLoadedData: () => Promise.resolve(),
    seek: (target) => {
      seekTargets.push(target);
      currentTime = target;
      return Promise.resolve();
    },
    captureFrame: () => {
      const targetUs = Math.round(currentTime * 1_000_000);
      const interval = [...intervals].reverse().find((item) => targetUs >= item.startUs) ?? intervals[0];
      const frame = new FakeNativeFrame({
        timestamp: interval.startUs,
        duration: interval.duration,
        width: 2,
        height: 1,
      });
      nativeFrames.push(frame);
      return frame;
    },
    release() {},
  };
  const { adapter } = makeAdapter(video);
  const loaded = await adapter.loadFile(makeFile());
  assert.equal(loaded.durationMicroseconds, "80000");
  const timestamps = [];
  const sequences = [];
  const drain = await adapter.readFrames("1", (frame) => {
    timestamps.push(frame.frame.timestampMicroseconds);
    sequences.push(frame.frame.frameId.sourceSequence);
    return "continue";
  });
  assert.deepEqual(drain, { status: "complete", decodedFrames: 2 });
  assert.deepEqual(timestamps, ["-100", "40000"]);
  assert.deepEqual(sequences, ["1", "2"]);
  assert.ok(nativeFrames.every((frame) => frame.closeCount === 1));
  assert.deepEqual(seekTargets.slice(0, 2), [INITIAL_SEEK, INITIAL_SEEK]);
  const readTargets = seekTargets.slice(2);
  assert.ok(readTargets.every((target, index) => index === 0 || target > readTargets[index - 1]));
  adapter.close();
});

test("single-use readFrames rejects repeat drains and resets on loadFile", async () => {
  const specs = [
    validSpec(),
    validSpec({ timestamp: 40_000 }),
    validSpec({ timestamp: 90_000 }),
    validSpec({ timestamp: 123_456 }),
  ];
  const first = new FakeVideo(specs, { duration: 0.163456 });
  const second = new FakeVideo(specs, { duration: 0.163456 });
  const failed = new FakeVideo([validSpec(), validSpec({ timestamp: 40_000 })], {
    metadataSpec: validSpec(),
    duration: 1,
    failCaptureAt: 2,
  });
  const afterFail = new FakeVideo([validSpec()], { duration: 0.04 });
  const { adapter } = makeAdapter([first, second, failed, afterFail]);
  let repeatCalls = 0;
  const repeatConsume = () => {
    repeatCalls += 1;
    return "continue";
  };

  await adapter.loadFile(makeFile("one.mp4"));
  const firstSequences = [];
  const firstResult = await adapter.readFrames("1", (frame) => {
    firstSequences.push(frame.frame.frameId.sourceSequence);
    return firstSequences.length === 2 ? "stop" : "continue";
  });
  assert.deepEqual(firstResult, { status: "incomplete", decodedFrames: 2, reason: "consumer-stop" });
  assert.deepEqual(firstSequences, ["1", "2"]);
  const capturesBeforeRepeat = first.captureCount;
  const seeksBeforeRepeat = first.seekTargets.length;
  assertInputError(await captureError(adapter.readFrames("1", repeatConsume)), "already-read", 0);
  assertInputError(await captureError(adapter.readFrames("2", repeatConsume)), "already-read", 0);
  assert.equal(repeatCalls, 0);
  assert.equal(first.captureCount, capturesBeforeRepeat);
  assert.equal(first.seekTargets.length, seeksBeforeRepeat);

  await adapter.loadFile(makeFile("two.mp4"));
  const secondSequences = [];
  const secondResult = await adapter.readFrames("2", (frame) => {
    secondSequences.push(frame.frame.frameId.sourceSequence);
    return "continue";
  });
  assert.deepEqual(secondResult, { status: "complete", decodedFrames: 4 });
  assert.deepEqual(secondSequences, ["1", "2", "3", "4"]);
  assertInputError(await captureError(adapter.readFrames("2", repeatConsume)), "already-read", 0);

  await adapter.loadFile(makeFile("three.mp4"));
  assertInputError(await captureError(adapter.readFrames("3", () => "continue")), "decode-failed", 1);
  assertInputError(await captureError(adapter.readFrames("3", repeatConsume)), "already-read", 0);

  await adapter.loadFile(makeFile("four.mp4"));
  const finalSequences = [];
  assert.deepEqual(
    await adapter.readFrames("4", (frame) => {
      finalSequences.push(frame.frame.frameId.sourceSequence);
      return "continue";
    }),
    { status: "complete", decodedFrames: 1 },
  );
  assert.deepEqual(finalSequences, ["1"]);
  assert.equal(repeatCalls, 0);
  adapter.close();
});

test("media duration rounds to the nearest microsecond with ties toward positive infinity", async () => {
  for (const [duration, expected] of [[0.0000014, "1"], [0.0000015, "2"]]) {
    const video = new FakeVideo([validSpec()], { duration });
    const { adapter } = makeAdapter(video);
    const loaded = await adapter.loadFile(makeFile());
    assert.equal(loaded.durationMicroseconds, expected);
    adapter.close();
  }
});

test("synchronous seek currentTime setter failure produces no unhandled rejection", async () => {
  const unhandled = [];
  const onUnhandled = (reason) => {
    unhandled.push(String(reason?.message ?? reason));
  };
  process.on("unhandledRejection", onUnhandled);
  const hadDocument = Object.hasOwn(globalThis, "document");
  const originalDocument = globalThis.document;
  const fakeElement = {
    muted: false,
    playsInline: false,
    preload: "",
    src: "",
    readyState: 4,
    error: null,
    listeners: new Map(),
    addEventListener(type, listener) { this.listeners.set(type, listener); },
    removeEventListener(type) { this.listeners.delete(type); },
    pause() {},
    removeAttribute() {},
    load() {},
  };
  Object.defineProperty(fakeElement, "currentTime", {
    get() { return 0; },
    set() { throw new Error("synthetic setter failure"); },
    configurable: true,
  });
  globalThis.document = { createElement: () => fakeElement };
  try {
    const adapter = new VideoInput({ timeoutMs: 1000 });
    const error = await captureError(adapter.loadFile(makeFile()));
    adapter.close();
    await new Promise((resolve) => setTimeout(resolve, 30));
    assertInputError(error, "unsupported-media", 0);
    assert.deepEqual(unhandled, []);
    assert.equal(adapter.currentUrl, null);
  } finally {
    if (hadDocument) globalThis.document = originalDocument;
    else delete globalThis.document;
    process.removeListener("unhandledRejection", onUnhandled);
  }
});

test("busy and closed errors are explicit and close wakes a pending load", async () => {
  const video = new FakeVideo([validSpec()]);
  const metadata = deferred();
  video.metadataHandler = () => metadata.promise;
  const { adapter, created, revoked } = makeAdapter(video);
  const loading = adapter.loadFile(makeFile());
  await waitUntil(() => created.length === 1);
  assertInputError(await captureError(adapter.loadFile(makeFile())), "busy", 0);
  assertInputError(await captureError(adapter.readFrames("1", () => "continue")), "busy", 0);
  adapter.close();
  assertInputError(await captureError(within(loading)), "closed", 0);
  assert.deepEqual(revoked, ["blob:fake-1"]);
  assert.equal(video.releaseCount, 1);
  assertInputError(await captureError(adapter.loadFile(makeFile())), "closed", 0);
  assertInputError(await captureError(adapter.readFrames("1", () => "continue")), "closed", 0);
  adapter.close();
  assert.deepEqual(revoked, ["blob:fake-1"]);
  assert.equal(video.releaseCount, 1);
});

test("close during a pending seek returns adapter-closed promptly", async () => {
  const video = new FakeVideo([validSpec()], { duration: 1 });
  const { adapter, revoked } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const started = deferred();
  const pending = deferred();
  video.seekHandler = () => {
    started.resolve();
    return pending.promise;
  };
  const draining = adapter.readFrames("1", () => "continue");
  await started.promise;
  adapter.close();
  const result = await within(draining);
  assert.deepEqual(result, { status: "incomplete", decodedFrames: 0, reason: "adapter-closed" });
  assert.deepEqual(revoked, ["blob:fake-1"]);
  assert.equal(video.releaseCount, 1);
  assert.equal(adapter.currentUrl, null);
  adapter.close();
  assert.deepEqual(revoked, ["blob:fake-1"]);
});

test("close during a pending consume waits for the consumer and then returns", async () => {
  const video = new FakeVideo([validSpec()], { duration: 1 });
  const { adapter, revoked } = makeAdapter(video);
  await adapter.loadFile(makeFile());
  const started = deferred();
  const pending = deferred();
  let handle;
  let settled = false;
  const draining = adapter.readFrames("1", (frame) => {
    handle = frame.pixels;
    started.resolve();
    return pending.promise;
  }).then((result) => {
    settled = true;
    return result;
  });
  await started.promise;
  assertInputError(await captureError(adapter.readFrames("1", () => "continue")), "busy", 0);
  adapter.close();
  await flush();
  assert.equal(settled, false);
  pending.resolve("continue");
  const result = await within(draining);
  assert.deepEqual(result, { status: "incomplete", decodedFrames: 1, reason: "adapter-closed" });
  assert.equal(handle.closed, true);
  assert.equal(video.nativeFrames.at(-1).closeCount, 1);
  assert.deepEqual(revoked, ["blob:fake-1"]);
});

test("metadata and seek timeouts are finite and map to their phase errors", async () => {
  const metadataVideo = new FakeVideo([validSpec()]);
  metadataVideo.metadataHandler = () => new Promise(() => {});
  const metadataSetup = makeAdapter(metadataVideo, { timeoutMs: 10 });
  assertInputError(
    await within(captureError(metadataSetup.adapter.loadFile(makeFile()))),
    "unsupported-media",
    0,
  );
  assert.deepEqual(metadataSetup.revoked, ["blob:fake-1"]);
  assert.equal(metadataVideo.releaseCount, 1);

  const seekVideo = new FakeVideo([validSpec()], { duration: 1 });
  const seekSetup = makeAdapter(seekVideo, { timeoutMs: 10 });
  await seekSetup.adapter.loadFile(makeFile());
  seekVideo.seekHandler = () => new Promise(() => {});
  assertInputError(
    await within(captureError(seekSetup.adapter.readFrames("1", () => "continue"))),
    "decode-failed",
    0,
  );
  assert.deepEqual(seekSetup.revoked, []);
  seekSetup.adapter.close();
  assert.deepEqual(seekSetup.revoked, ["blob:fake-1"]);
});

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { inspectMp4, Mp4MetadataError } from "../../scripts/lib/mp4-metadata.mjs";
import { validateInputPathPolicy } from "../../scripts/lib/path-policy.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const MATRICES = {
  0: [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824],
  90: [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824],
  180: [-65536, 0, 0, 0, -65536, 0, 0, 0, 1073741824],
  270: [0, -65536, 0, 65536, 0, 0, 0, 0, 1073741824],
};

function concat(...parts) {
  const length = parts.reduce((total, part) => total + part.length, 0);
  const result = new Uint8Array(length);
  let offset = 0;
  for (const part of parts) {
    result.set(part, offset);
    offset += part.length;
  }
  return result;
}

function ascii(text) {
  return Uint8Array.from(Array.from(text, (character) => character.charCodeAt(0)));
}

function u16(value) {
  const bytes = new Uint8Array(2);
  new DataView(bytes.buffer).setUint16(0, value);
  return bytes;
}

function u32(value) {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value);
  return bytes;
}

function u64(value) {
  const bytes = new Uint8Array(8);
  new DataView(bytes.buffer).setBigUint64(0, BigInt(value));
  return bytes;
}

function i32(value) {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setInt32(0, value);
  return bytes;
}

function box(type, payload, mode = "normal") {
  if (mode === "large") {
    return concat(u32(1), ascii(type), u64(payload.length + 16), payload);
  }
  if (mode === "zero") {
    return concat(u32(0), ascii(type), payload);
  }
  return concat(u32(payload.length + 8), ascii(type), payload);
}

function full(version, flags, body) {
  return concat(Uint8Array.of(version), u32(flags).subarray(1), body);
}

function container(type, ...children) {
  return box(type, concat(...children));
}

function matrixBytes(matrix) {
  return concat(...matrix.map(i32));
}

function makeMvhd(version) {
  if (version === 1) {
    return box("mvhd", full(1, 0, concat(
      u64(0), u64(0), u32(10000), u64(359521), u32(65536), u16(256), u16(0),
      u32(0), u32(0), matrixBytes(MATRICES[0]), new Uint8Array(24), u32(3),
    )));
  }
  return box("mvhd", full(0, 0, concat(
    u32(0), u32(0), u32(10000), u32(359521), u32(65536), u16(256), u16(0),
    u32(0), u32(0), matrixBytes(MATRICES[0]), new Uint8Array(24), u32(3),
  )));
}

function makeMdhd(version, timescale, ticks) {
  if (version === 1) {
    return box("mdhd", full(1, 0, concat(
      u64(0), u64(0), u32(timescale), u64(ticks), u16(0x55c4), u16(0),
    )));
  }
  return box("mdhd", full(0, 0, concat(
    u32(0), u32(0), u32(timescale), u32(ticks), u16(0x55c4), u16(0),
  )));
}

function makeTkhd(version, trackId, matrix, width, height) {
  const dimensions = concat(u32(width * 65536), u32(height * 65536));
  if (version === 1) {
    return box("tkhd", full(1, 3, concat(
      u64(0), u64(0), u32(trackId), u32(0), u64(359521), u32(0), u32(0),
      new Uint8Array(8), matrixBytes(matrix), dimensions,
    )));
  }
  return box("tkhd", full(0, 3, concat(
    u32(0), u32(0), u32(trackId), u32(0), u32(359521), u32(0), u32(0),
    new Uint8Array(8), matrixBytes(matrix), dimensions,
  )));
}

function makeStsd(handler, codec, width, height) {
  const video = handler === "vide";
  const payload = new Uint8Array(video ? 78 : 4);
  if (video) {
    payload.set(u16(1), 6);
    payload.set(u16(width), 24);
    payload.set(u16(height), 26);
    payload.set(u16(1), 40);
    payload.set(u16(24), 74);
    payload.set(u16(0xffff), 76);
  }
  const entry = box(codec, payload);
  return box("stsd", full(0, 0, concat(u32(1), entry)));
}

function makeTrack({ version, trackId, handler, matrix, width, height, codec, timescale, ticks }) {
  const tkhd = makeTkhd(version, trackId, matrix, width, height);
  const mdhd = makeMdhd(version, timescale, ticks);
  const hdlr = box("hdlr", full(0, 0, concat(u32(0), ascii(handler))));
  const stsd = makeStsd(handler, codec, width, height);
  const minf = container("minf", container("stbl", stsd));
  return container("trak", tkhd, container("mdia", mdhd, hdlr, minf));
}

function makeFtyp() {
  return box("ftyp", concat(ascii("isom"), u32(131072), ascii("isom"), ascii("iso2"), ascii("mp41")));
}

function makeMovie({ rotation = 0, version = 0, mode = "normal", omitMvhd = false, audioOnly = false } = {}) {
  const tracks = [
    makeTrack({
      version,
      trackId: 1,
      handler: "soun",
      matrix: MATRICES[0],
      width: 0,
      height: 0,
      codec: "mp4a",
      timescale: 48000,
      ticks: 1724711,
    }),
  ];
  if (!audioOnly) {
    tracks.push(makeTrack({
      version,
      trackId: 2,
      handler: "vide",
      matrix: MATRICES[rotation],
      width: 64,
      height: 48,
      codec: "hvc1",
      timescale: 90000,
      ticks: 3235693,
    }));
  }
  const moov = box("moov", concat(
    ...(omitMvhd ? [] : [makeMvhd(version)]),
    ...tracks,
  ), mode);
  return concat(makeFtyp(), moov);
}

function readerFor(bytes) {
  return {
    byteLength: bytes.length,
    readSlice(offset, length) {
      return bytes.slice(offset, offset + length);
    },
  };
}

function findAscii(bytes, text, start = 0) {
  const needle = ascii(text);
  for (let index = start; index <= bytes.length - needle.length; index += 1) {
    if (needle.every((value, offset) => bytes[index + offset] === value)) return index;
  }
  return -1;
}

function boxOffsets(bytes, type) {
  const offsets = [];
  let index = findAscii(bytes, type);
  while (index >= 0) {
    offsets.push(index - 4);
    index = findAscii(bytes, type, index + 4);
  }
  return offsets;
}

function patchU32(bytes, boxStart, payloadOffset, value) {
  new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).setUint32(boxStart + 8 + payloadOffset, value);
}

function patchU16(bytes, boxStart, payloadOffset, value) {
  new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).setUint16(boxStart + 8 + payloadOffset, value);
}

function patchI32(bytes, boxStart, payloadOffset, value) {
  new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).setInt32(boxStart + 8 + payloadOffset, value);
}

function expectCode(bytes, code) {
  assert.throws(
    () => inspectMp4(readerFor(bytes)),
    (error) => error instanceof Mp4MetadataError && error.code === code,
  );
}

function boxView(bytes) {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}

function directChildren(bytes) {
  const children = [];
  let offset = 0;
  while (offset < bytes.length) {
    assert.ok(offset + 8 <= bytes.length);
    const size = boxView(bytes).getUint32(offset);
    assert.ok(size >= 8 && offset + size <= bytes.length);
    children.push({ start: offset, size });
    offset += size;
  }
  return children;
}

function replaceChildBox(bytes, targetStart, replacement) {
  const children = directChildren(bytes.subarray(8));
  let replaced = false;
  const updated = children.map((child) => {
    const start = child.start + 8;
    const end = start + child.size;
    if (start === targetStart) {
      replaced = true;
      return replacement;
    }
    if (targetStart > start && targetStart < end) {
      replaced = true;
      return replaceChildBox(bytes.slice(start, end), targetStart - start, replacement);
    }
    return bytes.slice(start, end);
  });
  assert.equal(replaced, true);
  const type = String.fromCharCode(...bytes.subarray(4, 8));
  return box(type, concat(...updated));
}

function replaceStsdInMovie(movie, trackStsdIndex, replacement) {
  const moovStart = boxOffsets(movie, "moov")[0];
  const moovEnd = moovStart + boxView(movie).getUint32(moovStart);
  const stsdStart = boxOffsets(movie, "stsd")[trackStsdIndex];
  const moov = replaceChildBox(
    movie.slice(moovStart, moovEnd),
    stsdStart - moovStart,
    replacement,
  );
  return concat(movie.slice(0, moovStart), moov, movie.slice(moovEnd));
}

test("canonical rotations determine display dimensions and track metadata", () => {
  for (const rotation of [0, 90, 180, 270]) {
    const result = inspectMp4(readerFor(makeMovie({ rotation })));
    const swapped = rotation === 90 || rotation === 270;
    assert.deepEqual(result.dimensions, {
      codedWidth: 64,
      codedHeight: 48,
      displayWidth: swapped ? 48 : 64,
      displayHeight: swapped ? 64 : 48,
      rotationDegrees: rotation,
    });
    assert.equal(result.mediaFormat.container, "mp4");
    assert.equal(result.mediaFormat.majorBrand, "isom");
    assert.equal(result.mediaFormat.minorVersion, 131072);
    assert.deepEqual(result.mediaFormat.compatibleBrands, ["isom", "iso2", "mp41"]);
    assert.equal(result.mediaFormat.videoCodec, "hvc1");
    assert.equal(result.mediaFormat.audioCodec, "mp4a");
    assert.deepEqual(result.duration, {
      timescale: 10000,
      durationTicks: 359521,
      durationMicroseconds: "35952100",
    });
    assert.deepEqual(result.tracks.map((track) => track.trackId), [1, 2]);
    assert.equal(result.tracks[0].durationMicroseconds, "35931479");
    assert.equal(result.tracks[1].durationMicroseconds, "35952144");
    assert.equal(result.tracks[0].rotationDegrees, null);
    assert.equal(result.tracks[1].rotationDegrees, rotation);
  }
});

test("version 1 duration and track boxes use 64-bit fields", () => {
  const result = inspectMp4(readerFor(makeMovie({ rotation: 90, version: 1 })));
  assert.equal(result.duration.timescale, 10000);
  assert.equal(result.duration.durationTicks, 359521);
  assert.equal(result.duration.durationMicroseconds, "35952100");
  assert.deepEqual(result.tracks.map((track) => track.trackId), [1, 2]);
  assert.equal(result.dimensions.displayWidth, 48);
  assert.equal(result.dimensions.displayHeight, 64);
});

test("largesize and zero-size final boxes retain their parent bounds", () => {
  for (const mode of ["large", "zero"]) {
    const result = inspectMp4(readerFor(makeMovie({ rotation: 270, mode })));
    assert.equal(result.dimensions.rotationDegrees, 270);
    assert.equal(result.tracks.length, 2);
  }
});

test("malformed box sizes and truncated fields have stable errors", () => {
  const small = new Uint8Array(8);
  patchU32(small, 0, -8, 4);
  small.set(ascii("free"), 4);
  expectCode(small, "invalid-box-size");

  const outside = new Uint8Array(8);
  patchU32(outside, 0, -8, 100);
  outside.set(ascii("free"), 4);
  expectCode(outside, "box-out-of-bounds");

  const truncated = concat(makeFtyp(), container("moov", box("mvhd", new Uint8Array(4))));
  expectCode(truncated, "truncated-field");

  const shortReader = {
    byteLength: 8,
    readSlice(offset, length) {
      return new Uint8Array(Math.max(0, length - 1));
    },
  };
  assert.throws(
    () => inspectMp4(shortReader),
    (error) => error instanceof Mp4MetadataError && error.code === "truncated-slice",
  );
});

test("invalid timescales matrices dimensions and required tracks are rejected", () => {
  const movieTimescale = makeMovie();
  patchU32(movieTimescale, boxOffsets(movieTimescale, "mvhd")[0], 12, 0);
  expectCode(movieTimescale, "invalid-duration");

  const trackTimescale = makeMovie();
  patchU32(trackTimescale, boxOffsets(trackTimescale, "mdhd")[0], 12, 0);
  expectCode(trackTimescale, "invalid-timescale");

  const matrix = makeMovie();
  patchI32(matrix, boxOffsets(matrix, "tkhd")[1], 40, 1);
  expectCode(matrix, "invalid-matrix");

  for (const [payloadOffset, value] of [[76, 0], [80, 0]]) {
    const dimensions = makeMovie();
    patchU32(dimensions, boxOffsets(dimensions, "tkhd")[1], payloadOffset, value);
    expectCode(dimensions, "invalid-dimensions");
  }

  expectCode(makeMovie({ omitMvhd: true }), "missing-box");
  expectCode(makeMovie({ audioOnly: true }), "missing-video-track");

  const mismatch = makeMovie();
  patchU16(mismatch, boxOffsets(mismatch, "stsd")[1], 40, 32);
  expectCode(mismatch, "dimension-mismatch");
});

test("stsd sample entries enforce declared bounds and counts", () => {
  const baseline = makeMovie();
  const baselineStsdStart = boxOffsets(baseline, "stsd")[1];
  const baselineStsd = baseline.slice(
    baselineStsdStart,
    baselineStsdStart + boxView(baseline).getUint32(baselineStsdStart),
  );
  const rebuilt = replaceStsdInMovie(baseline, 1, baselineStsd);
  assert.deepEqual(inspectMp4(readerFor(rebuilt)), inspectMp4(readerFor(baseline)));

  for (const trackIndex of [0, 1]) {
    const movie = makeMovie();
    patchU32(movie, boxOffsets(movie, "stsd")[trackIndex], 8, 200);
    expectCode(movie, "box-out-of-bounds");
  }

  const secondEntry = makeMovie();
  const secondStsd = boxOffsets(secondEntry, "stsd")[1];
  patchU32(secondEntry, secondStsd, 4, 2);
  patchU32(secondEntry, secondStsd, 8, 36);
  patchU32(secondEntry, secondStsd, 44, 200);
  secondEntry.set(ascii("free"), secondStsd + 8 + 48);
  expectCode(secondEntry, "box-out-of-bounds");

  const emptyStsd = box("stsd", full(0, 0, u32(0)));
  const emptyAudio = replaceStsdInMovie(makeMovie(), 0, emptyStsd);
  const audioResult = inspectMp4(readerFor(emptyAudio));
  assert.equal(audioResult.mediaFormat.audioCodec, null);
  assert.equal(audioResult.tracks[0].codec, null);
  expectCode(replaceStsdInMovie(makeMovie(), 1, emptyStsd), "missing-codec");

  const trailingBase = makeMovie();
  const trailingStart = boxOffsets(trailingBase, "stsd")[1];
  const trailingSize = boxView(trailingBase).getUint32(trailingStart);
  const trailingStsd = box(
    "stsd",
    concat(
      trailingBase.slice(trailingStart + 8, trailingStart + trailingSize),
      new Uint8Array(4),
    ),
  );
  expectCode(replaceStsdInMovie(trailingBase, 1, trailingStsd), "truncated-box");

  const smallEntry = box("stsd", full(0, 0, concat(u32(1), u32(4), ascii("mp4a"))));
  expectCode(replaceStsdInMovie(makeMovie(), 0, smallEntry), "invalid-box-size");

  const entry35 = concat(u32(35), ascii("hvc1"), new Uint8Array(27));
  const stsd35 = box("stsd", full(0, 0, concat(u32(1), entry35)));
  expectCode(replaceStsdInMovie(makeMovie(), 1, stsd35), "truncated-field");

  const entry36 = new Uint8Array(36);
  entry36.set(u32(36), 0);
  entry36.set(ascii("hvc1"), 4);
  entry36.set(u16(64), 32);
  entry36.set(u16(48), 34);
  const stsd36 = box("stsd", full(0, 0, concat(u32(1), entry36)));
  const boundaryResult = inspectMp4(readerFor(replaceStsdInMovie(makeMovie(), 1, stsd36)));
  assert.equal(boundaryResult.mediaFormat.videoCodec, "hvc1");
});

test("input path policy separates missing files from asset and symlink violations", () => {
  const tempRoot = fs.mkdtempSync(path.join(repoRoot, "node_modules", ".path-policy-"));
  const links = [];
  try {
    const missing = path.join(tempRoot, "missing.mp4");
    assert.equal(validateInputPathPolicy(repoRoot, missing), null);

    const regular = path.join(tempRoot, "regular.mp4");
    fs.writeFileSync(regular, Uint8Array.of(0));
    assert.equal(validateInputPathPolicy(repoRoot, regular), null);

    const assetInput = path.join(repoRoot, "build", "wasm", "nonexistent-probe.mp4");
    assert.equal(fs.existsSync(assetInput), false);
    assert.match(validateInputPathPolicy(repoRoot, assetInput), /asset directory/);
    assert.equal(fs.existsSync(assetInput), false);

    const realDirectory = path.join(tempRoot, "real");
    fs.mkdirSync(realDirectory);
    const parentLink = path.join(tempRoot, "parent-link");
    fs.symlinkSync(realDirectory, parentLink, "dir");
    links.push(parentLink);
    assert.match(
      validateInputPathPolicy(repoRoot, path.join(parentLink, "probe.mp4")),
      /symlink/,
    );

    const assetLink = path.join(tempRoot, "asset-link.mp4");
    fs.symlinkSync(path.join(repoRoot, "app", "src", "main.ts"), assetLink, "file");
    links.push(assetLink);
    assert.match(validateInputPathPolicy(repoRoot, assetLink), /asset directory/);
  } finally {
    for (const link of links) fs.unlinkSync(link);
    fs.rmSync(tempRoot, { recursive: true, force: true });
  }
});

test("orphan track metadata reports missing box instead of type errors", () => {
  const orphans = [
    container("trak", makeTkhd(0, 2, MATRICES[0], 64, 48)),
    container("mdia", makeMdhd(0, 90000, 3235693)),
    container("mdia", box("hdlr", full(0, 0, concat(u32(0), ascii("vide"))))),
    container("stbl", makeStsd("vide", "hvc1", 64, 48)),
  ];
  for (const orphan of orphans) {
    const bytes = concat(makeFtyp(), container("moov", makeMvhd(0)), orphan);
    assert.throws(
      () => inspectMp4(readerFor(bytes)),
      (error) => error instanceof Mp4MetadataError && error.code === "missing-box",
    );
  }
});

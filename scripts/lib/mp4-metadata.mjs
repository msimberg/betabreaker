export class Mp4MetadataError extends Error {
  constructor(code, message) {
    super(message);
    this.name = "Mp4MetadataError";
    this.code = code;
  }
}

const CONTAINERS = new Set(["moov", "trak", "mdia", "minf", "stbl"]);
const MATRICES = [
  [0, [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824]],
  [90, [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824]],
  [180, [-65536, 0, 0, 0, -65536, 0, 0, 0, 1073741824]],
  [270, [0, -65536, 0, 65536, 0, 0, 0, 0, 1073741824]],
];
const MAX_SAFE_BIGINT = BigInt(Number.MAX_SAFE_INTEGER);

function fail(code, message) {
  throw new Mp4MetadataError(code, message);
}

function dataView(bytes) {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}

function ascii(bytes, offset, length = 4) {
  const value = bytes.subarray(offset, offset + length);
  if (value.length !== length || Array.from(value).some((byte) => byte < 32 || byte > 126)) {
    fail("invalid-ascii", "MP4 text field is not printable ASCII");
  }
  return String.fromCharCode(...value);
}

function duration(timescale, ticks, kind) {
  if (timescale === 0) {
    fail(kind === "mvhd" ? "invalid-duration" : "invalid-timescale", `${kind} timescale is zero`);
  }
  if (ticks > MAX_SAFE_BIGINT) {
    fail("invalid-duration", `${kind} duration exceeds the safe integer range`);
  }
  const durationTicks = Number(ticks);
  return {
    timescale,
    durationTicks,
    durationMicroseconds: ((ticks * 1_000_000n) / BigInt(timescale)).toString(),
  };
}

function parseDurationBox(bytes, kind) {
  if (bytes.length < 1) {
    fail("truncated-field", `${kind} has no version`);
  }
  const view = dataView(bytes);
  const version = view.getUint8(0);
  if (version === 0) {
    const required = kind === "mvhd" ? 100 : 24;
    if (bytes.length < required) {
      fail("truncated-field", `${kind} version 0 is truncated`);
    }
    return duration(view.getUint32(12), BigInt(view.getUint32(16)), kind);
  }
  if (version === 1) {
    const required = kind === "mvhd" ? 112 : 36;
    if (bytes.length < required) {
      fail("truncated-field", `${kind} version 1 is truncated`);
    }
    return duration(view.getUint32(20), view.getBigUint64(24), kind);
  }
  fail("unsupported-box-version", `${kind} version ${version} is unsupported`);
}

function parseTkhd(bytes) {
  if (bytes.length < 1) {
    fail("truncated-field", "tkhd has no version");
  }
  const view = dataView(bytes);
  const version = view.getUint8(0);
  let trackId;
  let matrixOffset;
  let widthOffset;
  let heightOffset;
  if (version === 0) {
    if (bytes.length < 84) fail("truncated-field", "tkhd version 0 is truncated");
    trackId = view.getUint32(12);
    matrixOffset = 40;
    widthOffset = 76;
    heightOffset = 80;
  } else if (version === 1) {
    if (bytes.length < 96) fail("truncated-field", "tkhd version 1 is truncated");
    trackId = view.getUint32(20);
    matrixOffset = 52;
    widthOffset = 88;
    heightOffset = 92;
  } else {
    fail("unsupported-box-version", `tkhd version ${version} is unsupported`);
  }
  const matrix = Array.from({ length: 9 }, (_, index) => view.getInt32(matrixOffset + index * 4));
  const widthFixed = BigInt(view.getUint32(widthOffset));
  const heightFixed = BigInt(view.getUint32(heightOffset));
  if (widthFixed % 65536n !== 0n || heightFixed % 65536n !== 0n) {
    fail("invalid-dimensions", "tkhd dimensions are not exact 16.16 pixel values");
  }
  return {
    trackId,
    matrix,
    width: Number(widthFixed / 65536n),
    height: Number(heightFixed / 65536n),
  };
}

function parseStsd(bytes) {
  if (bytes.length < 8) {
    fail("truncated-field", "stsd header is truncated");
  }
  const view = dataView(bytes);
  const entryCount = view.getUint32(4);
  let codec = null;
  let firstEntrySize = 0;
  let width = null;
  let height = null;
  let entryOffset = 8;
  for (let index = 0; index < entryCount; index += 1) {
    if (entryOffset + 8 > bytes.length) {
      fail("truncated-field", "stsd sample entry header is truncated");
    }
    const size = view.getUint32(entryOffset);
    if (size < 8) {
      fail("invalid-box-size", "stsd sample entry box size is too small");
    }
    const entryEnd = entryOffset + size;
    if (entryEnd > bytes.length) {
      fail("box-out-of-bounds", "stsd sample entry extends past stsd");
    }
    const format = ascii(bytes, entryOffset + 4);
    if (index === 0) {
      codec = format;
      firstEntrySize = size;
      if (size >= 36) {
        width = view.getUint16(entryOffset + 32);
        height = view.getUint16(entryOffset + 34);
      }
    }
    entryOffset = entryEnd;
  }
  if (entryOffset !== bytes.length) {
    fail("truncated-box", "stsd entries do not fill stsd");
  }
  return { codec, entrySize: firstEntrySize, width, height };
}

function parseFtyp(bytes) {
  if (bytes.length < 16 || bytes.length > 4096 || (bytes.length - 8) % 4 !== 0) {
    fail("invalid-ftyp", "ftyp payload has an invalid length");
  }
  const view = dataView(bytes);
  const compatibleBrands = [];
  for (let offset = 8; offset < bytes.length; offset += 4) {
    compatibleBrands.push(ascii(bytes, offset));
  }
  return {
    majorBrand: ascii(bytes, 0),
    minorVersion: view.getUint32(4),
    compatibleBrands,
  };
}

function rotationFor(matrix) {
  for (const [rotation, expected] of MATRICES) {
    if (matrix.length === expected.length && matrix.every((value, index) => value === expected[index])) {
      return rotation;
    }
  }
  fail("invalid-matrix", "video tkhd matrix is not canonical");
}

export function inspectMp4(reader) {
  if (!reader || !Number.isSafeInteger(reader.byteLength) || reader.byteLength < 0
    || typeof reader.readSlice !== "function") {
    fail("invalid-reader", "MP4 reader is invalid");
  }
  const byteLength = reader.byteLength;
  const readSlice = (offset, length) => {
    if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length)
      || offset < 0 || length < 0 || offset + length > byteLength) {
      fail("truncated-slice", "MP4 slice is outside the input");
    }
    const slice = reader.readSlice(offset, length);
    if (!(slice instanceof Uint8Array) || slice.byteLength !== length) {
      fail("truncated-slice", "MP4 reader returned a short slice");
    }
    return slice;
  };
  const readBoxHeader = (parentStart, parentEnd, position) => {
    const remaining = parentEnd - position;
    if (remaining === 0) return null;
    if (remaining < 8) fail("truncated-box", "MP4 box header is truncated");
    const header = readSlice(position, 8);
    const view = dataView(header);
    const size32 = view.getUint32(0);
    const type = ascii(header, 4);
    let headerSize = 8;
    let size = size32;
    let boxEnd;
    let last = false;
    if (size32 === 1) {
      if (remaining < 16) fail("truncated-box", "largesize box header is truncated");
      const largeHeader = readSlice(position, 16);
      const largeSize = dataView(largeHeader).getBigUint64(8);
      if (largeSize > MAX_SAFE_BIGINT) fail("box-out-of-bounds", "largesize exceeds safe integers");
      size = Number(largeSize);
      headerSize = 16;
      boxEnd = position + size;
    } else if (size32 === 0) {
      boxEnd = parentEnd;
      size = boxEnd - position;
      last = true;
    } else {
      boxEnd = position + size;
    }
    if (size < headerSize || size < 8) fail("invalid-box-size", `invalid ${type} box size`);
    if (!Number.isSafeInteger(boxEnd) || boxEnd > parentEnd || boxEnd < parentStart) {
      fail("box-out-of-bounds", `${type} box extends past its parent`);
    }
    return { start: position, end: boxEnd, payload: position + headerSize, type, last };
  };

  const state = { ftyp: null, moovCount: 0, mvhd: null, tracks: [] };
  const walk = (start, end, depth, parentType, track) => {
    if (depth > 8) fail("too-deep", "MP4 box nesting is too deep");
    let position = start;
    while (position < end) {
      const box = readBoxHeader(start, end, position);
      if (box === null) break;
      const needsPayload = (box.type === "ftyp" && parentType === null)
        || (box.type === "mvhd" && parentType === "moov")
        || (box.type === "tkhd" && parentType === "trak")
        || ((box.type === "mdhd" || box.type === "hdlr") && parentType === "mdia")
        || (box.type === "stsd" && parentType === "stbl");
      const payload = needsPayload ? readSlice(box.payload, box.end - box.payload) : null;
      const currentTrack = box.type === "trak" && parentType === "moov"
        ? { tkhd: null, mdhd: null, hdlr: null, stsd: null }
        : track;
      if (currentTrack !== track && parentType === "moov") {
        if (state.tracks.length >= 64) fail("too-many-tracks", "MP4 has more than 64 tracks");
        state.tracks.push(currentTrack);
      }

      const needsTrack = (box.type === "tkhd" && parentType === "trak")
        || ((box.type === "mdhd" || box.type === "hdlr") && parentType === "mdia")
        || (box.type === "stsd" && parentType === "stbl");
      if (needsTrack && currentTrack === null) {
        fail("missing-box", "track metadata requires a parent trak");
      }

      if (box.type === "ftyp" && parentType === null) {
        if (state.ftyp !== null) fail("duplicate-box", "duplicate ftyp box");
        state.ftyp = parseFtyp(payload);
      } else if (box.type === "moov" && parentType === null) {
        state.moovCount += 1;
        if (state.moovCount > 1) fail("duplicate-box", "duplicate moov box");
      } else if (box.type === "mvhd" && parentType === "moov") {
        if (state.mvhd !== null) fail("duplicate-box", "duplicate mvhd box");
        state.mvhd = parseDurationBox(payload, "mvhd");
      } else if (box.type === "tkhd" && parentType === "trak") {
        if (currentTrack.tkhd !== null) fail("duplicate-box", "duplicate tkhd box");
        currentTrack.tkhd = parseTkhd(payload);
      } else if (box.type === "mdhd" && parentType === "mdia") {
        if (currentTrack.mdhd !== null) fail("duplicate-box", "duplicate mdhd box");
        currentTrack.mdhd = parseDurationBox(payload, "mdhd");
      } else if (box.type === "hdlr" && parentType === "mdia") {
        if (currentTrack.hdlr !== null) fail("duplicate-box", "duplicate hdlr box");
        if (payload.length < 12) fail("truncated-field", "hdlr is truncated");
        currentTrack.hdlr = ascii(payload, 8);
      } else if (box.type === "stsd" && parentType === "stbl") {
        if (currentTrack.stsd !== null) fail("duplicate-box", "duplicate stsd box");
        currentTrack.stsd = parseStsd(payload);
      }

      if (CONTAINERS.has(box.type)) {
        walk(box.payload, box.end, depth + 1, box.type, currentTrack);
      }
      position = box.end;
      if (box.last) break;
    }
    if (position !== end) fail("truncated-box", "MP4 child boxes do not fill the parent");
  };

  walk(0, byteLength, 1, null, null);
  if (state.ftyp === null || state.moovCount === 0 || state.mvhd === null) {
    fail("missing-box", "MP4 requires ftyp, moov, and mvhd boxes");
  }

  const tracks = state.tracks.map((track) => {
    if (!track.tkhd || !track.mdhd || !track.hdlr || !track.stsd) {
      fail("missing-box", "track requires tkhd, mdhd, hdlr, and stsd boxes");
    }
    const handlerType = track.hdlr;
    const video = handlerType === "vide";
    if (video && (track.tkhd.width === 0 || track.tkhd.height === 0
      || track.tkhd.width > 65536 || track.tkhd.height > 65536)) {
      fail("invalid-dimensions", "video track dimensions are zero or too large");
    }
    if (video && track.stsd.codec === null) fail("missing-codec", "video track has no sample entry");
    if (video && (track.stsd.entrySize < 36 || track.stsd.width === null)) {
      fail("truncated-field", "video sample entry is truncated");
    }
    if (video && (track.stsd.width !== track.tkhd.width || track.stsd.height !== track.tkhd.height)) {
      fail("dimension-mismatch", "stsd and tkhd dimensions differ");
    }
    const rotationDegrees = video ? rotationFor(track.tkhd.matrix) : null;
    return {
      trackId: track.tkhd.trackId,
      handlerType,
      ...track.mdhd,
      codec: track.stsd.codec,
      width: track.tkhd.width,
      height: track.tkhd.height,
      rotationDegrees,
      tkhdMatrix: track.tkhd.matrix,
    };
  });
  const selectedVideo = tracks.find((track) => track.handlerType === "vide");
  const selectedAudio = tracks.find((track) => track.handlerType === "soun");
  if (!selectedVideo) fail("missing-video-track", "MP4 has no video track");
  tracks.sort((left, right) => left.trackId - right.trackId);
  for (let index = 1; index < tracks.length; index += 1) {
    if (tracks[index - 1].trackId === tracks[index].trackId) {
      fail("duplicate-track-id", "duplicate numeric track ID");
    }
  }
  const video = selectedVideo;
  const audio = selectedAudio;
  const swapped = video.rotationDegrees === 90 || video.rotationDegrees === 270;
  return {
    mediaFormat: {
      container: "mp4",
      majorBrand: state.ftyp.majorBrand,
      minorVersion: state.ftyp.minorVersion,
      compatibleBrands: state.ftyp.compatibleBrands,
      videoCodec: video.codec,
      audioCodec: audio ? audio.codec : null,
    },
    dimensions: {
      codedWidth: video.width,
      codedHeight: video.height,
      displayWidth: swapped ? video.height : video.width,
      displayHeight: swapped ? video.width : video.height,
      rotationDegrees: video.rotationDegrees,
    },
    duration: state.mvhd,
    tracks,
  };
}

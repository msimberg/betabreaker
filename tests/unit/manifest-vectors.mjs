export function baseManifest() {
  return {
    format: 1,
    videos: [{
      file: "sample-0.mp4",
      containerFormat: "mp4",
      videoCodec: "avc1.42001f",
      rotationDegrees: 0,
      width: 64,
      height: 48,
      displayWidth: 64,
      displayHeight: 48,
      tkhdMatrix: [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824],
      byteSize: "100",
      sha256: "0000000000000000000000000000000000000000000000000000000000000000",
      timescale: 1000000,
      frames: [{
        index: 0,
        timestampMicroseconds: "0",
        durationMicroseconds: "40000",
        sampleType: "key",
        expectedPanels: [
          {
            sampleRegion: { x: 14, y: 12, width: 1, height: 1 },
            rgba: [255, 0, 0, 255],
            rgbaTolerance: { r: 8, g: 8, b: 8, a: 0 },
          },
          {
            sampleRegion: { x: 50, y: 12, width: 1, height: 1 },
            rgba: [0, 255, 0, 255],
            rgbaTolerance: { r: 8, g: 8, b: 8, a: 0 },
          },
          {
            sampleRegion: { x: 14, y: 36, width: 1, height: 1 },
            rgba: [0, 0, 255, 255],
            rgbaTolerance: { r: 8, g: 8, b: 8, a: 0 },
          },
          {
            sampleRegion: { x: 50, y: 36, width: 1, height: 1 },
            rgba: [255, 255, 0, 255],
            rgbaTolerance: { r: 8, g: 8, b: 8, a: 0 },
          },
        ],
      }],
    }],
    rgbaFrames: [{
      file: "sample.rgba",
      width: 4,
      height: 4,
      byteStride: 16,
      pixelFormat: "rgba8",
      rowOrder: "top-to-bottom",
      alphaSemantics: "source-alpha-exact",
      timestampMicroseconds: "0",
      sourceSequence: "1",
      byteSize: "64",
      sha256: "0000000000000000000000000000000000000000000000000000000000000000",
    }],
    planningFixtures: [{
      name: "plan-a",
      operations: [{ operation: "declare-source", name: "src-a" }],
    }],
  };
}

function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

function serialized(value) {
  return JSON.stringify(value);
}

function mutated(name, expectedCode, mutate) {
  const value = baseManifest();
  mutate(value);
  return { name, input: serialized(value), expectedCode };
}

export function manifestNegativeVectors() {
  const baseText = serialized(baseManifest());
  return [
    { name: "invalid-json-open", input: "{", expectedCode: "invalid-json" },
    { name: "invalid-json-empty", input: "", expectedCode: "invalid-json" },
    { name: "invalid-format-root", input: "[]", expectedCode: "invalid-format" },
    mutated("unsupported-format", "unsupported-format", (value) => {
      value.format = 2;
    }),
    {
      name: "unsupported-format-float",
      input: baseText.replace('"format":1,', '"format":2.0,'),
      expectedCode: "unsupported-format",
    },
    mutated("unknown-root-field", "unknown-field", (value) => {
      value.extra = true;
    }),
    mutated("missing-videos", "missing-field", (value) => {
      delete value.videos;
    }),
    mutated("zero-width", "invalid-field", (value) => {
      value.videos[0].width = 0;
    }),
    mutated("wrong-matrix", "invalid-field", (value) => {
      value.videos[0].tkhdMatrix[1] = 1;
    }),
    mutated("empty-plan-name", "invalid-field", (value) => {
      value.planningFixtures[0].name = "";
    }),
    mutated("long-plan-name", "invalid-field", (value) => {
      value.planningFixtures[0].name = "a".repeat(129);
    }),
    mutated("empty-plan-operations", "invalid-field", (value) => {
      value.planningFixtures[0].operations = [];
    }),
    mutated("parent-file-path", "invalid-path", (value) => {
      value.videos[0].file = "../a.mp4";
    }),
    mutated("leading-zero-byte-size", "invalid-decimal", (value) => {
      value.videos[0].byteSize = "01";
    }),
    mutated("zero-byte-size", "invalid-decimal", (value) => {
      value.videos[0].byteSize = "0";
    }),
    mutated("negative-video-timestamp", "negative-timestamp", (value) => {
      value.videos[0].frames[0].timestampMicroseconds = "-1";
    }),
    mutated("negative-rgba-timestamp", "negative-timestamp", (value) => {
      value.rgbaFrames[0].timestampMicroseconds = "-1";
    }),
    {
      name: "oversized-manifest",
      input: " ".repeat(1_048_577),
      expectedCode: "size-limit",
    },
    mutated("too-many-videos", "size-limit", (value) => {
      value.videos = Array.from({ length: 17 }, () => clone(value.videos[0]));
    }),
    mutated("oversized-width", "size-limit", (value) => {
      value.videos[0].width = 4097;
    }),
  ];
}

export function manifestPositiveIntegerFloatVectors() {
  const baseText = serialized(baseManifest());
  const negativeZero = baseManifest();
  negativeZero.videos[0].frames[0].expectedPanels[0].sampleRegion.x = -0;
  const negativeMatrix = baseManifest();
  const video = negativeMatrix.videos[0];
  video.rotationDegrees = 90;
  video.displayWidth = 48;
  video.displayHeight = 64;
  video.tkhdMatrix = [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824];
  for (const index of [1, 3]) {
    video.frames[0].expectedPanels[index].sampleRegion.x = 47;
  }
  const matrixFragment = '"tkhdMatrix":[0,65536,0,-65536,0,0,0,0,1073741824]';
  const floatMatrixFragment = '"tkhdMatrix":[0.0,65536.0,0.0,-65536.0,0.0,0.0,0.0,0.0,1073741824.0]';
  const negativeMatrixText = serialized(negativeMatrix);
  if (!negativeMatrixText.includes(matrixFragment)) {
    throw new Error("rotation matrix fragment is missing");
  }
  const negativeMatrixInput = negativeMatrixText.replace(matrixFragment, floatMatrixFragment);
  if (!negativeMatrixInput.includes("-65536.0")) {
    throw new Error("negative matrix float token is missing");
  }
  return [
    {
      name: "format-float",
      input: baseText.replace('"format":1,', '"format":1.0,'),
    },
    {
      name: "width-float",
      input: baseText.replace('"width":64,', '"width":64.0,'),
    },
    { name: "negative-zero-region", input: serialized(negativeZero) },
    { name: "negative-matrix-float", input: negativeMatrixInput },
  ];
}

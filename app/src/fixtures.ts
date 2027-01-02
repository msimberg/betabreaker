/**
 * Defines synthetic fixture manifests, byte checks, and planning replay.
 * Manifest text is limited to 1,048,576 UTF-8 bytes. Width and height fields
 * are limited to 4096 pixels. Byte sizes, timestamps, source sequences, and
 * revisions use canonical decimal strings. Unsigned forms reject leading zeros,
 * plus signs, fractions, exponents, and whitespace; positive forms also reject
 * zero. Signed forms reject `-0`. Fixtures are explicit test input, not
 * automatic session input or decoded display results.
 */

import {
  encodeOperationRequest,
  isOpaqueIdentifier,
  isWellFormedUnicode,
  parsePositiveU64,
  parseResponseText,
  parseSignedI64,
  utf8ByteLength,
  validateRequestValue,
} from "./protocol.ts";
import type {
  Contact,
  ErrorCode,
  Goal,
  GoalLimbs,
  OperationCommand,
  Region,
  Snapshot,
  Start,
  StartLimbs,
  Vector3,
  WorkerResponse,
} from "./protocol.ts";

/** Fixture manifest format version, currently 1. */
export const FIXTURE_FORMAT = 1;
/** Maximum manifest text size of 1,048,576 UTF-8 bytes, inclusive. */
export const MAX_MANIFEST_BYTES = 1_048_576;
/** Maximum width or height of 4096 pixels, inclusive. */
export const MAX_FIXTURE_DIMENSION = 4096;

/** Fixture-related failure codes returned in result unions. */
export type FixtureErrorCode =
  | "invalid-json"
  | "invalid-format"
  | "unsupported-format"
  | "unknown-field"
  | "missing-field"
  | "invalid-field"
  | "invalid-path"
  | "invalid-decimal"
  | "negative-timestamp"
  | "size-limit"
  | "unavailable"
  | "integrity-mismatch"
  | "domain-rejected";

/** A successful value or a failure with a machine-readable code. */
export type FixtureResult<T> =
  | { ok: true; value: T }
  | { ok: false; code: FixtureErrorCode };

export type RgbaTolerance = { r: number; g: number; b: number; a: number };
export type SampleType = "key" | "delta";
export type PanelExpectation = {
  sampleRegion: Region;
  rgba: [number, number, number, number];
  rgbaTolerance: RgbaTolerance;
};
export type VideoFrameExpectation = {
  index: number;
  timestampMicroseconds: string;
  durationMicroseconds: string;
  sampleType: SampleType;
  expectedPanels: PanelExpectation[];
};
export type VideoFixture = {
  file: string;
  containerFormat: "mp4";
  videoCodec: string;
  rotationDegrees: 0 | 90 | 270;
  width: number;
  height: number;
  displayWidth: number;
  displayHeight: number;
  tkhdMatrix: number[];
  byteSize: string;
  sha256: string;
  timescale: number;
  frames: VideoFrameExpectation[];
};
export type RgbaFixture = {
  file: string;
  width: number;
  height: number;
  byteStride: number;
  pixelFormat: "rgba8";
  rowOrder: "top-to-bottom";
  alphaSemantics: "source-alpha-exact";
  timestampMicroseconds: string;
  sourceSequence: string;
  byteSize: string;
  sha256: string;
};
export type RouteInput = { routeId: string; revision: string };
export type ContactInput = Contact;
export type StartInput = Start;
export type GoalInput = Goal;
export type StartLimbsInput = StartLimbs;
export type GoalLimbsInput = GoalLimbs;

export type PlanningStep =
  | { operation: "declare-source"; name: string }
  | {
      operation: "declare-frame";
      sourceIndex: number;
      sourceSequence: string;
      timestampMicroseconds: string;
      width: number;
      height: number;
    }
  | {
      operation: "declare-observation";
      sourceIndex: number;
      sourceSequence: string;
      region: Region;
    }
  | {
      operation: "set-orientation";
      sceneId: string;
      revision: string;
      up: Vector3;
      forward: Vector3;
    }
  | { operation: "set-gravity"; sceneId: string; revision: string; down: Vector3 }
  | {
      operation: "set-nominal-scale";
      sceneId: string;
      revision: string;
      sceneUnitsPerNominalUnit: number;
    }
  | {
      operation: "set-body-profile";
      sceneId: string;
      revision: string;
      shoulderWidth: number;
      hipWidth: number;
      torsoLength: number;
      armReach: number;
      legReach: number;
      centerOfMassAboveHip: number;
    }
  | {
      operation: "set-route-boundaries";
      route: RouteInput | null;
      start: StartInput;
      goal: GoalInput;
    };

/**
 * Explicit synthetic operations applied in array order. Source indexes refer
 * to earlier `declare-source` operations.
 */
export type PlanningFixture = { name: string; operations: PlanningStep[] };
export type FixtureManifest = {
  format: 1;
  videos: VideoFixture[];
  rgbaFrames: RgbaFixture[];
  planningFixtures: PlanningFixture[];
};

/**
 * Success contains the session ID and snapshots for create plus each accepted
 * operation. Failure contains a fixture, request validation, or protocol code.
 */
export type PlanningReplayResult =
  | { ok: true; sessionId: string; snapshots: Snapshot[] }
  | { ok: false; code: FixtureErrorCode | ErrorCode };

const ROOT_KEYS = ["format", "videos", "rgbaFrames", "planningFixtures"] as const;
const VIDEO_KEYS = [
  "file",
  "containerFormat",
  "videoCodec",
  "rotationDegrees",
  "width",
  "height",
  "displayWidth",
  "displayHeight",
  "tkhdMatrix",
  "byteSize",
  "sha256",
  "timescale",
  "frames",
] as const;
const FRAME_KEYS = [
  "index",
  "timestampMicroseconds",
  "durationMicroseconds",
  "sampleType",
  "expectedPanels",
] as const;
const PANEL_KEYS = ["sampleRegion", "rgba", "rgbaTolerance"] as const;
const REGION_KEYS = ["x", "y", "width", "height"] as const;
const TOLERANCE_KEYS = ["r", "g", "b", "a"] as const;
const RGBA_KEYS = [
  "file",
  "width",
  "height",
  "byteStride",
  "pixelFormat",
  "rowOrder",
  "alphaSemantics",
  "timestampMicroseconds",
  "sourceSequence",
  "byteSize",
  "sha256",
] as const;
const PLAN_KEYS = ["name", "operations"] as const;
const LIMB_KEYS = ["leftHand", "rightHand", "leftFoot", "rightFoot"] as const;
const IDENTITY_MATRIX = [65536, 0, 0, 0, 65536, 0, 0, 0, 1073741824];
const ROTATION_90_MATRIX = [0, 65536, 0, -65536, 0, 0, 0, 0, 1073741824];
const ROTATION_270_MATRIX = [0, -65536, 0, 65536, 0, 0, 0, 0, 1073741824];

class FixtureValidationFailure extends Error {
  readonly code: FixtureErrorCode;

  constructor(code: FixtureErrorCode) {
    super(code);
    this.code = code;
  }
}

function fail(code: FixtureErrorCode): never {
  throw new FixtureValidationFailure(code);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function containsUnpairedSurrogate(value: unknown): boolean {
  const stack: unknown[] = [value];
  while (stack.length > 0) {
    const current = stack.pop();
    if (current === undefined) continue;
    if (typeof current === "string") {
      if (!isWellFormedUnicode(current)) return true;
      continue;
    }
    if (Array.isArray(current)) {
      for (const item of current) stack.push(item);
    } else if (isRecord(current)) {
      for (const [key, item] of Object.entries(current)) {
        stack.push(key, item);
      }
    }
  }
  return false;
}

function field(record: Record<string, unknown>, key: string): unknown {
  if (!Object.hasOwn(record, key)) {
    fail("missing-field");
  }
  return record[key];
}

function checkKeys(
  record: Record<string, unknown>,
  allowed: readonly string[],
  required: readonly string[],
): void {
  for (const key of Object.keys(record)) {
    if (!allowed.includes(key)) {
      fail("unknown-field");
    }
  }
  for (const key of required) {
    if (!Object.hasOwn(record, key)) {
      fail("missing-field");
    }
  }
}

function recordField(record: Record<string, unknown>, key: string): Record<string, unknown> {
  const value = field(record, key);
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  return value;
}

function arrayField(record: Record<string, unknown>, key: string): unknown[] {
  const value = field(record, key);
  if (!Array.isArray(value)) {
    fail("invalid-field");
  }
  return value;
}

function stringField(record: Record<string, unknown>, key: string): string {
  const value = field(record, key);
  if (typeof value !== "string" || !isWellFormedUnicode(value)) {
    fail("invalid-field");
  }
  return value;
}

function finiteNumber(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    fail("invalid-field");
  }
  return value;
}

function numberField(record: Record<string, unknown>, key: string): number {
  return finiteNumber(field(record, key));
}

function u32(value: unknown): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 0 || value > 0xffffffff) {
    fail("invalid-field");
  }
  return value === 0 ? 0 : value;
}

function u32Field(record: Record<string, unknown>, key: string): number {
  return u32(field(record, key));
}

function i32(value: unknown): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < -0x80000000 || value > 0x7fffffff) {
    fail("invalid-field");
  }
  return value === 0 ? 0 : value;
}

function byte(value: unknown): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 0 || value > 255) {
    fail("invalid-field");
  }
  return value === 0 ? 0 : value;
}

function dimension(value: unknown): number {
  const parsed = u32(value);
  if (parsed === 0) {
    fail("invalid-field");
  }
  if (parsed > MAX_FIXTURE_DIMENSION) {
    fail("size-limit");
  }
  return parsed;
}

function dimensionField(record: Record<string, unknown>, key: string): number {
  return dimension(field(record, key));
}

function positiveDecimal(value: string): bigint {
  const parsed = parsePositiveU64(value);
  if (parsed === null) {
    fail("invalid-decimal");
  }
  return parsed;
}

function positiveDecimalField(record: Record<string, unknown>, key: string): string {
  const value = stringField(record, key);
  positiveDecimal(value);
  return value;
}

function signedDecimal(value: string): bigint {
  const parsed = parseSignedI64(value);
  if (parsed === null) {
    fail("invalid-decimal");
  }
  return parsed;
}

function signedDecimalField(record: Record<string, unknown>, key: string): string {
  const value = stringField(record, key);
  signedDecimal(value);
  return value;
}

function timestampField(record: Record<string, unknown>, key: string): string {
  const value = stringField(record, key);
  if (signedDecimal(value) < 0n) {
    fail("negative-timestamp");
  }
  return value;
}

function validateArrayLength(values: unknown[], maximum: number, nonEmpty: boolean): void {
  if (values.length > maximum) {
    fail("size-limit");
  }
  if (nonEmpty && values.length === 0) {
    fail("invalid-field");
  }
}

function validateFile(record: Record<string, unknown>, suffix: string): string {
  const value = stringField(record, "file");
  if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/.test(value)) {
    fail("invalid-path");
  }
  if (!value.endsWith(suffix)) {
    fail("invalid-field");
  }
  return value;
}

function validateSha(record: Record<string, unknown>): string {
  const value = stringField(record, "sha256");
  if (!/^[0-9a-f]{64}$/.test(value)) {
    fail("invalid-field");
  }
  return value;
}

function validateOpaque(record: Record<string, unknown>, key: string): string {
  const value = stringField(record, key);
  if (!isOpaqueIdentifier(value)) {
    fail("invalid-field");
  }
  return value;
}

function validateDeferred(record: Record<string, unknown>, key = "revision"): string {
  const value = stringField(record, key);
  if (!isOpaqueIdentifier(value) || value === "latest") {
    fail("invalid-field");
  }
  return value;
}

function validateScene(record: Record<string, unknown>): { sceneId: string; revision: string } {
  return {
    sceneId: validateOpaque(record, "sceneId"),
    revision: validateDeferred(record),
  };
}

function validateRegion(value: unknown): Region {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, REGION_KEYS, REGION_KEYS);
  const region = {
    x: u32Field(value, "x"),
    y: u32Field(value, "y"),
    width: u32Field(value, "width"),
    height: u32Field(value, "height"),
  };
  if (region.width === 0 || region.height === 0) {
    fail("invalid-field");
  }
  if (region.x + region.width > 0xffffffff || region.y + region.height > 0xffffffff) {
    fail("invalid-field");
  }
  return region;
}

function validateByteArray(value: unknown): [number, number, number, number] {
  if (!Array.isArray(value) || value.length !== 4) {
    fail("invalid-field");
  }
  return [byte(value[0]), byte(value[1]), byte(value[2]), byte(value[3])];
}

function validateTolerance(value: unknown): RgbaTolerance {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, TOLERANCE_KEYS, TOLERANCE_KEYS);
  return {
    r: byte(field(value, "r")),
    g: byte(field(value, "g")),
    b: byte(field(value, "b")),
    a: byte(field(value, "a")),
  };
}

function validateVector(value: unknown): Vector3 {
  if (!Array.isArray(value) || value.length !== 3) {
    fail("invalid-field");
  }
  return [finiteNumber(value[0]), finiteNumber(value[1]), finiteNumber(value[2])];
}

function validatePanel(value: unknown): PanelExpectation {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, PANEL_KEYS, PANEL_KEYS);
  return {
    sampleRegion: validateRegion(field(value, "sampleRegion")),
    rgba: validateByteArray(field(value, "rgba")),
    rgbaTolerance: validateTolerance(field(value, "rgbaTolerance")),
  };
}

function validateFrame(value: unknown): VideoFrameExpectation {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, FRAME_KEYS, FRAME_KEYS);
  const index = u32Field(value, "index");
  if (index > 1023) {
    fail("invalid-field");
  }
  const timestampMicroseconds = timestampField(value, "timestampMicroseconds");
  const durationMicroseconds = positiveDecimalField(value, "durationMicroseconds");
  const sampleType = stringField(value, "sampleType");
  if (sampleType !== "key" && sampleType !== "delta") {
    fail("invalid-field");
  }
  const panels = arrayField(value, "expectedPanels");
  if (panels.length !== 4) {
    fail("invalid-field");
  }
  return {
    index,
    timestampMicroseconds,
    durationMicroseconds,
    sampleType,
    expectedPanels: panels.map(validatePanel),
  };
}

function validateVideo(value: unknown): VideoFixture {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, VIDEO_KEYS, VIDEO_KEYS);
  const file = validateFile(value, ".mp4");
  const containerFormat = stringField(value, "containerFormat");
  if (containerFormat !== "mp4") {
    fail("invalid-field");
  }
  const videoCodec = stringField(value, "videoCodec");
  if (!/^[A-Za-z0-9.]{3,32}$/.test(videoCodec)) {
    fail("invalid-field");
  }
  const rotation = u32Field(value, "rotationDegrees");
  if (rotation !== 0 && rotation !== 90 && rotation !== 270) {
    fail("invalid-field");
  }
  const width = dimensionField(value, "width");
  const height = dimensionField(value, "height");
  const displayWidth = u32Field(value, "displayWidth");
  const displayHeight = u32Field(value, "displayHeight");
  if (displayWidth === 0 || displayHeight === 0) {
    fail("invalid-field");
  }
  const matrix = arrayField(value, "tkhdMatrix");
  if (matrix.length !== 9) {
    fail("invalid-field");
  }
  const tkhdMatrix = matrix.map(i32);
  const byteSize = positiveDecimalField(value, "byteSize");
  const sha256 = validateSha(value);
  const timescale = u32Field(value, "timescale");
  if (timescale !== 1_000_000) {
    fail("invalid-field");
  }
  const frames = arrayField(value, "frames");
  validateArrayLength(frames, 1024, true);
  return {
    file,
    containerFormat,
    videoCodec,
    rotationDegrees: rotation,
    width,
    height,
    displayWidth,
    displayHeight,
    tkhdMatrix,
    byteSize,
    sha256,
    timescale,
    frames: frames.map(validateFrame),
  };
}

function validateRgba(value: unknown): RgbaFixture {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, RGBA_KEYS, RGBA_KEYS);
  const file = validateFile(value, ".rgba");
  const width = dimensionField(value, "width");
  const height = dimensionField(value, "height");
  const byteStride = u32Field(value, "byteStride");
  if (byteStride !== width * 4) {
    fail("invalid-field");
  }
  const pixelFormat = stringField(value, "pixelFormat");
  if (pixelFormat !== "rgba8") {
    fail("invalid-field");
  }
  const rowOrder = stringField(value, "rowOrder");
  if (rowOrder !== "top-to-bottom") {
    fail("invalid-field");
  }
  const alphaSemantics = stringField(value, "alphaSemantics");
  if (alphaSemantics !== "source-alpha-exact") {
    fail("invalid-field");
  }
  const timestampMicroseconds = timestampField(value, "timestampMicroseconds");
  const sourceSequence = positiveDecimalField(value, "sourceSequence");
  const byteSize = positiveDecimalField(value, "byteSize");
  const sha256 = validateSha(value);
  return {
    file,
    width,
    height,
    byteStride,
    pixelFormat,
    rowOrder,
    alphaSemantics,
    timestampMicroseconds,
    sourceSequence,
    byteSize,
    sha256,
  };
}

function validateContacts(value: unknown, nullable: boolean): Contact[] | null {
  if (nullable && value === null) {
    return null;
  }
  if (!Array.isArray(value)) {
    fail("invalid-field");
  }
  return value.map((input) => {
    if (!isRecord(input)) {
      fail("invalid-field");
    }
    const kind = stringField(input, "kind");
    if (kind === "off-wall") {
      checkKeys(input, ["kind"], ["kind"]);
      return { kind };
    }
    if (kind === "hold") {
      checkKeys(input, ["kind", "holdId"], ["kind", "holdId"]);
      return { kind, holdId: validateOpaque(input, "holdId") };
    }
    fail("invalid-field");
  });
}

function validateStartLimbs(value: unknown): StartLimbsInput {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, LIMB_KEYS, LIMB_KEYS);
  return {
    leftHand: validateContacts(field(value, "leftHand"), false) as Contact[],
    rightHand: validateContacts(field(value, "rightHand"), false) as Contact[],
    leftFoot: validateContacts(field(value, "leftFoot"), false) as Contact[],
    rightFoot: validateContacts(field(value, "rightFoot"), false) as Contact[],
  };
}

function validateGoalLimbs(value: unknown): GoalLimbsInput {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, LIMB_KEYS, LIMB_KEYS);
  return {
    leftHand: validateContacts(field(value, "leftHand"), true),
    rightHand: validateContacts(field(value, "rightHand"), true),
    leftFoot: validateContacts(field(value, "leftFoot"), true),
    rightFoot: validateContacts(field(value, "rightFoot"), true),
  };
}

function validateStart(value: unknown): StartInput {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  const status = stringField(value, "status");
  if (status === "unresolved") {
    checkKeys(value, ["status"], ["status"]);
    return { status };
  }
  if (status === "declared") {
    checkKeys(value, ["status", "limbs"], ["status", "limbs"]);
    return { status, limbs: validateStartLimbs(field(value, "limbs")) };
  }
  fail("invalid-field");
}

function validateGoal(value: unknown): GoalInput {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  const status = stringField(value, "status");
  if (status === "unresolved" || status === "top-out") {
    checkKeys(value, ["status"], ["status"]);
    return { status };
  }
  if (status === "required-supports") {
    checkKeys(value, ["status", "limbs"], ["status", "limbs"]);
    return { status, limbs: validateGoalLimbs(field(value, "limbs")) };
  }
  fail("invalid-field");
}

function validateRoute(value: unknown): RouteInput | null {
  if (value === null) {
    return null;
  }
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, ["routeId", "revision"], ["routeId", "revision"]);
  return {
    routeId: validateOpaque(value, "routeId"),
    revision: validateDeferred(value),
  };
}

function validateStep(value: unknown): PlanningStep {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  const operation = stringField(value, "operation");
  const keys: readonly string[] = (() => {
    switch (operation) {
      case "declare-source": return ["operation", "name"];
      case "declare-frame": return [
        "operation", "sourceIndex", "sourceSequence", "timestampMicroseconds", "width", "height",
      ];
      case "declare-observation": return ["operation", "sourceIndex", "sourceSequence", "region"];
      case "set-orientation": return ["operation", "sceneId", "revision", "up", "forward"];
      case "set-gravity": return ["operation", "sceneId", "revision", "down"];
      case "set-nominal-scale": return ["operation", "sceneId", "revision", "sceneUnitsPerNominalUnit"];
      case "set-body-profile": return [
        "operation", "sceneId", "revision", "shoulderWidth", "hipWidth", "torsoLength",
        "armReach", "legReach", "centerOfMassAboveHip",
      ];
      case "set-route-boundaries": return ["operation", "route", "start", "goal"];
      default: fail("invalid-field");
    }
  })();
  checkKeys(value, keys, keys);
  switch (operation) {
    case "declare-source": {
      const name = stringField(value, "name");
      if (name.length === 0 || utf8ByteLength(name) > 256) {
        fail("invalid-field");
      }
      return { operation, name };
    }
    case "declare-frame":
      return {
        operation,
        sourceIndex: u32Field(value, "sourceIndex"),
        sourceSequence: positiveDecimalField(value, "sourceSequence"),
        timestampMicroseconds: signedDecimalField(value, "timestampMicroseconds"),
        width: dimensionField(value, "width"),
        height: dimensionField(value, "height"),
      };
    case "declare-observation":
      return {
        operation,
        sourceIndex: u32Field(value, "sourceIndex"),
        sourceSequence: positiveDecimalField(value, "sourceSequence"),
        region: validateRegion(field(value, "region")),
      };
    case "set-orientation": {
      const scene = validateScene(value);
      return {
        operation,
        ...scene,
        up: validateVector(field(value, "up")),
        forward: validateVector(field(value, "forward")),
      };
    }
    case "set-gravity": {
      const scene = validateScene(value);
      return { operation, ...scene, down: validateVector(field(value, "down")) };
    }
    case "set-nominal-scale": {
      const scene = validateScene(value);
      return {
        operation,
        ...scene,
        sceneUnitsPerNominalUnit: numberField(value, "sceneUnitsPerNominalUnit"),
      };
    }
    case "set-body-profile": {
      const scene = validateScene(value);
      return {
        operation,
        ...scene,
        shoulderWidth: numberField(value, "shoulderWidth"),
        hipWidth: numberField(value, "hipWidth"),
        torsoLength: numberField(value, "torsoLength"),
        armReach: numberField(value, "armReach"),
        legReach: numberField(value, "legReach"),
        centerOfMassAboveHip: numberField(value, "centerOfMassAboveHip"),
      };
    }
    case "set-route-boundaries":
      return {
        operation,
        route: validateRoute(field(value, "route")),
        start: validateStart(field(value, "start")),
        goal: validateGoal(field(value, "goal")),
      };
    default:
      fail("invalid-field");
  }
}

function validatePlan(value: unknown): PlanningFixture {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, PLAN_KEYS, PLAN_KEYS);
  const name = stringField(value, "name");
  const nameBytes = utf8ByteLength(name);
  if (nameBytes === 0 || nameBytes > 128) {
    fail("invalid-field");
  }
  const operations = arrayField(value, "operations");
  validateArrayLength(operations, 512, true);
  const steps = operations.map(validateStep);
  let sourceCount = 0;
  for (const step of steps) {
    if (step.operation === "declare-source") {
      sourceCount += 1;
    } else if (
      (step.operation === "declare-frame" || step.operation === "declare-observation")
      && step.sourceIndex >= sourceCount
    ) {
      fail("invalid-field");
    }
  }
  return { name, operations: steps };
}

function validateCrossFields(
  videos: VideoFixture[],
  rgbaFrames: RgbaFixture[],
  plans: PlanningFixture[],
): void {
  const files = new Set<string>();
  for (const video of videos) {
    if (files.has(video.file)) {
      fail("invalid-field");
    }
    files.add(video.file);
    const rotated = video.rotationDegrees === 90 || video.rotationDegrees === 270;
    const expectedWidth = rotated ? video.height : video.width;
    const expectedHeight = rotated ? video.width : video.height;
    const expectedMatrix = video.rotationDegrees === 0
      ? IDENTITY_MATRIX
      : video.rotationDegrees === 90
        ? ROTATION_90_MATRIX
        : ROTATION_270_MATRIX;
    if (
      video.displayWidth !== expectedWidth
      || video.displayHeight !== expectedHeight
      || video.tkhdMatrix.length !== expectedMatrix.length
      || video.tkhdMatrix.some((value, index) => value !== expectedMatrix[index])
    ) {
      fail("invalid-field");
    }
    for (let index = 0; index < video.frames.length; index += 1) {
      const frame = video.frames[index];
      if (frame.index !== index) {
        fail("invalid-field");
      }
      for (const panel of frame.expectedPanels) {
        const region = panel.sampleRegion;
        if (
          region.x + region.width > video.displayWidth
          || region.y + region.height > video.displayHeight
        ) {
          fail("invalid-field");
        }
      }
    }
  }
  for (const rgba of rgbaFrames) {
    if (files.has(rgba.file)) {
      fail("invalid-field");
    }
    files.add(rgba.file);
    if (positiveDecimal(rgba.byteSize) !== BigInt(rgba.width * rgba.height * 4)) {
      fail("invalid-field");
    }
  }
  const names = new Set<string>();
  for (const plan of plans) {
    if (names.has(plan.name)) {
      fail("invalid-field");
    }
    names.add(plan.name);
  }
}

function validateManifest(value: unknown): FixtureManifest {
  if (!isRecord(value)) {
    fail("invalid-format");
  }
  checkKeys(value, ROOT_KEYS, ROOT_KEYS);
  const format = field(value, "format");
  if (typeof format !== "number" || !Number.isInteger(format)) {
    fail("invalid-field");
  }
  if (format !== FIXTURE_FORMAT) {
    fail("unsupported-format");
  }
  const videoValues = arrayField(value, "videos");
  validateArrayLength(videoValues, 16, true);
  const videos = videoValues.map(validateVideo);
  const rgbaValues = arrayField(value, "rgbaFrames");
  validateArrayLength(rgbaValues, 16, true);
  const rgbaFrames = rgbaValues.map(validateRgba);
  const planValues = arrayField(value, "planningFixtures");
  validateArrayLength(planValues, 64, true);
  const planningFixtures = planValues.map(validatePlan);
  validateCrossFields(videos, rgbaFrames, planningFixtures);
  return { format: 1, videos, rgbaFrames, planningFixtures };
}

function validationError(error: unknown): { ok: false; code: FixtureErrorCode } {
  return {
    ok: false,
    code: error instanceof FixtureValidationFailure ? error.code : "invalid-field",
  };
}

/**
 * Parses and validates manifest JSON up to `MAX_MANIFEST_BYTES`.
 * Oversized text returns `size-limit`. Malformed JSON or unpaired surrogates
 * return `invalid-json`. Other invalid content returns its validation code.
 */
export function parseFixtureManifest(text: string): FixtureResult<FixtureManifest> {
  if (utf8ByteLength(text) > MAX_MANIFEST_BYTES) {
    return { ok: false, code: "size-limit" };
  }
  if (!isWellFormedUnicode(text)) {
    return { ok: false, code: "invalid-json" };
  }
  let input: unknown;
  try {
    input = JSON.parse(text);
  } catch {
    return { ok: false, code: "invalid-json" };
  }
  if (containsUnpairedSurrogate(input)) {
    return { ok: false, code: "invalid-json" };
  }
  try {
    return { ok: true, value: validateManifest(input) };
  } catch (error) {
    return validationError(error);
  }
}

/**
 * Checks RGBA dimensions, stride, canonical byte size, and input length.
 * Returns the input array on success. Failures use `invalid-field`, `size-limit`,
 * `invalid-decimal`, or `integrity-mismatch`. SHA-256 is checked by Rust loaders
 * and Node crypto tests, not synchronously here.
 */
export function loadRgbaBytes(entry: RgbaFixture, bytes: Uint8Array): FixtureResult<Uint8Array> {
  try {
    const width = dimension(entry.width);
    const height = dimension(entry.height);
    if (entry.byteStride !== width * 4) {
      fail("invalid-field");
    }
    const byteSize = positiveDecimal(entry.byteSize);
    const expected = BigInt(width * height * 4);
    if (byteSize !== expected) {
      fail("invalid-field");
    }
    if (BigInt(bytes.byteLength) !== byteSize) {
      return { ok: false, code: "integrity-mismatch" };
    }
    return { ok: true, value: bytes };
  } catch (error) {
    return validationError(error);
  }
}

/**
 * Checks canonical byte size and input length without decoding video.
 * Returns the input array on success. Failures use `invalid-decimal` or
 * `integrity-mismatch`. SHA-256 is checked by Rust loaders and Node crypto
 * tests, not synchronously here.
 */
export function verifyVideoBytes(entry: VideoFixture, bytes: Uint8Array): FixtureResult<Uint8Array> {
  try {
    const byteSize = positiveDecimal(entry.byteSize);
    if (BigInt(bytes.byteLength) !== byteSize) {
      return { ok: false, code: "integrity-mismatch" };
    }
    return { ok: true, value: bytes };
  } catch (error) {
    return validationError(error);
  }
}


function replayFailure(code: FixtureErrorCode | ErrorCode): PlanningReplayResult {
  return { ok: false, code };
}

function decodeResponse(text: unknown):
  | { ok: true; value: WorkerResponse }
  | { ok: false; code: "invalid-format" } {
  try {
    return { ok: true, value: parseResponseText(text) };
  } catch {
    return { ok: false, code: "invalid-format" };
  }
}

function resolveSource(sourceIds: string[], index: number): string {
  const sourceId = sourceIds[index];
  if (sourceId === undefined) {
    fail("invalid-field");
  }
  return sourceId;
}

function buildCommand(
  step: PlanningStep,
  sessionId: string,
  expectedRevision: string,
  sourceIds: string[],
): OperationCommand {
  switch (step.operation) {
    case "declare-source":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: { kind: "synthetic", name: step.name },
      };
    case "declare-frame":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          sourceId: resolveSource(sourceIds, step.sourceIndex),
          sourceSequence: step.sourceSequence,
          timestampMicroseconds: step.timestampMicroseconds,
          width: step.width,
          height: step.height,
        },
      };
    case "declare-observation":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          frameId: {
            sourceId: resolveSource(sourceIds, step.sourceIndex),
            sourceSequence: step.sourceSequence,
          },
          region: {
            x: step.region.x,
            y: step.region.y,
            width: step.region.width,
            height: step.region.height,
          },
        },
      };
    case "set-orientation":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          status: "declared",
          scene: {
            binding: "deferred",
            sceneId: step.sceneId,
            revision: step.revision,
          },
          up: [step.up[0], step.up[1], step.up[2]],
          forward: [step.forward[0], step.forward[1], step.forward[2]],
          origin: "user-declared",
        },
      };
    case "set-gravity":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          status: "declared",
          scene: {
            binding: "deferred",
            sceneId: step.sceneId,
            revision: step.revision,
          },
          down: [step.down[0], step.down[1], step.down[2]],
          origin: "user-declared",
        },
      };
    case "set-nominal-scale":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          status: "declared",
          scene: {
            binding: "deferred",
            sceneId: step.sceneId,
            revision: step.revision,
          },
          sceneUnitsPerNominalUnit: step.sceneUnitsPerNominalUnit,
        },
      };
    case "set-body-profile":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          status: "declared",
          scene: {
            binding: "deferred",
            sceneId: step.sceneId,
            revision: step.revision,
          },
          shoulderWidth: step.shoulderWidth,
          hipWidth: step.hipWidth,
          torsoLength: step.torsoLength,
          armReach: step.armReach,
          legReach: step.legReach,
          centerOfMassAboveHip: step.centerOfMassAboveHip,
        },
      };
    case "set-route-boundaries":
      return {
        operation: step.operation,
        sessionId,
        expectedRevision,
        input: {
          route: step.route === null
            ? null
            : {
                binding: "deferred",
                routeId: step.route.routeId,
                revision: step.route.revision,
              },
          start: step.start,
          goal: step.goal,
        },
      };
  }
}

function latestSourceId(snapshot: Snapshot): string {
  const output = snapshot.outputs.find((candidate) => candidate.declaration.kind === "evidence");
  if (!output || output.declaration.kind !== "evidence") {
    fail("invalid-field");
  }
  let latest: { numeric: bigint; text: string } | null = null;
  for (const source of output.declaration.sources) {
    const numeric = BigInt(source.sourceId);
    if (latest === null || numeric > latest.numeric) {
      latest = { numeric, text: source.sourceId };
    }
  }
  if (latest === null) {
    fail("invalid-field");
  }
  return latest.text;
}

/**
 * Applies a planning fixture through caller-supplied request execution.
 * The callback receives request text starting with create. Success contains
 * the session ID and snapshots for create plus each accepted operation.
 * Invalid input, request validation, rejected responses, and malformed responses
 * return a failure code. Mismatched response ID, operation, session, or revision
 * returns `invalid-format`. Earlier accepted remote changes are not rolled back.
 * Exceptions thrown by `execute` propagate to the caller.
 */
export async function replayPlanningFixture(
  fixture: PlanningFixture,
  execute: (requestText: string) => Promise<string> | string,
): Promise<PlanningReplayResult> {
  let validated: PlanningFixture;
  try {
    validated = validatePlan(fixture);
  } catch (error) {
    return validationError(error);
  }

  let nextRequestId = 1;
  let sessionId = "";
  let expectedRevision = "";
  const sourceIds: string[] = [];
  const snapshots: Snapshot[] = [];

  const createText = encodeOperationRequest(nextRequestId, { operation: "create" });
  nextRequestId += 1;
  const created = decodeResponse(await execute(createText));
  if (!created.ok) {
    return created;
  }
  const createdResponse = created.value;
  if (createdResponse.type !== "accepted" && createdResponse.type !== "rejected") {
    return replayFailure("invalid-format");
  }
  if (createdResponse.requestId !== 1 || createdResponse.operation !== "create") {
    return replayFailure("invalid-format");
  }
  if (createdResponse.type === "rejected") {
    return replayFailure(createdResponse.code);
  }
  if (createdResponse.result.kind !== "snapshot"
    || createdResponse.result.snapshot.sessionId !== createdResponse.sessionId
    || createdResponse.result.snapshot.sessionRevision !== createdResponse.sessionRevision) {
    return replayFailure("invalid-format");
  }
  sessionId = createdResponse.sessionId;
  expectedRevision = createdResponse.sessionRevision;
  snapshots.push(createdResponse.result.snapshot);

  for (const step of validated.operations) {
    let command: OperationCommand;
    try {
      command = buildCommand(step, sessionId, expectedRevision, sourceIds);
    } catch (error) {
      return validationError(error);
    }
    const sentRequestId = nextRequestId;
    const sentOperation = command.operation;
    const requestObject = {
      type: "operation" as const,
      requestId: sentRequestId,
      command,
    };
    const validation = validateRequestValue(requestObject);
    if (!validation.ok) {
      return replayFailure(validation.code);
    }
    const requestText = encodeOperationRequest(sentRequestId, command);
    nextRequestId += 1;
    const decoded = decodeResponse(await execute(requestText));
    if (!decoded.ok) {
      return decoded;
    }
    const response = decoded.value;
    if (response.type !== "accepted" && response.type !== "rejected") {
      return replayFailure("invalid-format");
    }
    if (response.requestId !== sentRequestId || response.operation !== sentOperation) {
      return replayFailure("invalid-format");
    }
    if (response.type === "rejected") {
      return replayFailure(response.code);
    }
    if (response.sessionId !== sessionId || !("snapshot" in response.result)) {
      return replayFailure("invalid-format");
    }
    const snapshot = response.result.snapshot;
    const nextRevision = parsePositiveU64(response.sessionRevision);
    const currentRevision = parsePositiveU64(expectedRevision);
    if (snapshot.sessionId !== sessionId
      || response.sessionRevision !== snapshot.sessionRevision
      || nextRevision === null
      || currentRevision === null
      || nextRevision !== currentRevision + 1n) {
      return replayFailure("invalid-format");
    }
    try {
      if (step.operation === "declare-source") {
        sourceIds.push(latestSourceId(snapshot));
      }
    } catch (error) {
      return validationError(error);
    }
    snapshots.push(snapshot);
    sessionId = response.sessionId;
    expectedRevision = snapshot.sessionRevision;
  }
  return { ok: true, sessionId, snapshots };
}

/**
 * Defines the TypeScript projection of the canonical JSON wire protocol.
 * Request text is limited to 1,048,576 UTF-8 bytes.
 * Request IDs are safe JSON integers from 1 through 9,007,199,254,740,991.
 * Request ID tokens have no fraction or exponent.
 * Domain IDs and revisions use canonical decimal strings, separate from request IDs.
 * Unsigned decimal strings reject leading zeros, plus signs, fractions,
 * exponents, and whitespace. Positive form also rejects zero.
 * Signed form permits `0` but rejects `-0` and non-canonical forms.
 * Opaque IDs start with an ASCII letter and use only ASCII alphanumeric,
 * `.`, `_`, `:`, or `-` after it. Their length is 1 to 128 bytes.
 * Deferred revisions also reject the reserved value `latest`.
 */

/** Maximum request text size of 1,048,576 UTF-8 bytes, inclusive. */
export const MAX_REQUEST_BYTES = 1_048_576;
/** Maximum request ID of 9,007,199,254,740,991 (2^53 - 1), inclusive. */
export const MAX_REQUEST_ID = 9_007_199_254_740_991;
/**
 * Maximum unsigned 64-bit decimal value of 18,446,744,073,709,551,615,
 * inclusive.
 */
export const MAX_U64 = 18_446_744_073_709_551_615n;
/**
 * Minimum signed 64-bit decimal value of -9,223,372,036,854,775,808,
 * inclusive.
 */
export const MIN_I64 = -9_223_372_036_854_775_808n;
/**
 * Maximum signed 64-bit decimal value of 9,223,372,036,854,775,807,
 * inclusive.
 */
export const MAX_I64 = 9_223_372_036_854_775_807n;
/**
 * Maximum unsigned 32-bit JSON number of 4,294,967,295, inclusive.
 */
export const MAX_U32 = 4_294_967_295;
/** Absolute tolerance of 1e-6 for unit-vector norms and orientation axis dot products. */
export const VECTOR_TOLERANCE = 1e-6;

export type Operation =
  | "create"
  | "replace"
  | "dispose"
  | "get-current"
  | "get-output"
  | "declare-source"
  | "remove-source"
  | "declare-frame"
  | "remove-frame"
  | "declare-observation"
  | "remove-observation"
  | "set-orientation"
  | "set-gravity"
  | "set-nominal-scale"
  | "set-body-profile"
  | "set-route-boundaries";

export const OPERATIONS: readonly Operation[] = [
  "create",
  "replace",
  "dispose",
  "get-current",
  "get-output",
  "declare-source",
  "remove-source",
  "declare-frame",
  "remove-frame",
  "declare-observation",
  "remove-observation",
  "set-orientation",
  "set-gravity",
  "set-nominal-scale",
  "set-body-profile",
  "set-route-boundaries",
];

export type ErrorCode =
  | "session-exists"
  | "no-session"
  | "session-mismatch"
  | "invalid-session-id"
  | "worker-error"
  | "invalid-request"
  | "invalid-value"
  | "duplicate-request"
  | "stale-request"
  | "stale-revision"
  | "duplicate-frame"
  | "stale-frame-sequence"
  | "reference-in-use"
  | "unknown-source"
  | "released-source"
  | "unknown-frame"
  | "released-frame"
  | "unknown-observation"
  | "released-observation"
  | "unknown-revision"
  | "revision-released"
  | "source-capacity"
  | "frame-capacity"
  | "observation-capacity"
  | "id-exhausted";

export const ERROR_CODES: readonly ErrorCode[] = [
  "session-exists",
  "no-session",
  "session-mismatch",
  "invalid-session-id",
  "worker-error",
  "invalid-request",
  "invalid-value",
  "duplicate-request",
  "stale-request",
  "stale-revision",
  "duplicate-frame",
  "stale-frame-sequence",
  "reference-in-use",
  "unknown-source",
  "released-source",
  "unknown-frame",
  "released-frame",
  "unknown-observation",
  "released-observation",
  "unknown-revision",
  "revision-released",
  "source-capacity",
  "frame-capacity",
  "observation-capacity",
  "id-exhausted",
];

const ERROR_MESSAGES: Record<ErrorCode, string> = {
  "session-exists": "An analysis session is already active",
  "no-session": "No analysis session is active",
  "session-mismatch": "The session ID does not match the active session",
  "invalid-session-id": "The session ID is not a canonical positive u64 decimal",
  "worker-error": "The worker could not execute the operation",
  "invalid-request": "The request command does not match the protocol schema",
  "invalid-value": "A command value is outside its allowed domain",
  "duplicate-request": "The request ID was already used",
  "stale-request": "The request ID is below the accepted high-water mark",
  "stale-revision": "The expected session revision does not match the current revision",
  "duplicate-frame": "A frame with this source sequence is already declared",
  "stale-frame-sequence": "The frame source sequence is at or below the admitted high-water mark",
  "reference-in-use": "The record still has dependent records",
  "unknown-source": "The source was not allocated",
  "released-source": "The source was released",
  "unknown-frame": "The frame is not declared or its release history was evicted",
  "released-frame": "The frame was explicitly removed",
  "unknown-observation": "The observation was not allocated",
  "released-observation": "The observation was released",
  "unknown-revision": "The output revision number is above the current kind sequence",
  "revision-released": "The output revision was superseded",
  "source-capacity": "The maximum number of current sources is reached",
  "frame-capacity": "The maximum number of current frames is reached",
  "observation-capacity": "The maximum number of current observations is reached",
  "id-exhausted": "The next domain identifier or revision is not available",
};

export function errorMessage(code: ErrorCode): string {
  return ERROR_MESSAGES[code];
}

export type DeclarationKind =
  | "evidence"
  | "orientation"
  | "gravity"
  | "nominal-scale"
  | "body-profile"
  | "route-boundaries";

export const DECLARATION_KINDS: readonly DeclarationKind[] = [
  "evidence",
  "orientation",
  "gravity",
  "nominal-scale",
  "body-profile",
  "route-boundaries",
];

export type SourceKind = "recorded-video" | "synthetic";

/**
 * Identifies a frame by `sourceId` and source-assigned `sourceSequence`.
 * Both fields are canonical positive `u64` decimal strings.
 */
export type FrameId = {
  sourceId: string;
  sourceSequence: string;
};

/**
 * A half-open, top-left pixel region with positive `width` and `height`.
 * The sums `x + width` and `y + height` must not exceed `MAX_U32`.
 */
export type Region = {
  x: number;
  y: number;
  width: number;
  height: number;
};

/**
 * Identifies an output by `sessionId`, declaration `kind`, and positive `number`.
 * `sessionId` and `number` are canonical positive `u64` decimal strings.
 * `number` is the per-kind output revision, not the global session revision.
 */
export type RevisionId = {
  sessionId: string;
  kind: DeclarationKind;
  number: string;
};

export type SceneReference = {
  binding: "deferred";
  sceneId: string;
  revision: string;
};

export type RouteReference = {
  binding: "deferred";
  routeId: string;
  revision: string;
};

export type Vector3 = [number, number, number];

export type Orientation =
  | { status: "unknown" }
  | {
    status: "declared";
    scene: SceneReference;
    up: Vector3;
    forward: Vector3;
    origin: "user-declared";
  };

export type Gravity =
  | { status: "unknown" }
  | {
    status: "declared";
    scene: SceneReference;
    down: Vector3;
    origin: "user-declared";
  };

/**
 * A nominal-scale declaration.
 * A declared `sceneUnitsPerNominalUnit` ratio must be finite and positive.
 * The API assigns no metre or pixel unit to this ratio.
 */
export type NominalScale =
  | { status: "undeclared" }
  | {
    status: "declared";
    scene: SceneReference;
    sceneUnitsPerNominalUnit: number;
  };

export type BodyProfile =
  | { status: "undeclared" }
  | {
    status: "declared";
    scene: SceneReference;
    shoulderWidth: number;
    hipWidth: number;
    torsoLength: number;
    armReach: number;
    legReach: number;
    centerOfMassAboveHip: number;
  };

export type Contact =
  | { kind: "off-wall" }
  | { kind: "hold"; holdId: string };

export type StartLimbs = {
  leftHand: Contact[];
  rightHand: Contact[];
  leftFoot: Contact[];
  rightFoot: Contact[];
};

export type Start =
  | { status: "unresolved" }
  | { status: "declared"; limbs: StartLimbs };

export type GoalLimbs = {
  leftHand: Contact[] | null;
  rightHand: Contact[] | null;
  leftFoot: Contact[] | null;
  rightFoot: Contact[] | null;
};

export type Goal =
  | { status: "unresolved" }
  | { status: "top-out" }
  | { status: "required-supports"; limbs: GoalLimbs };

export type RouteBoundaries = {
  route: RouteReference | null;
  start: Start;
  goal: Goal;
};

export type Source = {
  sourceId: string;
  kind: SourceKind;
  name: string;
};

export type Frame = {
  frameId: FrameId;
  timestampMicroseconds: string;
  width: number;
  height: number;
};

export type Observation = {
  observationId: string;
  frameId: FrameId;
  region: Region;
};

export type Declaration =
  | {
    kind: "evidence";
    sources: Source[];
    frames: Frame[];
    observations: Observation[];
  }
  | ({ kind: "orientation" } & Orientation)
  | ({ kind: "gravity" } & Gravity)
  | ({ kind: "nominal-scale" } & NominalScale)
  | ({ kind: "body-profile" } & BodyProfile)
  | ({ kind: "route-boundaries" } & RouteBoundaries);

/**
 * A declaration output with revision ancestry metadata.
 * `revision` identifies the session, declaration kind, and per-kind number.
 * `parent` is `null` at initial revision 1 of a kind in a session. Otherwise,
 * it is the preceding same-kind `RevisionId`.
 * `declaration` contains the value for `revision.kind`.
 * Accepted client outputs are frozen and remain available to callers.
 */
export type Output = {
  revision: RevisionId;
  parent: RevisionId | null;
  declaration: Declaration;
};

/**
 * A view of six current outputs at one global `sessionRevision`.
 * `sessionId` and `sessionRevision` are canonical positive decimal strings.
 * Each output has its own per-kind output revision.
 */
export type Snapshot = {
  sessionId: string;
  sessionRevision: string;
  outputs: Output[];
};

export type AcceptedResult =
  | { kind: "snapshot"; snapshot: Snapshot }
  | { kind: "replaced"; replacedSessionId: string; snapshot: Snapshot }
  | { kind: "disposed"; disposedSessionId: string }
  | { kind: "changed"; change: DeclarationKind; snapshot: Snapshot }
  | {
    kind: "output";
    change: DeclarationKind;
    output: Output;
    snapshot: Snapshot;
  };

export type AcceptedResponse = {
  type: "accepted";
  requestId: number;
  operation: Operation;
  sessionId: string;
  sessionRevision: string;
  result: AcceptedResult;
};

export type RejectedResponse = {
  type: "rejected";
  requestId: number;
  operation: Operation | null;
  code: ErrorCode;
  message: string;
  sessionId: string | null;
  currentRevision: string | null;
};

export type ReadyResponse = { type: "ready" };
export type InitializationErrorResponse = { type: "initialization-error"; message: string };
export type WorkerResponse =
  | ReadyResponse
  | InitializationErrorResponse
  | AcceptedResponse
  | RejectedResponse;

export type OperationRequest = {
  type: "operation";
  requestId: number;
  command: OperationCommand;
};

export type OperationCommand =
  | { operation: "create" }
  | { operation: "replace"; sessionId: string; expectedRevision: string }
  | { operation: "dispose"; sessionId: string; expectedRevision: string }
  | { operation: "get-current"; sessionId: string }
  | { operation: "get-output"; sessionId: string; revision: RevisionId }
  | {
    operation: "declare-source";
    sessionId: string;
    expectedRevision: string;
    input: { kind: SourceKind; name: string };
  }
  | {
    operation: "remove-source";
    sessionId: string;
    expectedRevision: string;
    input: { sourceId: string };
  }
  | {
    operation: "declare-frame";
    sessionId: string;
    expectedRevision: string;
    input: {
      sourceId: string;
      sourceSequence: string;
      timestampMicroseconds: string;
      width: number;
      height: number;
    };
  }
  | {
    operation: "remove-frame";
    sessionId: string;
    expectedRevision: string;
    input: { frameId: FrameId };
  }
  | {
    operation: "declare-observation";
    sessionId: string;
    expectedRevision: string;
    input: { frameId: FrameId; region: Region };
  }
  | {
    operation: "remove-observation";
    sessionId: string;
    expectedRevision: string;
    input: { observationId: string };
  }
  | {
    operation: "set-orientation";
    sessionId: string;
    expectedRevision: string;
    input: Orientation;
  }
  | {
    operation: "set-gravity";
    sessionId: string;
    expectedRevision: string;
    input: Gravity;
  }
  | {
    operation: "set-nominal-scale";
    sessionId: string;
    expectedRevision: string;
    input: NominalScale;
  }
  | {
    operation: "set-body-profile";
    sessionId: string;
    expectedRevision: string;
    input: BodyProfile;
  }
  | {
    operation: "set-route-boundaries";
    sessionId: string;
    expectedRevision: string;
    input: RouteBoundaries;
  };

/** A command rejection with a wire `code` and `fatal` classification. */
export class RequestRejection {
  readonly code: ErrorCode;
  readonly fatal: boolean;

  constructor(code: ErrorCode, fatal: boolean) {
    this.code = code;
    this.fatal = fatal;
  }
}

/** A validation result. Failed results include an error `code` and `fatal` flag. */
export type RequestValidation =
  | { ok: true; request: OperationRequest }
  | { ok: false; fatal: boolean; code: ErrorCode };

/** Reports invalid worker response text or an invalid response schema. */
export class ProtocolResponseError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ProtocolResponseError";
  }
}

const textEncoder = new TextEncoder();

/** Returns `false` if `value` contains an unpaired UTF-16 surrogate. */
export function isWellFormedUnicode(value: string): boolean {
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code >= 0xD800 && code <= 0xDBFF) {
      const next = value.charCodeAt(index + 1);
      if (!(next >= 0xDC00 && next <= 0xDFFF)) {
        return false;
      }
      index += 1;
    } else if (code >= 0xDC00 && code <= 0xDFFF) {
      return false;
    }
  }
  return true;
}

function containsUnpairedSurrogate(value: unknown): boolean {
  if (typeof value === "string") {
    return !isWellFormedUnicode(value);
  }
  if (Array.isArray(value)) {
    return value.some(containsUnpairedSurrogate);
  }
  if (isRecord(value)) {
    for (const [key, item] of Object.entries(value)) {
      if (!isWellFormedUnicode(key) || containsUnpairedSurrogate(item)) {
        return true;
      }
    }
  }
  return false;
}

/**
 * Throws `TypeError` only when `value` contains an unpaired UTF-16 surrogate.
 * Otherwise, it returns without checking UTF-8 byte size or command schema.
 */
export function assertRequestEncoding(value: unknown): void {
  if (containsUnpairedSurrogate(value)) {
    throw new TypeError("invalid-request: request contains an unpaired UTF-16 surrogate");
  }
}

/** Returns the UTF-8 byte length of `value`. */
export function utf8ByteLength(value: string): number {
  return textEncoder.encode(value).length;
}

/**
 * Returns whether `value` is `0` or a canonical nonzero unsigned decimal string.
 * This check does not enforce the `u64` range.
 */
export function isCanonicalUnsigned(value: string): boolean {
  return value === "0" || /^[1-9][0-9]*$/.test(value);
}

/**
 * Returns a `bigint` from 1 through `MAX_U64`, or `null` for invalid input.
 * Input must use the canonical positive decimal form defined at module level.
 */
export function parsePositiveU64(value: unknown): bigint | null {
  if (typeof value !== "string" || !isCanonicalUnsigned(value) || value === "0") {
    return null;
  }
  const parsed = BigInt(value);
  return parsed > 0n && parsed <= MAX_U64 ? parsed : null;
}

/**
 * Returns a `bigint` from 0 through `MAX_U64`, or `null` for invalid input.
 * Input must use the canonical unsigned decimal form defined at module level.
 */
export function parseNonNegativeU64(value: unknown): bigint | null {
  if (typeof value !== "string" || !isCanonicalUnsigned(value)) {
    return null;
  }
  const parsed = BigInt(value);
  return parsed <= MAX_U64 ? parsed : null;
}

/**
 * Returns a `bigint` from `MIN_I64` through `MAX_I64`, or `null` for invalid input.
 * The parser rejects leading zeros, plus signs, `-0`, fractions, exponents,
 * whitespace, and non-string values.
 */
export function parseSignedI64(value: unknown): bigint | null {
  if (typeof value !== "string") {
    return null;
  }
  if (value !== "0" && !/^-?[1-9][0-9]*$/.test(value)) {
    return null;
  }
  const parsed = BigInt(value);
  return parsed >= MIN_I64 && parsed <= MAX_I64 ? parsed : null;
}

/**
 * Returns whether `value` uses the opaque-ID syntax defined at module level.
 * This check does not apply the deferred-revision exclusion for `latest`.
 */
export function isOpaqueIdentifier(value: unknown): value is string {
  return typeof value === "string" && /^[A-Za-z][A-Za-z0-9._:-]{0,127}$/.test(value);
}

/** Returns whether `value` is a safe integer from 1 through `MAX_REQUEST_ID`. */
export function isSafeRequestId(value: unknown): value is number {
  return typeof value === "number"
    && Number.isSafeInteger(value)
    && value >= 1
    && value <= MAX_REQUEST_ID;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasExactKeys(record: Record<string, unknown>, keys: readonly string[]): boolean {
  return Object.keys(record).length === keys.length
    && keys.every((key) => Object.hasOwn(record, key));
}

function isOperation(value: unknown): value is Operation {
  return typeof value === "string" && (OPERATIONS as readonly string[]).includes(value);
}

function isDeclarationKind(value: unknown): value is DeclarationKind {
  return typeof value === "string" && (DECLARATION_KINDS as readonly string[]).includes(value);
}

function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === "string" && (ERROR_CODES as readonly string[]).includes(value);
}

function isSourceKind(value: unknown): value is SourceKind {
  return value === "recorded-video" || value === "synthetic";
}

class WireFailure extends Error {
  readonly code: ErrorCode;
  readonly fatal: boolean;

  constructor(code: ErrorCode, fatal = false) {
    super(code);
    this.name = "WireFailure";
    this.code = code;
    this.fatal = fatal;
  }
}

function invalidRequest(fatal = false): never {
  throw new WireFailure("invalid-request", fatal);
}

function invalidSessionId(): never {
  throw new WireFailure("invalid-session-id");
}

function invalidValue(): never {
  throw new WireFailure("invalid-value");
}

function requireObject(value: unknown): Record<string, unknown> {
  if (!isRecord(value)) {
    invalidRequest();
  }
  return value;
}

function requireExactKeys(record: Record<string, unknown>, keys: readonly string[]): void {
  if (!hasExactKeys(record, keys)) {
    invalidRequest();
  }
}

function requireString(record: Record<string, unknown>, key: string): string {
  const value = record[key];
  if (typeof value !== "string") {
    invalidRequest();
  }
  return value;
}

function requireTag(record: Record<string, unknown>, key: string, expected: string): void {
  if (requireString(record, key) !== expected) {
    invalidRequest();
  }
}

function parseSessionIdValue(value: unknown): string {
  if (typeof value !== "string") {
    invalidRequest();
  }
  if (parsePositiveU64(value) === null) {
    invalidSessionId();
  }
  return value;
}

function parseSessionIdField(record: Record<string, unknown>, key: string): string {
  return parseSessionIdValue(record[key]);
}

function parsePositiveU64Field(record: Record<string, unknown>, key: string): string {
  const value = requireString(record, key);
  if (parsePositiveU64(value) === null) {
    invalidValue();
  }
  return value;
}

function parseSignedI64Field(record: Record<string, unknown>, key: string): string {
  const value = requireString(record, key);
  if (parseSignedI64(value) === null) {
    invalidValue();
  }
  return value;
}

function parseU32Value(value: unknown, positive: boolean): number {
  if (typeof value !== "number") {
    invalidRequest();
  }
  if (!Number.isFinite(value) || !Number.isInteger(value) || value < 0 || value > MAX_U32) {
    invalidValue();
  }
  if (positive && value === 0) {
    invalidValue();
  }
  return value;
}

function parseU32Field(record: Record<string, unknown>, key: string, positive: boolean): number {
  return parseU32Value(record[key], positive);
}

function parseF64Value(value: unknown): number {
  if (typeof value !== "number") {
    invalidRequest();
  }
  if (!Number.isFinite(value)) {
    invalidValue();
  }
  return value;
}

function parseF64Field(record: Record<string, unknown>, key: string): number {
  return parseF64Value(record[key]);
}

function parseVector(value: unknown): Vector3 {
  if (!Array.isArray(value)) {
    invalidRequest();
  }
  if (value.length !== 3) {
    invalidRequest();
  }
  const first = parseF64Value(value[0]);
  const second = parseF64Value(value[1]);
  const third = parseF64Value(value[2]);
  return [first, second, third];
}

function parseOpaqueIdentifier(value: unknown): string {
  if (typeof value !== "string") {
    invalidRequest();
  }
  if (!isOpaqueIdentifier(value)) {
    invalidValue();
  }
  return value;
}

function parseSceneReference(value: unknown): SceneReference {
  const record = requireObject(value);
  requireExactKeys(record, ["binding", "sceneId", "revision"]);
  requireTag(record, "binding", "deferred");
  parseOpaqueIdentifier(record.sceneId);
  if (parseOpaqueIdentifier(record.revision) === "latest") {
    invalidValue();
  }
  return value as SceneReference;
}

function parseRouteReference(value: unknown): RouteReference {
  const record = requireObject(value);
  requireExactKeys(record, ["binding", "routeId", "revision"]);
  requireTag(record, "binding", "deferred");
  parseOpaqueIdentifier(record.routeId);
  if (parseOpaqueIdentifier(record.revision) === "latest") {
    invalidValue();
  }
  return value as RouteReference;
}

function validateUnitVector(vector: Vector3): void {
  const norm = Math.sqrt(vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]);
  if (!Number.isFinite(norm) || Math.abs(norm - 1) > VECTOR_TOLERANCE) {
    invalidValue();
  }
}

function validateOrientationSemantics(orientation: Orientation): void {
  if (orientation.status === "declared") {
    validateUnitVector(orientation.up);
    validateUnitVector(orientation.forward);
    const dot = orientation.up[0] * orientation.forward[0]
      + orientation.up[1] * orientation.forward[1]
      + orientation.up[2] * orientation.forward[2];
    if (!Number.isFinite(dot) || Math.abs(dot) > VECTOR_TOLERANCE) {
      invalidValue();
    }
  }
}

function parseOrientation(record: Record<string, unknown>, declaration: boolean): Orientation {
  const prefix = declaration ? ["kind", "status"] : ["status"];
  const status = requireString(record, "status");
  if (status === "unknown") {
    requireExactKeys(record, prefix);
    return { status: "unknown" };
  }
  if (status !== "declared") {
    invalidRequest();
  }
  requireExactKeys(record, [...prefix, "scene", "up", "forward", "origin"]);
  parseSceneReference(record.scene);
  const up = parseVector(record.up);
  const forward = parseVector(record.forward);
  requireTag(record, "origin", "user-declared");
  const orientation: Orientation = {
    status: "declared",
    scene: record.scene as SceneReference,
    up,
    forward,
    origin: "user-declared",
  };
  validateOrientationSemantics(orientation);
  return orientation;
}

function parseGravity(record: Record<string, unknown>, declaration: boolean): Gravity {
  const prefix = declaration ? ["kind", "status"] : ["status"];
  const status = requireString(record, "status");
  if (status === "unknown") {
    requireExactKeys(record, prefix);
    return { status: "unknown" };
  }
  if (status !== "declared") {
    invalidRequest();
  }
  requireExactKeys(record, [...prefix, "scene", "down", "origin"]);
  parseSceneReference(record.scene);
  const down = parseVector(record.down);
  requireTag(record, "origin", "user-declared");
  validateUnitVector(down);
  return {
    status: "declared",
    scene: record.scene as SceneReference,
    down,
    origin: "user-declared",
  };
}

function parseNominalScale(record: Record<string, unknown>, declaration: boolean): NominalScale {
  const prefix = declaration ? ["kind", "status"] : ["status"];
  const status = requireString(record, "status");
  if (status === "undeclared") {
    requireExactKeys(record, prefix);
    return { status: "undeclared" };
  }
  if (status !== "declared") {
    invalidRequest();
  }
  requireExactKeys(record, [...prefix, "scene", "sceneUnitsPerNominalUnit"]);
  parseSceneReference(record.scene);
  const ratio = parseF64Field(record, "sceneUnitsPerNominalUnit");
  if (!(ratio > 0)) {
    invalidValue();
  }
  return {
    status: "declared",
    scene: record.scene as SceneReference,
    sceneUnitsPerNominalUnit: ratio,
  };
}

function parseBodyProfile(record: Record<string, unknown>, declaration: boolean): BodyProfile {
  const prefix = declaration ? ["kind", "status"] : ["status"];
  const status = requireString(record, "status");
  if (status === "undeclared") {
    requireExactKeys(record, prefix);
    return { status: "undeclared" };
  }
  if (status !== "declared") {
    invalidRequest();
  }
  requireExactKeys(record, [
    ...prefix,
    "scene",
    "shoulderWidth",
    "hipWidth",
    "torsoLength",
    "armReach",
    "legReach",
    "centerOfMassAboveHip",
  ]);
  parseSceneReference(record.scene);
  const values = [
    "shoulderWidth",
    "hipWidth",
    "torsoLength",
    "armReach",
    "legReach",
    "centerOfMassAboveHip",
  ] as const;
  const parsed = values.map((field) => {
    const value = parseF64Field(record, field);
    if (!(value > 0)) {
      invalidValue();
    }
    return value;
  });
  return {
    status: "declared",
    scene: record.scene as SceneReference,
    shoulderWidth: parsed[0],
    hipWidth: parsed[1],
    torsoLength: parsed[2],
    armReach: parsed[3],
    legReach: parsed[4],
    centerOfMassAboveHip: parsed[5],
  };
}

function contactKey(contact: Contact): string {
  return contact.kind === "off-wall" ? "off-wall" : `hold:${contact.holdId}`;
}

function parseContact(value: unknown): Contact {
  const record = requireObject(value);
  const kind = requireString(record, "kind");
  if (kind === "off-wall") {
    requireExactKeys(record, ["kind"]);
    return { kind: "off-wall" };
  }
  if (kind !== "hold") {
    invalidRequest();
  }
  requireExactKeys(record, ["kind", "holdId"]);
  parseOpaqueIdentifier(record.holdId);
  return { kind: "hold", holdId: record.holdId as string };
}

function parseContactArray(value: unknown): Contact[] {
  if (!Array.isArray(value)) {
    invalidRequest();
  }
  return value.map(parseContact);
}

function validateContactSet(contacts: Contact[]): void {
  if (contacts.length === 0) {
    invalidValue();
  }
  const seen = new Set<string>();
  for (const contact of contacts) {
    const key = contactKey(contact);
    if (seen.has(key)) {
      invalidValue();
    }
    seen.add(key);
  }
}

function parseStart(value: unknown): Start {
  const record = requireObject(value);
  const status = requireString(record, "status");
  if (status === "unresolved") {
    requireExactKeys(record, ["status"]);
    return { status: "unresolved" };
  }
  if (status !== "declared") {
    invalidRequest();
  }
  requireExactKeys(record, ["status", "limbs"]);
  const limbs = requireObject(record.limbs);
  requireExactKeys(limbs, ["leftHand", "rightHand", "leftFoot", "rightFoot"]);
  return {
    status: "declared",
    limbs: {
      leftHand: parseContactArray(limbs.leftHand),
      rightHand: parseContactArray(limbs.rightHand),
      leftFoot: parseContactArray(limbs.leftFoot),
      rightFoot: parseContactArray(limbs.rightFoot),
    },
  };
}

function parseOptionalContactArray(value: unknown): Contact[] | null {
  if (value === null) {
    return null;
  }
  return parseContactArray(value);
}

function parseGoal(value: unknown): Goal {
  const record = requireObject(value);
  const status = requireString(record, "status");
  if (status === "unresolved") {
    requireExactKeys(record, ["status"]);
    return { status: "unresolved" };
  }
  if (status === "top-out") {
    requireExactKeys(record, ["status"]);
    return { status: "top-out" };
  }
  if (status !== "required-supports") {
    invalidRequest();
  }
  requireExactKeys(record, ["status", "limbs"]);
  const limbs = requireObject(record.limbs);
  requireExactKeys(limbs, ["leftHand", "rightHand", "leftFoot", "rightFoot"]);
  return {
    status: "required-supports",
    limbs: {
      leftHand: parseOptionalContactArray(limbs.leftHand),
      rightHand: parseOptionalContactArray(limbs.rightHand),
      leftFoot: parseOptionalContactArray(limbs.leftFoot),
      rightFoot: parseOptionalContactArray(limbs.rightFoot),
    },
  };
}

function validateRouteBoundariesSemantics(boundaries: RouteBoundaries): void {
  if (boundaries.route === null) {
    if (boundaries.start.status !== "unresolved" || boundaries.goal.status !== "unresolved") {
      invalidValue();
    }
  }
  if (boundaries.start.status === "declared") {
    validateContactSet(boundaries.start.limbs.leftHand);
    validateContactSet(boundaries.start.limbs.rightHand);
    validateContactSet(boundaries.start.limbs.leftFoot);
    validateContactSet(boundaries.start.limbs.rightFoot);
  }
  if (boundaries.goal.status === "required-supports") {
    const sets = [
      boundaries.goal.limbs.leftHand,
      boundaries.goal.limbs.rightHand,
      boundaries.goal.limbs.leftFoot,
      boundaries.goal.limbs.rightFoot,
    ];
    if (sets.every((set) => set === null)) {
      invalidValue();
    }
    for (const set of sets) {
      if (set !== null) {
        validateContactSet(set);
      }
    }
  }
}

function parseRouteBoundaries(record: Record<string, unknown>, declaration: boolean): RouteBoundaries {
  requireExactKeys(
    record,
    declaration ? ["kind", "route", "start", "goal"] : ["route", "start", "goal"],
  );
  const route = record.route === null ? null : parseRouteReference(record.route);
  const start = parseStart(record.start);
  const goal = parseGoal(record.goal);
  const boundaries: RouteBoundaries = { route, start, goal };
  validateRouteBoundariesSemantics(boundaries);
  return boundaries;
}

function parseFrameIdValue(value: unknown): FrameId {
  const record = requireObject(value);
  requireExactKeys(record, ["sourceId", "sourceSequence"]);
  const sourceId = requireString(record, "sourceId");
  if (parsePositiveU64(sourceId) === null) {
    invalidValue();
  }
  const sourceSequence = requireString(record, "sourceSequence");
  if (parsePositiveU64(sourceSequence) === null) {
    invalidValue();
  }
  return { sourceId, sourceSequence };
}

function parseRegionValue(value: unknown): Region {
  const record = requireObject(value);
  requireExactKeys(record, ["x", "y", "width", "height"]);
  const x = parseU32Field(record, "x", false);
  const y = parseU32Field(record, "y", false);
  const width = parseU32Field(record, "width", true);
  const height = parseU32Field(record, "height", true);
  if (x + width > MAX_U32 || y + height > MAX_U32) {
    invalidValue();
  }
  return { x, y, width, height };
}

function parseRevisionIdValue(value: unknown): RevisionId {
  const record = requireObject(value);
  requireExactKeys(record, ["sessionId", "kind", "number"]);
  const sessionId = parseSessionIdField(record, "sessionId");
  const kind = requireString(record, "kind");
  if (!isDeclarationKind(kind)) {
    invalidRequest();
  }
  const number = requireString(record, "number");
  if (parsePositiveU64(number) === null) {
    invalidValue();
  }
  return { sessionId, kind, number };
}

function parseCommand(value: unknown): OperationCommand {
  const record = requireObject(value);
  const operation = requireString(record, "operation");
  if (!isOperation(operation)) {
    invalidRequest();
  }
  switch (operation) {
    case "create":
      requireExactKeys(record, ["operation"]);
      return { operation };
    case "replace":
    case "dispose": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
      };
    }
    case "get-current":
      requireExactKeys(record, ["operation", "sessionId"]);
      parseSessionIdField(record, "sessionId");
      return { operation, sessionId: record.sessionId as string };
    case "get-output":
      requireExactKeys(record, ["operation", "sessionId", "revision"]);
      parseSessionIdField(record, "sessionId");
      parseRevisionIdValue(record.revision);
      return {
        operation,
        sessionId: record.sessionId as string,
        revision: record.revision as RevisionId,
      };
    case "declare-source": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, ["kind", "name"]);
      const kind = requireString(input, "kind");
      if (!isSourceKind(kind)) {
        invalidRequest();
      }
      const name = requireString(input, "name");
      if (!isWellFormedUnicode(name)) {
        invalidRequest(true);
      }
      if (name.length === 0 || utf8ByteLength(name) > 256) {
        invalidValue();
      }
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: { kind, name },
      };
    }
    case "remove-source": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, ["sourceId"]);
      const sourceId = requireString(input, "sourceId");
      if (parsePositiveU64(sourceId) === null) {
        invalidValue();
      }
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: { sourceId },
      };
    }
    case "declare-frame": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, [
        "sourceId",
        "sourceSequence",
        "timestampMicroseconds",
        "width",
        "height",
      ]);
      const sourceId = requireString(input, "sourceId");
      if (parsePositiveU64(sourceId) === null) {
        invalidValue();
      }
      const sourceSequence = parsePositiveU64Field(input, "sourceSequence");
      const timestampMicroseconds = parseSignedI64Field(input, "timestampMicroseconds");
      const width = parseU32Field(input, "width", true);
      const height = parseU32Field(input, "height", true);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: { sourceId, sourceSequence, timestampMicroseconds, width, height },
      };
    }
    case "remove-frame": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, ["frameId"]);
      parseFrameIdValue(input.frameId);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: { frameId: input.frameId as FrameId },
      };
    }
    case "declare-observation": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, ["frameId", "region"]);
      parseFrameIdValue(input.frameId);
      parseRegionValue(input.region);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: {
          frameId: input.frameId as FrameId,
          region: input.region as Region,
        },
      };
    }
    case "remove-observation": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      const input = requireObject(record.input);
      requireExactKeys(input, ["observationId"]);
      const observationId = requireString(input, "observationId");
      if (parsePositiveU64(observationId) === null) {
        invalidValue();
      }
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: { observationId },
      };
    }
    case "set-orientation": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      parseOrientation(requireObject(record.input), false);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: record.input as Orientation,
      };
    }
    case "set-gravity": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      parseGravity(requireObject(record.input), false);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: record.input as Gravity,
      };
    }
    case "set-nominal-scale": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      parseNominalScale(requireObject(record.input), false);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: record.input as NominalScale,
      };
    }
    case "set-body-profile": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      parseBodyProfile(requireObject(record.input), false);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: record.input as BodyProfile,
      };
    }
    case "set-route-boundaries": {
      requireExactKeys(record, ["operation", "sessionId", "expectedRevision", "input"]);
      parseSessionIdField(record, "sessionId");
      parsePositiveU64Field(record, "expectedRevision");
      parseRouteBoundaries(requireObject(record.input), false);
      return {
        operation,
        sessionId: record.sessionId as string,
        expectedRevision: record.expectedRevision as string,
        input: record.input as RouteBoundaries,
      };
    }
  }
}

function containsNonFiniteNumber(value: unknown): boolean {
  if (typeof value === "number") {
    return !Number.isFinite(value);
  }
  if (Array.isArray(value)) {
    return value.some(containsNonFiniteNumber);
  }
  if (isRecord(value)) {
    return Object.values(value).some(containsNonFiniteNumber);
  }
  return false;
}

function readJsonStringEnd(text: string, start: number): number {
  let index = start + 1;
  while (index < text.length) {
    if (text[index] === "\\") {
      index += 2;
      continue;
    }
    if (text[index] === '"') {
      return index + 1;
    }
    index += 1;
  }
  return index;
}

function skipJsonWhitespace(text: string, start: number): number {
  let index = start;
  while (index < text.length && /\s/.test(text[index])) {
    index += 1;
  }
  return index;
}

function skipJsonValue(text: string, start: number): number {
  let index = skipJsonWhitespace(text, start);
  const first = text[index];
  if (first === '"') {
    return readJsonStringEnd(text, index);
  }
  if (first === "{" || first === "[") {
    const closing = first === "{" ? "}" : "]";
    index += 1;
    while (index < text.length) {
      index = skipJsonWhitespace(text, index);
      if (text[index] === closing) {
        return index + 1;
      }
      if (first === "{" && text[index] === '"') {
        index = readJsonStringEnd(text, index);
        index = skipJsonWhitespace(text, index);
        if (text[index] === ":") {
          index += 1;
        }
      }
      index = skipJsonValue(text, index);
      index = skipJsonWhitespace(text, index);
      if (text[index] === ",") {
        index += 1;
      }
    }
    return index;
  }
  while (index < text.length && !/[\s,\]}]/.test(text[index])) {
    index += 1;
  }
  return index;
}

function topLevelPropertyToken(text: string, property: string): string | null {
  let index = skipJsonWhitespace(text, 0);
  if (text[index] !== "{") {
    return null;
  }
  index += 1;
  let found: string | null = null;
  while (index < text.length) {
    index = skipJsonWhitespace(text, index);
    if (text[index] === "}") {
      break;
    }
    if (text[index] !== '"') {
      return null;
    }
    const keyEnd = readJsonStringEnd(text, index);
    let key: string;
    try {
      key = JSON.parse(text.slice(index, keyEnd)) as string;
    } catch {
      return null;
    }
    index = skipJsonWhitespace(text, keyEnd);
    if (text[index] !== ":") {
      return null;
    }
    index = skipJsonWhitespace(text, index + 1);
    const valueEnd = skipJsonValue(text, index);
    if (key === property) {
      found = text.slice(index, valueEnd);
    }
    index = skipJsonWhitespace(text, valueEnd);
    if (text[index] === ",") {
      index += 1;
      continue;
    }
    if (text[index] === "}") {
      break;
    }
    return null;
  }
  return found;
}

function isCanonicalJsonIntegerToken(token: string): boolean {
  return /^[1-9][0-9]*$/.test(token);
}

/**
 * Validates request JSON text and returns a `RequestValidation` result.
 * Unicode, JSON, request-ID token, and byte-limit faults return `ok: false`,
 * `code: "invalid-request"`, and `fatal: true`.
 * Other validation failures return `ok: false` with their specific `ErrorCode`
 * and `fatal` flag. These include `invalid-request`, `invalid-value`, and
 * `invalid-session-id`.
 */
export function validateRequestText(text: string): RequestValidation {
  if (!isWellFormedUnicode(text) || utf8ByteLength(text) > MAX_REQUEST_BYTES) {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  if (isRecord(value) && value.type === "operation" && isSafeRequestId(value.requestId)) {
    const token = topLevelPropertyToken(text, "requestId");
    if (token === null || !isCanonicalJsonIntegerToken(token)) {
      return { ok: false, fatal: true, code: "invalid-request" };
    }
  }
  return validateRequestValue(value);
}

/**
 * Validates a parsed request value without measuring UTF-8 request text size.
 * Failed results have `ok: false` and preserve the applicable `ErrorCode` and
 * `fatal` flag. Envelope faults use `invalid-request`; command field faults can
 * use `invalid-value` or `invalid-session-id`.
 */
export function validateRequestValue(value: unknown): RequestValidation {
  if (!isRecord(value)) {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  if (containsUnpairedSurrogate(value)) {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  if (containsNonFiniteNumber(value)) {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  if (value.type !== "operation") {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  if (!isSafeRequestId(value.requestId)) {
    return { ok: false, fatal: true, code: "invalid-request" };
  }
  try {
    requireExactKeys(value, ["type", "requestId", "command"]);
    parseCommand(value.command);
  } catch (error) {
    if (error instanceof WireFailure) {
      return { ok: false, fatal: error.fatal, code: error.code };
    }
    throw error;
  }
  return { ok: true, request: value as OperationRequest };
}

function responseFail(message: string): never {
  throw new ProtocolResponseError(message);
}

function requireResponseObject(value: unknown, label: string): Record<string, unknown> {
  if (!isRecord(value)) {
    responseFail(`${label} is not an object`);
  }
  return value;
}

function requireResponseExactKeys(
  record: Record<string, unknown>,
  keys: readonly string[],
  label: string,
): void {
  if (!hasExactKeys(record, keys)) {
    responseFail(`${label} has missing or unknown fields`);
  }
}

function responseString(record: Record<string, unknown>, key: string, label: string): string {
  const value = record[key];
  if (typeof value !== "string") {
    responseFail(`${label}.${key} is not a string`);
  }
  return value;
}

function responsePositiveU64String(
  record: Record<string, unknown>,
  key: string,
  label: string,
): string {
  const value = responseString(record, key, label);
  if (parsePositiveU64(value) === null) {
    responseFail(`${label}.${key} is not a canonical positive u64 decimal`);
  }
  return value;
}

function responseSignedI64String(
  record: Record<string, unknown>,
  key: string,
  label: string,
): string {
  const value = responseString(record, key, label);
  if (parseSignedI64(value) === null) {
    responseFail(`${label}.${key} is not a canonical signed i64 decimal`);
  }
  return value;
}

function responseU32(
  record: Record<string, unknown>,
  key: string,
  label: string,
  positive: boolean,
): number {
  const value = record[key];
  if (
    typeof value !== "number"
    || !Number.isFinite(value)
    || !Number.isInteger(value)
    || value < 0
    || value > MAX_U32
    || (positive && value === 0)
  ) {
    responseFail(`${label}.${key} is not a valid u32`);
  }
  return value;
}

function responseOpaqueString(
  record: Record<string, unknown>,
  key: string,
  label: string,
): string {
  const value = responseString(record, key, label);
  if (!isOpaqueIdentifier(value)) {
    responseFail(`${label}.${key} is not a valid opaque identifier`);
  }
  return value;
}

function responseSceneReference(value: unknown, label: string): SceneReference {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["binding", "sceneId", "revision"], label);
  if (record.binding !== "deferred") {
    responseFail(`${label}.binding is not deferred`);
  }
  responseOpaqueString(record, "sceneId", label);
  if (responseOpaqueString(record, "revision", label) === "latest") {
    responseFail(`${label}.revision is not an exact deferred revision`);
  }
  return value as SceneReference;
}

function responseRouteReference(value: unknown, label: string): RouteReference {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["binding", "routeId", "revision"], label);
  if (record.binding !== "deferred") {
    responseFail(`${label}.binding is not deferred`);
  }
  responseOpaqueString(record, "routeId", label);
  if (responseOpaqueString(record, "revision", label) === "latest") {
    responseFail(`${label}.revision is not an exact deferred revision`);
  }
  return value as RouteReference;
}

function responseVector(value: unknown, label: string): Vector3 {
  if (!Array.isArray(value) || value.length !== 3) {
    responseFail(`${label} is not a length-3 vector`);
  }
  for (const component of value) {
    if (typeof component !== "number" || !Number.isFinite(component)) {
      responseFail(`${label} has a non-finite component`);
    }
  }
  return value as Vector3;
}

function responseUnitVector(value: unknown, label: string): Vector3 {
  const vector = responseVector(value, label);
  const norm = Math.sqrt(vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]);
  if (!Number.isFinite(norm) || Math.abs(norm - 1) > VECTOR_TOLERANCE) {
    responseFail(`${label} is not a unit vector`);
  }
  return vector;
}

function responseDeclaration(value: unknown, label: string): Declaration {
  const record = requireResponseObject(value, label);
  const kind = responseString(record, "kind", label);
  if (!isDeclarationKind(kind)) {
    responseFail(`${label}.kind is not a declaration kind`);
  }
  if (kind !== "evidence") {
    try {
      switch (kind) {
        case "orientation":
          responseOrientation(record, label);
          break;
        case "gravity":
          responseGravity(record, label);
          break;
        case "nominal-scale":
          responseNominalScale(record, label);
          break;
        case "body-profile":
          responseBodyProfile(record, label);
          break;
        case "route-boundaries":
          responseRouteBoundaries(record, label);
          break;
      }
    } catch (error) {
      if (error instanceof WireFailure) {
        responseFail(`${label} is invalid: ${error.code}`);
      }
      throw error;
    }
    return value as Declaration;
  }
  requireResponseExactKeys(record, ["kind", "sources", "frames", "observations"], label);
  const sources = responseObjectArray(record.sources, `${label}.sources`);
  const sourceIds = new Set<string>();
  for (let index = 0; index < sources.length; index += 1) {
    const source = sources[index];
    const sourceLabel = `${label}.sources[${index}]`;
    requireResponseExactKeys(source, ["sourceId", "kind", "name"], sourceLabel);
    const sourceId = responsePositiveU64String(source, "sourceId", sourceLabel);
    if (!isSourceKind(source.kind)) {
      responseFail(`${sourceLabel}.kind is not a source kind`);
    }
    const name = responseString(source, "name", sourceLabel);
    if (!isWellFormedUnicode(name) || name.length === 0 || utf8ByteLength(name) > 256) {
      responseFail(`${sourceLabel}.name is invalid`);
    }
    if (sourceIds.has(sourceId)) {
      responseFail(`${sourceLabel}.sourceId is duplicated`);
    }
    sourceIds.add(sourceId);
  }
  const frames = responseObjectArray(record.frames, `${label}.frames`);
  const frameSizes = new Map<string, { width: number; height: number }>();
  for (let index = 0; index < frames.length; index += 1) {
    const frame = frames[index];
    const frameLabel = `${label}.frames[${index}]`;
    requireResponseExactKeys(
      frame,
      ["frameId", "timestampMicroseconds", "width", "height"],
      frameLabel,
    );
    const frameId = responseFrameId(frame.frameId, `${frameLabel}.frameId`);
    if (!sourceIds.has(frameId.sourceId)) {
      responseFail(`${frameLabel}.frameId.sourceId is not declared`);
    }
    responseSignedI64String(frame, "timestampMicroseconds", frameLabel);
    const width = responseU32(frame, "width", frameLabel, true);
    const height = responseU32(frame, "height", frameLabel, true);
    const key = `${frameId.sourceId}:${frameId.sourceSequence}`;
    if (frameSizes.has(key)) {
      responseFail(`${frameLabel}.frameId is duplicated`);
    }
    frameSizes.set(key, { width, height });
  }
  const observations = responseObjectArray(record.observations, `${label}.observations`);
  const observationIds = new Set<string>();
  for (let index = 0; index < observations.length; index += 1) {
    const observation = observations[index];
    const observationLabel = `${label}.observations[${index}]`;
    requireResponseExactKeys(
      observation,
      ["observationId", "frameId", "region"],
      observationLabel,
    );
    const observationId = responsePositiveU64String(observation, "observationId", observationLabel);
    if (observationIds.has(observationId)) {
      responseFail(`${observationLabel}.observationId is duplicated`);
    }
    observationIds.add(observationId);
    const frameId = responseFrameId(observation.frameId, `${observationLabel}.frameId`);
    const frameKey = `${frameId.sourceId}:${frameId.sourceSequence}`;
    const frameSize = frameSizes.get(frameKey);
    if (frameSize === undefined) {
      responseFail(`${observationLabel}.frameId is not declared`);
    }
    const region = responseRegion(observation.region, `${observationLabel}.region`);
    if (region.x + region.width > frameSize.width || region.y + region.height > frameSize.height) {
      responseFail(`${observationLabel}.region exceeds its frame`);
    }
  }
  return value as Declaration;
}

function responseObjectArray(value: unknown, label: string): Record<string, unknown>[] {
  if (!Array.isArray(value)) {
    responseFail(`${label} is not an array`);
  }
  return value.map((item, index) => requireResponseObject(item, `${label}[${index}]`));
}

function responseFrameId(value: unknown, label: string): FrameId {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["sourceId", "sourceSequence"], label);
  responsePositiveU64String(record, "sourceId", label);
  responsePositiveU64String(record, "sourceSequence", label);
  return value as FrameId;
}

function responseRegion(value: unknown, label: string): Region {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["x", "y", "width", "height"], label);
  const x = responseU32(record, "x", label, false);
  const y = responseU32(record, "y", label, false);
  const width = responseU32(record, "width", label, true);
  const height = responseU32(record, "height", label, true);
  if (x + width > MAX_U32 || y + height > MAX_U32) {
    responseFail(`${label} edge overflows u32`);
  }
  return value as Region;
}

function responseOrientation(record: Record<string, unknown>, label: string): void {
  const status = responseString(record, "status", label);
  if (status === "unknown") {
    requireResponseExactKeys(record, ["kind", "status"], label);
    return;
  }
  if (status !== "declared") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(
    record,
    ["kind", "status", "scene", "up", "forward", "origin"],
    label,
  );
  responseSceneReference(record.scene, `${label}.scene`);
  const up = responseUnitVector(record.up, `${label}.up`);
  const forward = responseUnitVector(record.forward, `${label}.forward`);
  const dot = up[0] * forward[0] + up[1] * forward[1] + up[2] * forward[2];
  if (!Number.isFinite(dot) || Math.abs(dot) > VECTOR_TOLERANCE) {
    responseFail(`${label} axes are not orthogonal`);
  }
  if (record.origin !== "user-declared") {
    responseFail(`${label}.origin is invalid`);
  }
}

function responseGravity(record: Record<string, unknown>, label: string): void {
  const status = responseString(record, "status", label);
  if (status === "unknown") {
    requireResponseExactKeys(record, ["kind", "status"], label);
    return;
  }
  if (status !== "declared") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(record, ["kind", "status", "scene", "down", "origin"], label);
  responseSceneReference(record.scene, `${label}.scene`);
  responseUnitVector(record.down, `${label}.down`);
  if (record.origin !== "user-declared") {
    responseFail(`${label}.origin is invalid`);
  }
}

function responseNominalScale(record: Record<string, unknown>, label: string): void {
  const status = responseString(record, "status", label);
  if (status === "undeclared") {
    requireResponseExactKeys(record, ["kind", "status"], label);
    return;
  }
  if (status !== "declared") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(
    record,
    ["kind", "status", "scene", "sceneUnitsPerNominalUnit"],
    label,
  );
  responseSceneReference(record.scene, `${label}.scene`);
  const ratio = record.sceneUnitsPerNominalUnit;
  if (typeof ratio !== "number" || !Number.isFinite(ratio) || !(ratio > 0)) {
    responseFail(`${label}.sceneUnitsPerNominalUnit is invalid`);
  }
}

function responseBodyProfile(record: Record<string, unknown>, label: string): void {
  const status = responseString(record, "status", label);
  if (status === "undeclared") {
    requireResponseExactKeys(record, ["kind", "status"], label);
    return;
  }
  if (status !== "declared") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(
    record,
    [
      "kind",
      "status",
      "scene",
      "shoulderWidth",
      "hipWidth",
      "torsoLength",
      "armReach",
      "legReach",
      "centerOfMassAboveHip",
    ],
    label,
  );
  responseSceneReference(record.scene, `${label}.scene`);
  for (const key of [
    "shoulderWidth",
    "hipWidth",
    "torsoLength",
    "armReach",
    "legReach",
    "centerOfMassAboveHip",
  ]) {
    const value = record[key];
    if (typeof value !== "number" || !Number.isFinite(value) || !(value > 0)) {
      responseFail(`${label}.${key} is invalid`);
    }
  }
}

function responseRouteBoundaries(record: Record<string, unknown>, label: string): void {
  try {
    requireResponseExactKeys(record, ["kind", "route", "start", "goal"], label);
    if (record.route !== null) {
      responseRouteReference(record.route, `${label}.route`);
    }
    responseStart(record.start, `${label}.start`);
    responseGoal(record.goal, `${label}.goal`);
    const boundaries = record as unknown as RouteBoundaries;
    validateRouteBoundariesSemantics(boundaries);
  } catch (error) {
    if (error instanceof WireFailure) {
      responseFail(`${label} is invalid: ${error.code}`);
    }
    throw error;
  }
}

function responseContact(value: unknown, label: string): Contact {
  const record = requireResponseObject(value, label);
  const kind = responseString(record, "kind", label);
  if (kind === "off-wall") {
    requireResponseExactKeys(record, ["kind"], label);
    return { kind: "off-wall" };
  }
  if (kind !== "hold") {
    responseFail(`${label}.kind is invalid`);
  }
  requireResponseExactKeys(record, ["kind", "holdId"], label);
  responseOpaqueString(record, "holdId", label);
  return value as Contact;
}

function responseContactArray(value: unknown, label: string): Contact[] {
  if (!Array.isArray(value)) {
    responseFail(`${label} is not an array`);
  }
  return value.map((contact, index) => responseContact(contact, `${label}[${index}]`));
}

function responseStart(value: unknown, label: string): Start {
  const record = requireResponseObject(value, label);
  const status = responseString(record, "status", label);
  if (status === "unresolved") {
    requireResponseExactKeys(record, ["status"], label);
    return value as Start;
  }
  if (status !== "declared") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(record, ["status", "limbs"], label);
  const limbs = requireResponseObject(record.limbs, `${label}.limbs`);
  requireResponseExactKeys(
    limbs,
    ["leftHand", "rightHand", "leftFoot", "rightFoot"],
    `${label}.limbs`,
  );
  for (const key of ["leftHand", "rightHand", "leftFoot", "rightFoot"]) {
    responseContactArray(limbs[key], `${label}.limbs.${key}`);
  }
  return value as Start;
}

function responseGoal(value: unknown, label: string): Goal {
  const record = requireResponseObject(value, label);
  const status = responseString(record, "status", label);
  if (status === "unresolved" || status === "top-out") {
    requireResponseExactKeys(record, ["status"], label);
    return value as Goal;
  }
  if (status !== "required-supports") {
    responseFail(`${label}.status is invalid`);
  }
  requireResponseExactKeys(record, ["status", "limbs"], label);
  const limbs = requireResponseObject(record.limbs, `${label}.limbs`);
  requireResponseExactKeys(
    limbs,
    ["leftHand", "rightHand", "leftFoot", "rightFoot"],
    `${label}.limbs`,
  );
  for (const key of ["leftHand", "rightHand", "leftFoot", "rightFoot"]) {
    const value = limbs[key];
    if (value !== null) {
      responseContactArray(value, `${label}.limbs.${key}`);
    }
  }
  return value as Goal;
}

function responseRevisionId(value: unknown, label: string): RevisionId {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["sessionId", "kind", "number"], label);
  responsePositiveU64String(record, "sessionId", label);
  const kind = responseString(record, "kind", label);
  if (!isDeclarationKind(kind)) {
    responseFail(`${label}.kind is not a declaration kind`);
  }
  responsePositiveU64String(record, "number", label);
  return value as RevisionId;
}

function responseOutput(value: unknown, label: string): Output {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["revision", "parent", "declaration"], label);
  const revision = responseRevisionId(record.revision, `${label}.revision`);
  if (record.parent !== null) {
    const parent = responseRevisionId(record.parent, `${label}.parent`);
    if (
      parent.sessionId !== revision.sessionId
      || parent.kind !== revision.kind
      || BigInt(parent.number) + 1n !== BigInt(revision.number)
    ) {
      responseFail(`${label}.parent is not the preceding same-kind revision`);
    }
  } else if (BigInt(revision.number) !== 1n) {
    responseFail(`${label}.parent is null before kind revision 1`);
  }
  const declaration = responseDeclaration(record.declaration, `${label}.declaration`);
  if (declaration.kind !== revision.kind) {
    responseFail(`${label}.declaration.kind does not match revision.kind`);
  }
  return value as Output;
}

function responseSnapshot(value: unknown, label: string): Snapshot {
  const record = requireResponseObject(value, label);
  requireResponseExactKeys(record, ["sessionId", "sessionRevision", "outputs"], label);
  const sessionId = responsePositiveU64String(record, "sessionId", label);
  responsePositiveU64String(record, "sessionRevision", label);
  if (!Array.isArray(record.outputs) || record.outputs.length !== 6) {
    responseFail(`${label}.outputs does not contain six outputs`);
  }
  for (let index = 0; index < 6; index += 1) {
    const output = responseOutput(record.outputs[index], `${label}.outputs[${index}]`);
    const expectedKind = DECLARATION_KINDS[index];
    if (output.revision.kind !== expectedKind) {
      responseFail(`${label}.outputs[${index}] is out of declaration-kind order`);
    }
    if (output.revision.sessionId !== sessionId) {
      responseFail(`${label}.outputs[${index}].revision.sessionId does not match snapshot`);
    }
  }
  return value as Snapshot;
}

function responseResult(value: unknown, label: string): AcceptedResult {
  const record = requireResponseObject(value, label);
  const kind = responseString(record, "kind", label);
  switch (kind) {
    case "snapshot":
      requireResponseExactKeys(record, ["kind", "snapshot"], label);
      responseSnapshot(record.snapshot, `${label}.snapshot`);
      return value as AcceptedResult;
    case "replaced":
      requireResponseExactKeys(record, ["kind", "replacedSessionId", "snapshot"], label);
      responsePositiveU64String(record, "replacedSessionId", label);
      responseSnapshot(record.snapshot, `${label}.snapshot`);
      return value as AcceptedResult;
    case "disposed":
      requireResponseExactKeys(record, ["kind", "disposedSessionId"], label);
      responsePositiveU64String(record, "disposedSessionId", label);
      return value as AcceptedResult;
    case "changed":
      requireResponseExactKeys(record, ["kind", "change", "snapshot"], label);
      if (!isDeclarationKind(record.change)) {
        responseFail(`${label}.change is not a declaration kind`);
      }
      responseSnapshot(record.snapshot, `${label}.snapshot`);
      return value as AcceptedResult;
    case "output": {
      requireResponseExactKeys(record, ["kind", "change", "output", "snapshot"], label);
      if (!isDeclarationKind(record.change)) {
        responseFail(`${label}.change is not a declaration kind`);
      }
      const output = responseOutput(record.output, `${label}.output`);
      const snapshot = responseSnapshot(record.snapshot, `${label}.snapshot`);
      if (output.revision.kind !== record.change) {
        responseFail(`${label}.change does not match output revision kind`);
      }
      const snapshotOutput = snapshot.outputs.find(
        (candidate) => candidate.revision.kind === record.change,
      );
      if (snapshotOutput === undefined || !deepEqual(output, snapshotOutput)) {
        responseFail(`${label}.output is not the matching current snapshot output`);
      }
      return value as AcceptedResult;
    }
    default:
      responseFail(`${label}.kind is not a result kind`);
  }
}

function deepEqual(left: unknown, right: unknown): boolean {
  if (Object.is(left, right)) {
    return true;
  }
  if (Array.isArray(left) || Array.isArray(right)) {
    if (!Array.isArray(left) || !Array.isArray(right) || left.length !== right.length) {
      return false;
    }
    return left.every((item, index) => deepEqual(item, right[index]));
  }
  if (isRecord(left) && isRecord(right)) {
    const leftKeys = Object.keys(left);
    const rightKeys = Object.keys(right);
    if (leftKeys.length !== rightKeys.length) {
      return false;
    }
    return leftKeys.every((key) => Object.hasOwn(right, key) && deepEqual(left[key], right[key]));
  }
  return false;
}

/**
 * Validates a parsed worker response and returns it.
 * Throws `ProtocolResponseError` for an invalid response value.
 */
export function decodeResponse(value: unknown): WorkerResponse {
  if (containsUnpairedSurrogate(value)) {
    responseFail("response contains an unpaired UTF-16 surrogate");
  }
  const record = requireResponseObject(value, "response");
  const type = responseString(record, "type", "response");
  if (type === "ready") {
    requireResponseExactKeys(record, ["type"], "ready response");
    return value as ReadyResponse;
  }
  if (type === "initialization-error") {
    requireResponseExactKeys(record, ["type", "message"], "initialization-error response");
    responseString(record, "message", "initialization-error response");
    return value as InitializationErrorResponse;
  }
  if (type === "rejected") {
    requireResponseExactKeys(
      record,
      [
        "type",
        "requestId",
        "operation",
        "code",
        "message",
        "sessionId",
        "currentRevision",
      ],
      "rejected response",
    );
    if (!isSafeRequestId(record.requestId)) {
      responseFail("rejected response requestId is invalid");
    }
    if (record.operation !== null && !isOperation(record.operation)) {
      responseFail("rejected response operation is invalid");
    }
    if (!isErrorCode(record.code)) {
      responseFail("rejected response code is invalid");
    }
    responseString(record, "message", "rejected response");
    const sessionId = record.sessionId;
    const currentRevision = record.currentRevision;
    if ((sessionId === null) !== (currentRevision === null)) {
      responseFail("rejected response diagnostic session fields disagree");
    }
    if (sessionId !== null) {
      if (typeof sessionId !== "string" || parsePositiveU64(sessionId) === null) {
        responseFail("rejected response sessionId is invalid");
      }
      if (
        typeof currentRevision !== "string"
        || parsePositiveU64(currentRevision) === null
      ) {
        responseFail("rejected response currentRevision is invalid");
      }
    }
    return value as RejectedResponse;
  }
  if (type !== "accepted") {
    responseFail("response type is not recognized");
  }
  requireResponseExactKeys(
    record,
    ["type", "requestId", "operation", "sessionId", "sessionRevision", "result"],
    "accepted response",
  );
  if (!isSafeRequestId(record.requestId)) {
    responseFail("accepted response requestId is invalid");
  }
  if (!isOperation(record.operation)) {
    responseFail("accepted response operation is invalid");
  }
  const sessionId = responsePositiveU64String(record, "sessionId", "accepted response");
  const sessionRevision = responsePositiveU64String(
    record,
    "sessionRevision",
    "accepted response",
  );
  const result = responseResult(record.result, "accepted response.result");
  if (result.kind === "disposed") {
    if (result.disposedSessionId !== sessionId) {
      responseFail("disposed response sessionId does not match result");
    }
  } else if (result.snapshot.sessionId !== sessionId
    || result.snapshot.sessionRevision !== sessionRevision) {
    responseFail("accepted response top-level session does not match snapshot");
  }
  return value as AcceptedResponse;
}

/**
 * Parses and validates worker response JSON text.
 * Throws `ProtocolResponseError` for non-string input, malformed JSON,
 * non-finite numbers, non-canonical request ID tokens, or invalid response values.
 */
export function parseResponseText(text: unknown): WorkerResponse {
  if (typeof text !== "string") {
    responseFail("worker response is not JSON text");
  }
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    responseFail("worker response is not valid JSON");
  }
  if (containsNonFiniteNumber(value)) {
    responseFail("worker response contains a non-finite number");
  }
  if (isRecord(value) && Object.hasOwn(value, "requestId")) {
    const token = topLevelPropertyToken(text, "requestId");
    if (token === null || !isCanonicalJsonIntegerToken(token)) {
      responseFail("worker response requestId is not a canonical JSON integer");
    }
  }
  return decodeResponse(value);
}

/**
 * Returns JSON text for an operation request envelope.
 * Throws `TypeError` if the envelope contains an unpaired UTF-16 surrogate.
 * This function does not check `MAX_REQUEST_BYTES` or validate the command schema.
 */
export function encodeOperationRequest(requestId: number, command: OperationCommand): string {
  const request: OperationRequest = { type: "operation", requestId, command };
  assertRequestEncoding(request);
  return JSON.stringify(request);
}

export function encodeReadyResponse(): string {
  return "{\"type\":\"ready\"}";
}

export function encodeInitializationErrorResponse(message: string): string {
  return JSON.stringify({ type: "initialization-error", message });
}

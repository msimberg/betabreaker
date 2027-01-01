/**
 * Defines passive caller-measured trace records and JSON validation.
 * Trace text is limited to 1,048,576 UTF-8 bytes and each log to 65,536 events.
 * Timestamps are canonical signed decimal strings in integer microseconds and
 * must be non-negative and non-decreasing. Counters and revisions use canonical
 * decimal strings. Unsigned forms reject leading zeros, plus signs, fractions,
 * exponents, and whitespace; positive forms also reject zero. Signed forms
 * reject `-0`. Trace records never replay events into session state.
 */

import {
  DECLARATION_KINDS,
  parseNonNegativeU64,
  parsePositiveU64,
  parseSignedI64,
  utf8ByteLength,
} from "./protocol.ts";
import type { DeclarationKind, RevisionId } from "./protocol.ts";

/** Trace log format version, currently 1. */
export const TRACE_FORMAT = 1;
/** Maximum trace text size of 1,048,576 UTF-8 bytes, inclusive. */
export const MAX_TRACE_BYTES = 1_048_576;
/** Maximum event count of 65,536 per trace log, inclusive. */
export const MAX_TRACE_EVENTS = 65_536;

/** Trace-related failure codes returned in result unions. */
export type TraceErrorCode =
  | "invalid-json"
  | "invalid-format"
  | "unsupported-format"
  | "unknown-field"
  | "missing-field"
  | "invalid-field"
  | "invalid-path"
  | "invalid-decimal"
  | "negative-timestamp"
  | "non-monotonic-timestamp"
  | "session-mismatch"
  | "size-limit"
  | "unavailable";

export type TraceEventKind =
  | "source-declared"
  | "frame-declared"
  | "observation-declared"
  | "declaration-changed"
  | "frame-removed";

/** Parsed caller-measured counters contain canonical non-negative decimal strings. */
export type TraceCounters = {
  admittedFrames?: string;
  droppedFrames?: string;
  queuedFrames?: string;
  supersededOutputs?: string;
};

/**
 * Caller-measured event with an integer-microsecond timestamp. Parsed timestamps
 * are non-negative and non-decreasing. Revision session IDs must match the log.
 */
export type TraceEvent = {
  kind: TraceEventKind;
  timestampMicroseconds: string;
  sessionRevision?: string;
  revision?: RevisionId;
  sourceSequence?: string;
  counters?: TraceCounters;
};

/** Defines a passive measurement log for one session. */
export type TraceLog = { format: 1; sessionId: string; events: TraceEvent[] };

/** A successful value or a failure with a machine-readable code. */
export type TraceResult<T> =
  | { ok: true; value: T }
  | { ok: false; code: TraceErrorCode };

const EVENT_KINDS: readonly TraceEventKind[] = [
  "source-declared",
  "frame-declared",
  "observation-declared",
  "declaration-changed",
  "frame-removed",
];
const EVENT_KEYS = [
  "kind",
  "timestampMicroseconds",
  "sessionRevision",
  "revision",
  "sourceSequence",
  "counters",
] as const;
const REVISION_KEYS = ["sessionId", "kind", "number"] as const;
const COUNTER_KEYS = [
  "admittedFrames",
  "droppedFrames",
  "queuedFrames",
  "supersededOutputs",
] as const;

class TraceValidationFailure extends Error {
  readonly code: TraceErrorCode;

  constructor(code: TraceErrorCode) {
    super(code);
    this.code = code;
  }
}

function fail(code: TraceErrorCode): never {
  throw new TraceValidationFailure(code);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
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

function stringField(record: Record<string, unknown>, key: string): string {
  const value = field(record, key);
  if (typeof value !== "string") {
    fail("invalid-field");
  }
  return value;
}

function positiveDecimal(value: string): bigint {
  const parsed = parsePositiveU64(value);
  if (parsed === null) {
    fail("invalid-decimal");
  }
  return parsed;
}

function nonNegativeDecimal(value: string): bigint {
  const parsed = parseNonNegativeU64(value);
  if (parsed === null) {
    fail("invalid-decimal");
  }
  return parsed;
}

function validateRevision(value: unknown, sessionId: string): RevisionId {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, REVISION_KEYS, REVISION_KEYS);
  const revisionSession = stringField(value, "sessionId");
  positiveDecimal(revisionSession);
  const kind = stringField(value, "kind");
  if (!(DECLARATION_KINDS as readonly string[]).includes(kind)) {
    fail("invalid-field");
  }
  const number = stringField(value, "number");
  positiveDecimal(number);
  if (revisionSession !== sessionId) {
    fail("session-mismatch");
  }
  return { sessionId: revisionSession, kind: kind as DeclarationKind, number };
}

function validateCounters(value: unknown): TraceCounters {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  for (const key of Object.keys(value)) {
    if (!(COUNTER_KEYS as readonly string[]).includes(key)) {
      fail("unknown-field");
    }
  }
  const counters: TraceCounters = {};
  for (const key of COUNTER_KEYS) {
    if (!Object.hasOwn(value, key)) {
      continue;
    }
    const decimal = stringField(value, key);
    nonNegativeDecimal(decimal);
    counters[key] = decimal;
  }
  return counters;
}

function validateEvent(
  value: unknown,
  sessionId: string,
  previousTimestamp: bigint | null,
): { event: TraceEvent; timestamp: bigint } {
  if (!isRecord(value)) {
    fail("invalid-field");
  }
  checkKeys(value, EVENT_KEYS, ["kind", "timestampMicroseconds"]);
  const kind = stringField(value, "kind");
  if (!(EVENT_KINDS as readonly string[]).includes(kind)) {
    fail("invalid-field");
  }
  const timestampText = stringField(value, "timestampMicroseconds");
  const timestamp = parseSignedI64(timestampText);
  if (timestamp === null) {
    fail("invalid-decimal");
  }
  if (timestamp < 0n) {
    fail("negative-timestamp");
  }
  if (previousTimestamp !== null && timestamp < previousTimestamp) {
    fail("non-monotonic-timestamp");
  }

  const event: TraceEvent = {
    kind: kind as TraceEventKind,
    timestampMicroseconds: timestampText,
  };
  if (Object.hasOwn(value, "sessionRevision")) {
    const revision = stringField(value, "sessionRevision");
    positiveDecimal(revision);
    event.sessionRevision = revision;
  }
  if (Object.hasOwn(value, "revision")) {
    event.revision = validateRevision(value.revision, sessionId);
  }
  if (Object.hasOwn(value, "sourceSequence")) {
    const sequence = stringField(value, "sourceSequence");
    positiveDecimal(sequence);
    event.sourceSequence = sequence;
  }
  if (Object.hasOwn(value, "counters")) {
    event.counters = validateCounters(value.counters);
  }
  return { event, timestamp };
}

function validateLog(value: unknown): TraceLog {
  if (!isRecord(value)) {
    fail("invalid-format");
  }
  checkKeys(value, ["format", "sessionId", "events"], ["format", "sessionId", "events"]);
  const format = field(value, "format");
  if (typeof format !== "number" || !Number.isInteger(format)) {
    fail("invalid-field");
  }
  if (format !== TRACE_FORMAT) {
    fail("unsupported-format");
  }
  const sessionId = stringField(value, "sessionId");
  positiveDecimal(sessionId);
  const inputEvents = field(value, "events");
  if (!Array.isArray(inputEvents)) {
    fail("invalid-field");
  }
  if (inputEvents.length > MAX_TRACE_EVENTS) {
    fail("size-limit");
  }
  const events: TraceEvent[] = [];
  let previousTimestamp: bigint | null = null;
  for (const inputEvent of inputEvents) {
    const validated = validateEvent(inputEvent, sessionId, previousTimestamp);
    events.push(validated.event);
    previousTimestamp = validated.timestamp;
  }
  return { format: 1, sessionId, events };
}

/**
 * Parses and validates trace JSON up to `MAX_TRACE_BYTES`. The byte cap is
 * checked before JSON parsing. Oversized text returns `size-limit`, malformed
 * JSON returns `invalid-json`, and invalid content returns its validation code.
 * Optional fields are omitted when absent.
 */
export function parseTraceLog(text: string): TraceResult<TraceLog> {
  if (utf8ByteLength(text) > MAX_TRACE_BYTES) {
    return { ok: false, code: "size-limit" };
  }
  let input: unknown;
  try {
    input = JSON.parse(text);
  } catch {
    return { ok: false, code: "invalid-json" };
  }
  try {
    return { ok: true, value: validateLog(input) };
  } catch (error) {
    if (error instanceof TraceValidationFailure) {
      return { ok: false, code: error.code };
    }
    return { ok: false, code: "invalid-field" };
  }
}

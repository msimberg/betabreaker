/**
 * Provides the worker-owning client for one analysis session.
 * The client allocates monotonic request IDs, tracks pending operations, and
 * caches one authoritative session snapshot.
 * Accepted results are recursively frozen. Operation rejections and terminal
 * failures have different promise and worker effects.
 */
import {
  MAX_REQUEST_ID,
  MAX_U64,
  assertRequestEncoding,
  errorMessage,
  encodeOperationRequest,
  parsePositiveU64,
  parseResponseText,
  type AcceptedResponse,
  type AcceptedResult,
  type BodyProfile,
  type DeclarationKind,
  type ErrorCode,
  type FrameId,
  type Gravity,
  type NominalScale,
  type Operation,
  type OperationCommand,
  type Orientation,
  type Region,
  type RevisionId,
  type RouteBoundaries,
  type Snapshot,
  type SourceKind,
  type WorkerResponse,
} from "./protocol.ts";

/** Reports an operation requested before the client is Ready. */
export class NotReadyError extends Error {
  constructor() {
    super("The analysis worker is not ready");
    this.name = "NotReadyError";
  }
}

/** Reports intentional close and rejects startup, pending, and new operations. */
export class ClientClosedError extends Error {
  constructor() {
    super("The analysis client is closed");
    this.name = "ClientClosedError";
  }
}

/** Reports a pre-Ready failure and rejects startup and pending operations. */
export class InitializationError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = "InitializationError";
  }
}

/**
 * Reports a worker protocol fault.
 * Pre-Ready faults reach callers as `InitializationError`.
 */
export class WorkerProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "WorkerProtocolError";
  }
}

/**
 * Reports one operation rejection with its wire `code`.
 * This includes `worker-error` without a worker failure.
 */
export class OperationRejectedError extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string = errorMessage(code)) {
    super(message);
    this.name = "OperationRejectedError";
    this.code = code;
  }
}

/**
 * Allocates monotonically increasing safe-integer request IDs.
 * The constructor accepts a last-issued ID from 0 through `MAX_REQUEST_ID`.
 * The default first `next` result is 1.
 */
export class RequestIdAllocator {
  private last: number;

  /** Throws `RangeError` if the start is outside 0 through `MAX_REQUEST_ID`. */
  constructor(lastRequestId = 0) {
    if (
      !Number.isSafeInteger(lastRequestId)
      || lastRequestId < 0
      || lastRequestId > MAX_REQUEST_ID
    ) {
      throw new RangeError("Request ID allocator start is out of range");
    }
    this.last = lastRequestId;
  }

  /** Returns the last issued request ID. */
  get lastIssued(): number {
    return this.last;
  }

  /**
   * Increments and returns the last issued ID.
   * Throws `OperationRejectedError("id-exhausted")` at `MAX_REQUEST_ID`.
   */
  next(): number {
    if (this.last >= MAX_REQUEST_ID) {
      throw new OperationRejectedError("id-exhausted");
    }
    this.last += 1;
    return this.last;
  }
}

export type SnapshotResult = Extract<AcceptedResult, { kind: "snapshot" }>;
export type ReplacedResult = Extract<AcceptedResult, { kind: "replaced" }>;
export type DisposedResult = Extract<AcceptedResult, { kind: "disposed" }>;
export type ChangedResult = Extract<AcceptedResult, { kind: "changed" }>;
export type OutputResult = Extract<AcceptedResult, { kind: "output" }>;

export type DeclareSourceInput = { kind: SourceKind; name: string };
export type DeclareFrameInput = {
  sourceId: string;
  sourceSequence: string;
  timestampMicroseconds: string;
  width: number;
  height: number;
};
export type DeclareObservationInput = { frameId: FrameId; region: Region };

type PendingOperation = {
  requestId: number;
  operation: Operation;
  sessionId: string | null;
  expectedRevision: bigint | null;
  revision: RevisionId | null;
  affectedKind: DeclarationKind | null;
  expectedNextKind: bigint | null;
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
};

type CachedSession = {
  snapshot: Snapshot;
  sessionId: string;
  revision: bigint;
  kindNumbers: Map<DeclarationKind, bigint>;
};

type ClientCallbacks = {
  onInitializationError?: (error: InitializationError) => void;
  onFatalError?: (error: Error) => void;
};

type PendingExpectation = {
  sessionId?: string | null;
  expectedRevisionText?: string | null;
  revision?: RevisionId | null;
  affectedKind?: DeclarationKind | null;
  expectedNextKind?: bigint | null;
};

/**
 * Owns one worker and its cached session snapshot.
 *
 * `start` returns the same startup promise on repeated calls and resolves at Ready.
 * Operation methods require Ready. They reject with `NotReadyError` while starting
 * and `ClientClosedError` after close. `readiness` reports `starting`, `ready`,
 * or `closed`.
 *
 * Accepted ordinary mutations advance the global session revision and the affected
 * output revision. Matching cached sessions provide local expected-revision checks.
 * Ordinary mutations also check global and affected-kind revision ceilings locally.
 * Accepted snapshots replace the cache atomically under the session and revision
 * checks. Results are recursively frozen. Old caller-held results remain inspectable
 * and unchanged after later operations, disposal, or replacement. Old lookups can
 * reject with `revision-released`, `unknown-revision`, `session-mismatch`, or
 * `no-session`.
 *
 * A single operation rejection, including `worker-error`, rejects only that promise.
 * Before Ready, `InitializationError` rejects startup and all pending operations,
 * terminates the worker, removes listeners, clears the cache, and invokes
 * `onInitializationError`. After Ready, a fatal error rejects all pending operations
 * with that error, terminates the worker, removes listeners, clears the cache, and
 * invokes `onFatalError`. The fatal error can be `WorkerProtocolError` or a worker
 * error.
 *
 * `close` rejects startup and pending operations with `ClientClosedError`, terminates
 * the worker, removes listeners, and invokes no error callback.
 *
 * Operations before Ready reject with `NotReadyError` before validation or
 * encoding, post no message, and consume no request ID. After Ready, local
 * revision and ceiling checks plus request-ID exhaustion reject only that
 * operation with `OperationRejectedError`, post no message, and consume no request ID.
 *
 * The pre-allocation `assertRequestEncoding(command)` check throws `TypeError`
 * only for unpaired UTF-16 surrogates. After Ready, its failure follows the fatal
 * path before request-ID allocation or posting. Request text over 1,048,576 UTF-8
 * bytes passes the local encoding check. The worker and Rust handler reject it as
 * an unidentifiable `invalid-request` fault, which follows the worker fatal path
 * and the client failure path.
 *
 * A response ID at or below `lastIssued` with no pending entry is ignored.
 * A response ID above `lastIssued` is a protocol failure. It follows the
 * initialization-error path before Ready and the fatal-runtime path after Ready.
 */
export class AnalysisClient {
  private readonly worker: Worker;
  private readonly callbacks: ClientCallbacks;
  private readonly requestIds: RequestIdAllocator;
  private readonly pending = new Map<number, PendingOperation>();
  private readonly startupPromise: Promise<void>;
  private resolveStartup!: () => void;
  private rejectStartup!: (error: unknown) => void;
  private started = false;
  private ready = false;
  private closed = false;
  private cachedSession: CachedSession | null = null;

  /** Creates a client for `worker`. The first `start` installs listeners. */
  constructor(
    worker: Worker,
    callbacks: ClientCallbacks = {},
    requestIds: RequestIdAllocator = new RequestIdAllocator(),
  ) {
    this.worker = worker;
    this.callbacks = callbacks;
    this.requestIds = requestIds;
    this.startupPromise = new Promise((resolve, reject) => {
      this.resolveStartup = resolve;
      this.rejectStartup = reject;
    });
  }

  /**
   * Returns the shared startup promise and resolves when the worker is Ready.
   * Repeated calls do not install listeners again.
   */
  start(): Promise<void> {
    if (this.started || this.closed) {
      return this.startupPromise;
    }

    this.started = true;
    this.worker.addEventListener("message", this.onMessage);
    this.worker.addEventListener("error", this.onError);
    this.worker.addEventListener("messageerror", this.onMessageError);
    return this.startupPromise;
  }

  /** Returns `starting`, `ready`, or `closed`. */
  get readiness(): "starting" | "ready" | "closed" {
    if (this.closed) {
      return "closed";
    }
    return this.ready ? "ready" : "starting";
  }

  /** Returns the frozen cached snapshot, or `null` if no session is cached. */
  get currentSession(): Snapshot | null {
    return this.cachedSession?.snapshot ?? null;
  }

  /** Returns a new session at initial global and output revisions. */
  createSession(): Promise<SnapshotResult> {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return Promise.reject(unavailable);
    }
    return this.request(
      "create",
      { operation: "create" },
      { sessionId: null, expectedRevisionText: null, affectedKind: null },
    );
  }

  /** Returns a replacement session with a fresh ID and initial revisions. */
  replaceSession(sessionId: string, expectedRevision: string): Promise<ReplacedResult> {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return Promise.reject(unavailable);
    }
    const local = this.localMutationError("replace", sessionId, expectedRevision, null);
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "replace",
      { operation: "replace", sessionId, expectedRevision },
      { sessionId, expectedRevisionText: expectedRevision, affectedKind: null },
    );
  }

  /**
   * Disposes the session.
   * Clears a matching cache only when the returned revision is not older than
   * the cached revision.
   */
  disposeSession(sessionId: string, expectedRevision: string): Promise<DisposedResult> {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return Promise.reject(unavailable);
    }
    const local = this.localMutationError("dispose", sessionId, expectedRevision, null);
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "dispose",
      { operation: "dispose", sessionId, expectedRevision },
      { sessionId, expectedRevisionText: expectedRevision, affectedKind: null },
    );
  }

  /**
   * Returns the current snapshot.
   * A matching cached session changes only for a newer revision.
   */
  getCurrent(sessionId: string): Promise<SnapshotResult> {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return Promise.reject(unavailable);
    }
    return this.request(
      "get-current",
      { operation: "get-current", sessionId },
      { sessionId, expectedRevisionText: null, affectedKind: null },
    );
  }

  /**
   * Returns the requested current output.
   * Older kind revisions reject with `revision-released`; future ones reject
   * with `unknown-revision`.
   */
  getOutput(sessionId: string, revision: RevisionId): Promise<OutputResult> {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return Promise.reject(unavailable);
    }
    const requested = { ...revision };
    return this.request(
      "get-output",
      { operation: "get-output", sessionId, revision },
      {
        sessionId,
        expectedRevisionText: null,
        revision: requested,
        affectedKind: null,
      },
    );
  }

  /** Adds a source and advances the evidence output. */
  declareSource(
    sessionId: string,
    expectedRevision: string,
    input: DeclareSourceInput,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("declare-source", sessionId, expectedRevision, "evidence");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "declare-source",
      { operation: "declare-source", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Removes a source and advances the evidence output. */
  removeSource(
    sessionId: string,
    expectedRevision: string,
    sourceId: string,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("remove-source", sessionId, expectedRevision, "evidence");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "remove-source",
      { operation: "remove-source", sessionId, expectedRevision, input: { sourceId } },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Adds a frame and advances the evidence output. */
  declareFrame(
    sessionId: string,
    expectedRevision: string,
    input: DeclareFrameInput,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("declare-frame", sessionId, expectedRevision, "evidence");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "declare-frame",
      { operation: "declare-frame", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Removes a frame and advances the evidence output. */
  removeFrame(
    sessionId: string,
    expectedRevision: string,
    frameId: FrameId,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("remove-frame", sessionId, expectedRevision, "evidence");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "remove-frame",
      { operation: "remove-frame", sessionId, expectedRevision, input: { frameId } },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Adds an observation and advances the evidence output. */
  declareObservation(
    sessionId: string,
    expectedRevision: string,
    input: DeclareObservationInput,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation(
      "declare-observation",
      sessionId,
      expectedRevision,
      "evidence",
    );
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "declare-observation",
      { operation: "declare-observation", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Removes an observation and advances the evidence output. */
  removeObservation(
    sessionId: string,
    expectedRevision: string,
    observationId: string,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation(
      "remove-observation",
      sessionId,
      expectedRevision,
      "evidence",
    );
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "remove-observation",
      { operation: "remove-observation", sessionId, expectedRevision, input: { observationId } },
      this.mutationExpectation(sessionId, expectedRevision, "evidence"),
    );
  }

  /** Sets the orientation and advances the orientation output. */
  setOrientation(
    sessionId: string,
    expectedRevision: string,
    input: Orientation,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("set-orientation", sessionId, expectedRevision, "orientation");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "set-orientation",
      { operation: "set-orientation", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "orientation"),
    );
  }

  /** Sets gravity and advances the gravity output. */
  setGravity(
    sessionId: string,
    expectedRevision: string,
    input: Gravity,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation("set-gravity", sessionId, expectedRevision, "gravity");
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "set-gravity",
      { operation: "set-gravity", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "gravity"),
    );
  }

  /** Sets the nominal scale and advances the nominal-scale output. */
  setNominalScale(
    sessionId: string,
    expectedRevision: string,
    input: NominalScale,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation(
      "set-nominal-scale",
      sessionId,
      expectedRevision,
      "nominal-scale",
    );
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "set-nominal-scale",
      { operation: "set-nominal-scale", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "nominal-scale"),
    );
  }

  /** Sets the body profile and advances the body-profile output. */
  setBodyProfile(
    sessionId: string,
    expectedRevision: string,
    input: BodyProfile,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation(
      "set-body-profile",
      sessionId,
      expectedRevision,
      "body-profile",
    );
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "set-body-profile",
      { operation: "set-body-profile", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "body-profile"),
    );
  }

  /** Sets route boundaries and advances the route-boundaries output. */
  setRouteBoundaries(
    sessionId: string,
    expectedRevision: string,
    input: RouteBoundaries,
  ): Promise<ChangedResult> {
    const local = this.prepareMutation(
      "set-route-boundaries",
      sessionId,
      expectedRevision,
      "route-boundaries",
    );
    if (local !== null) {
      return Promise.reject(local);
    }
    return this.request(
      "set-route-boundaries",
      { operation: "set-route-boundaries", sessionId, expectedRevision, input },
      this.mutationExpectation(sessionId, expectedRevision, "route-boundaries"),
    );
  }

  /**
   * Rejects startup and pending operations with `ClientClosedError`.
   * Terminates the worker without invoking error callbacks.
   */
  close(): void {
    if (this.closed) {
      return;
    }

    this.closed = true;
    this.ready = false;
    this.cachedSession = null;
    const error = new ClientClosedError();
    this.rejectPending(error);
    this.rejectStartup(error);
    this.stopWorker();
  }

  private unavailableError(): Error | null {
    if (this.closed) {
      return new ClientClosedError();
    }
    if (!this.ready) {
      return new NotReadyError();
    }
    return null;
  }

  private prepareMutation(
    operation: Operation,
    sessionId: string,
    expectedRevision: string,
    affectedKind: DeclarationKind,
  ): Error | null {
    const unavailable = this.unavailableError();
    if (unavailable !== null) {
      return unavailable;
    }
    return this.localMutationError(operation, sessionId, expectedRevision, affectedKind);
  }

  private localMutationError(
    operation: Operation,
    sessionId: string,
    expectedRevision: string,
    affectedKind: DeclarationKind | null,
  ): OperationRejectedError | null {
    const cached = this.cachedSession;
    if (cached === null || cached.sessionId !== sessionId) {
      return null;
    }
    const expected = parsePositiveU64(expectedRevision);
    if (expected === null) {
      return null;
    }
    if (expected !== cached.revision) {
      return new OperationRejectedError("stale-revision");
    }
    if (operation === "replace" || operation === "dispose" || affectedKind === null) {
      return null;
    }
    if (cached.revision >= MAX_U64) {
      return new OperationRejectedError("id-exhausted");
    }
    const kindNumber = cached.kindNumbers.get(affectedKind);
    if (kindNumber !== undefined && kindNumber >= MAX_U64) {
      return new OperationRejectedError("id-exhausted");
    }
    return null;
  }

  private mutationExpectation(
    sessionId: string,
    expectedRevision: string,
    affectedKind: DeclarationKind,
  ): PendingExpectation {
    const cached = this.cachedSession;
    const expected = parsePositiveU64(expectedRevision);
    const matching = cached !== null
      && cached.sessionId === sessionId
      && expected !== null
      && expected === cached.revision
      ? cached
      : null;
    const priorKindNumber = matching?.kindNumbers.get(affectedKind);
    return {
      sessionId,
      expectedRevisionText: expectedRevision,
      affectedKind,
      expectedNextKind: matching !== null && priorKindNumber !== undefined
        ? priorKindNumber + 1n
        : null,
    };
  }

  private request<T>(
    operation: Operation,
    command: OperationCommand,
    expectation: PendingExpectation,
  ): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      try {
        assertRequestEncoding(command);
      } catch (error) {
        const failure = asError(error);
        this.fail(failure);
        reject(failure);
        return;
      }
      let requestId: number;
      try {
        requestId = this.requestIds.next();
      } catch (error) {
        reject(error);
        return;
      }
      const expectedRevision = expectation.expectedRevisionText === undefined
        || expectation.expectedRevisionText === null
        ? null
        : parsePositiveU64(expectation.expectedRevisionText);
      const expectedNextKind = expectation.expectedNextKind ?? null;
      const pending: PendingOperation = {
        requestId,
        operation,
        sessionId: expectation.sessionId ?? null,
        expectedRevision,
        revision: expectation.revision ?? null,
        affectedKind: expectation.affectedKind ?? null,
        expectedNextKind,
        resolve: (value) => resolve(value as T),
        reject,
      };
      this.pending.set(requestId, pending);
      try {
        this.worker.postMessage(encodeOperationRequest(requestId, command));
      } catch (error) {
        this.fail(asError(error));
      }
    });
  }

  private readonly onMessage = (event: MessageEvent<unknown>): void => {
    if (this.closed) {
      return;
    }

    let response: WorkerResponse;
    try {
      response = parseResponseText(event.data);
    } catch (error) {
      this.protocolFailure(error instanceof Error ? error.message : String(error));
      return;
    }

    if (response.type === "ready") {
      if (this.ready) {
        this.protocolFailure("The worker sent Ready more than once");
        return;
      }
      this.ready = true;
      this.resolveStartup();
      return;
    }

    if (response.type === "initialization-error") {
      if (this.ready) {
        this.protocolFailure("The worker sent an invalid initialization response");
        return;
      }
      this.failInitialization(new InitializationError(response.message));
      return;
    }

    if (response.requestId > this.requestIds.lastIssued) {
      this.protocolFailure("The worker sent a response for a future request");
      return;
    }

    const pending = this.pending.get(response.requestId);
    if (pending === undefined) {
      return;
    }

    if (response.type === "rejected") {
      this.pending.delete(response.requestId);
      pending.reject(new OperationRejectedError(response.code, response.message));
      return;
    }

    deepFreeze(response);
    const correlationError = this.correlateAndUpdate(pending, response);
    if (correlationError !== null) {
      this.protocolFailure(correlationError);
      return;
    }
    this.pending.delete(response.requestId);
    pending.resolve(response.result);
  };

  private correlateAndUpdate(
    pending: PendingOperation,
    response: AcceptedResponse,
  ): string | null {
    if (response.operation !== pending.operation) {
      return "The worker response does not match its operation";
    }
    const result = response.result;
    switch (pending.operation) {
      case "create": {
        if (result.kind !== "snapshot") {
          return "The create result kind is invalid";
        }
        if (
          response.sessionId !== result.snapshot.sessionId
          || response.sessionRevision !== result.snapshot.sessionRevision
        ) {
          return "The create snapshot does not match the response envelope";
        }
        if (!isInitialSnapshot(result.snapshot)) {
          return "The created session is not at initial revisions";
        }
        if (this.cachedSession === null) {
          this.installSnapshot(result.snapshot);
        }
        return null;
      }
      case "replace": {
        if (result.kind !== "replaced") {
          return "The replace result kind is invalid";
        }
        if (pending.sessionId === null || result.replacedSessionId !== pending.sessionId) {
          return "The replaced session ID does not match the request";
        }
        const oldSession = parsePositiveU64(pending.sessionId);
        const newSession = parsePositiveU64(result.snapshot.sessionId);
        if (
          oldSession === null
          || newSession === null
          || newSession <= oldSession
          || response.sessionId !== result.snapshot.sessionId
          || response.sessionRevision !== result.snapshot.sessionRevision
        ) {
          return "The replacement session identity is invalid";
        }
        if (!isInitialSnapshot(result.snapshot)) {
          return "The replacement session is not at initial revisions";
        }
        if (
          this.cachedSession !== null
          && this.cachedSession.sessionId === pending.sessionId
        ) {
          this.installSnapshot(result.snapshot);
        }
        return null;
      }
      case "dispose": {
        if (result.kind !== "disposed") {
          return "The dispose result kind is invalid";
        }
        if (
          pending.sessionId === null
          || pending.expectedRevision === null
          || result.disposedSessionId !== pending.sessionId
          || response.sessionId !== pending.sessionId
        ) {
          return "The disposed session ID does not match the request";
        }
        const returnedRevision = parsePositiveU64(response.sessionRevision);
        if (returnedRevision === null || returnedRevision !== pending.expectedRevision) {
          return "The disposed session revision does not match the expected revision";
        }
        if (
          this.cachedSession !== null
          && this.cachedSession.sessionId === pending.sessionId
          && returnedRevision >= this.cachedSession.revision
        ) {
          this.cachedSession = null;
        }
        return null;
      }
      case "get-current": {
        if (result.kind !== "snapshot") {
          return "The get-current result kind is invalid";
        }
        if (
          pending.sessionId === null
          || response.sessionId !== pending.sessionId
          || result.snapshot.sessionId !== pending.sessionId
        ) {
          return "The current snapshot session does not match the request";
        }
        this.installIfNewerActive(result.snapshot);
        return null;
      }
      case "get-output": {
        if (result.kind !== "output") {
          return "The get-output result kind is invalid";
        }
        const requested = pending.revision;
        if (
          pending.sessionId === null
          || requested === null
          || response.sessionId !== pending.sessionId
          || result.snapshot.sessionId !== pending.sessionId
          || result.change !== requested.kind
          || result.output.revision.sessionId !== requested.sessionId
          || result.output.revision.kind !== requested.kind
          || result.output.revision.number !== requested.number
        ) {
          return "The returned output revision does not match the request";
        }
        this.installIfNewerActive(result.snapshot);
        return null;
      }
      default: {
        if (result.kind !== "changed") {
          return "The mutation result kind is invalid";
        }
        if (
          pending.sessionId === null
          || pending.affectedKind === null
          || pending.expectedRevision === null
          || result.change !== pending.affectedKind
          || response.sessionId !== pending.sessionId
          || result.snapshot.sessionId !== pending.sessionId
        ) {
          return "The changed snapshot does not match the request";
        }
        const returnedGlobal = parsePositiveU64(result.snapshot.sessionRevision);
        if (
          returnedGlobal === null
          || returnedGlobal !== pending.expectedRevision + 1n
        ) {
          return "The changed snapshot global revision does not match the request";
        }
        const affected = result.snapshot.outputs.find(
          (output) => output.revision.kind === pending.affectedKind,
        );
        if (
          affected === undefined
          || (pending.expectedNextKind !== null
            && BigInt(affected.revision.number) !== pending.expectedNextKind)
        ) {
          return "The changed output kind revision does not match the request";
        }
        this.installIfNewerActive(result.snapshot);
        return null;
      }
    }
  }

  private installIfNewerActive(snapshot: Snapshot): void {
    const cached = this.cachedSession;
    if (
      cached === null
      || cached.sessionId !== snapshot.sessionId
      || BigInt(snapshot.sessionRevision) <= cached.revision
    ) {
      return;
    }
    this.installSnapshot(snapshot);
  }

  private installSnapshot(snapshot: Snapshot): void {
    const kindNumbers = new Map<DeclarationKind, bigint>();
    for (const output of snapshot.outputs) {
      kindNumbers.set(output.revision.kind, BigInt(output.revision.number));
    }
    this.cachedSession = {
      snapshot,
      sessionId: snapshot.sessionId,
      revision: BigInt(snapshot.sessionRevision),
      kindNumbers,
    };
  }

  private readonly onError = (event: ErrorEvent): void => {
    const error = new Error(event.message || "The analysis worker failed", {
      cause: event.error,
    });
    this.fail(error);
  };

  private readonly onMessageError = (event: MessageEvent<unknown>): void => {
    this.fail(new Error("The analysis worker message could not be read", { cause: event }));
  };

  private protocolFailure(message: string): void {
    this.fail(new WorkerProtocolError(message));
  }

  private fail(error: Error): void {
    if (this.closed) {
      return;
    }
    if (this.ready) {
      this.failRuntime(error);
      return;
    }

    const initializationError = new InitializationError(error.message, { cause: error });
    this.failInitialization(initializationError);
  }

  private failInitialization(error: InitializationError): void {
    if (this.closed) {
      return;
    }

    this.closed = true;
    this.ready = false;
    this.cachedSession = null;
    this.rejectPending(error);
    this.rejectStartup(error);
    this.stopWorker();
    this.callbacks.onInitializationError?.(error);
  }

  private failRuntime(error: Error): void {
    if (this.closed) {
      return;
    }

    this.closed = true;
    this.ready = false;
    this.cachedSession = null;
    this.rejectPending(error);
    this.stopWorker();
    this.callbacks.onFatalError?.(error);
  }

  private rejectPending(error: unknown): void {
    const pending = [...this.pending.values()];
    this.pending.clear();
    for (const operation of pending) {
      operation.reject(error);
    }
  }

  private stopWorker(): void {
    this.worker.removeEventListener("message", this.onMessage);
    this.worker.removeEventListener("error", this.onError);
    this.worker.removeEventListener("messageerror", this.onMessageError);
    this.worker.terminate();
  }
}

function isInitialSnapshot(snapshot: Snapshot): boolean {
  if (snapshot.sessionRevision !== "1") {
    return false;
  }
  return snapshot.outputs.every(
    (output) => output.revision.number === "1" && output.parent === null,
  );
}

function deepFreeze<T>(value: T): T {
  if (value === null || typeof value !== "object" || Object.isFrozen(value)) {
    return value;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      deepFreeze(item);
    }
  } else {
    for (const key of Object.keys(value)) {
      deepFreeze((value as Record<string, unknown>)[key]);
    }
  }
  return Object.freeze(value);
}

function asError(error: unknown): Error {
  return error instanceof Error ? error : new Error(String(error));
}

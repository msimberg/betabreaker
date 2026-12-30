import type {
  AdapterErrorCode,
  CreateRequest,
  DisposeRequest,
  WorkerRequest,
  WorkerResponse,
} from "./protocol.ts";

export class NotReadyError extends Error {
  constructor() {
    super("The analysis worker is not ready");
    this.name = "NotReadyError";
  }
}

export class ClientClosedError extends Error {
  constructor() {
    super("The analysis client is closed");
    this.name = "ClientClosedError";
  }
}

export class InitializationError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = "InitializationError";
  }
}

export class WorkerProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "WorkerProtocolError";
  }
}

export class OperationRejectedError extends Error {
  readonly code: AdapterErrorCode | "worker-error";

  constructor(code: AdapterErrorCode | "worker-error", message: string) {
    super(message);
    this.name = "OperationRejectedError";
    this.code = code;
  }
}

type PendingOperation = {
  operation: "create" | "dispose";
  sessionId?: string;
  resolve: (sessionId: string) => void;
  reject: (error: unknown) => void;
};

type ClientCallbacks = {
  onInitializationError?: (error: InitializationError) => void;
  onFatalError?: (error: Error) => void;
};

type CreateResponse = Extract<WorkerResponse, { type: "created" }>;
type DisposeResponse = Extract<WorkerResponse, { type: "disposed" }>;
type Rejection = Extract<WorkerResponse, { type: "rejected" }>;

export class AnalysisClient {
  private readonly worker: Worker;
  private readonly callbacks: ClientCallbacks;
  private readonly pending = new Map<number, PendingOperation>();
  private readonly startupPromise: Promise<void>;
  private resolveStartup!: () => void;
  private rejectStartup!: (error: unknown) => void;
  private started = false;
  private ready = false;
  private closed = false;
  private lastRequestId = 0;

  constructor(worker: Worker, callbacks: ClientCallbacks = {}) {
    this.worker = worker;
    this.callbacks = callbacks;
    this.startupPromise = new Promise((resolve, reject) => {
      this.resolveStartup = resolve;
      this.rejectStartup = reject;
    });
  }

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

  get readiness(): "starting" | "ready" | "closed" {
    if (this.closed) {
      return "closed";
    }
    return this.ready ? "ready" : "starting";
  }

  createSession(): Promise<string> {
    if (this.closed) {
      return Promise.reject(new ClientClosedError());
    }
    if (!this.ready) {
      return Promise.reject(new NotReadyError());
    }

    return this.request("create");
  }

  disposeSession(sessionId: string): Promise<void> {
    if (this.closed) {
      return Promise.reject(new ClientClosedError());
    }
    if (!this.ready) {
      return Promise.reject(new NotReadyError());
    }

    return this.request("dispose", sessionId).then(() => undefined);
  }

  close(): void {
    if (this.closed) {
      return;
    }

    this.closed = true;
    this.ready = false;
    const error = new ClientClosedError();
    this.rejectPending(error);
    this.rejectStartup(error);
    this.stopWorker();
  }

  private request(operation: "create", sessionId?: never): Promise<string>;
  private request(operation: "dispose", sessionId: string): Promise<string>;
  private request(operation: "create" | "dispose", sessionId?: string): Promise<string> {
    return new Promise((resolve, reject) => {
      const requestId = this.lastRequestId + 1;
      if (!Number.isSafeInteger(requestId)) {
        reject(new Error("Request ID space exhausted"));
        return;
      }

      this.lastRequestId = requestId;
      this.pending.set(requestId, { operation, sessionId, resolve, reject });
      const request: WorkerRequest = operation === "create"
        ? ({ type: "create", requestId } satisfies CreateRequest)
        : ({ type: "dispose", requestId, sessionId: sessionId! } satisfies DisposeRequest);

      try {
        this.worker.postMessage(request);
      } catch (error) {
        this.fail(asError(error));
      }
    });
  }

  private readonly onMessage = (event: MessageEvent<unknown>): void => {
    if (this.closed) {
      return;
    }

    const message = event.data;
    if (!isRecord(message) || typeof message.type !== "string") {
      this.protocolFailure("The worker sent a response without a valid type");
      return;
    }

    if (message.type === "ready") {
      if (this.ready) {
        this.protocolFailure("The worker sent Ready more than once");
        return;
      }
      this.ready = true;
      this.resolveStartup();
      return;
    }

    if (message.type === "initialization-error") {
      if (this.ready || typeof message.message !== "string") {
        this.protocolFailure("The worker sent an invalid initialization response");
        return;
      }
      this.failInitialization(new InitializationError(message.message));
      return;
    }

    if (!isOperationResponse(message.type)) {
      this.protocolFailure(`The worker sent unexpected response type ${message.type}`);
      return;
    }

    const requestId = message.requestId;
    if (!isRequestId(requestId)) {
      this.protocolFailure("The worker sent an invalid request ID");
      return;
    }
    if (requestId > this.lastRequestId) {
      this.protocolFailure("The worker sent a response for a future request");
      return;
    }

    const pending = this.pending.get(requestId);
    if (pending === undefined) {
      return;
    }

    const response = message as unknown as CreateResponse | DisposeResponse | Rejection;
    if (response.type === "rejected") {
      if (!isRejectionCode(response.code) || typeof response.message !== "string") {
        this.protocolFailure("The worker sent an invalid rejection");
        return;
      }
      this.pending.delete(requestId);
      pending.reject(new OperationRejectedError(response.code, response.message));
      return;
    }

    if (response.type !== `${pending.operation}d` || typeof response.sessionId !== "string") {
      this.protocolFailure("The worker response does not match its operation");
      return;
    }
    if (pending.operation === "dispose" && response.sessionId !== pending.sessionId) {
      this.protocolFailure("The worker response does not match the disposed session");
      return;
    }

    this.pending.delete(requestId);
    pending.resolve(response.sessionId);
  };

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

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isRequestId(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value > 0;
}

function isOperationResponse(
  type: string,
): type is "created" | "disposed" | "rejected" {
  return type === "created" || type === "disposed" || type === "rejected";
}

function isRejectionCode(value: unknown): value is AdapterErrorCode | "worker-error" {
  return value === "session-exists"
    || value === "no-session"
    || value === "session-mismatch"
    || value === "invalid-session-id"
    || value === "worker-error";
}

function asError(error: unknown): Error {
  return error instanceof Error ? error : new Error(String(error));
}

export type RequestId = number;
export type SessionId = string;

export type CreateRequest = {
  type: "create";
  requestId: RequestId;
};

export type DisposeRequest = {
  type: "dispose";
  requestId: RequestId;
  sessionId: SessionId;
};

export type WorkerRequest = CreateRequest | DisposeRequest;

export type ReadyResponse = {
  type: "ready";
};

export type InitializationErrorResponse = {
  type: "initialization-error";
  message: string;
};

export type CreatedResponse = {
  type: "created";
  requestId: RequestId;
  sessionId: SessionId;
};

export type DisposedResponse = {
  type: "disposed";
  requestId: RequestId;
  sessionId: SessionId;
};

export type AdapterErrorCode =
  | "session-exists"
  | "no-session"
  | "session-mismatch"
  | "invalid-session-id";

export type RejectedResponse = {
  type: "rejected";
  requestId: RequestId;
  code: AdapterErrorCode | "worker-error";
  message: string;
};

export type WorkerResponse =
  | ReadyResponse
  | InitializationErrorResponse
  | CreatedResponse
  | DisposedResponse
  | RejectedResponse;

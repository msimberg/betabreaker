import type * as AnalysisWasm from "../../build/wasm/analysis.js";
import type {
  AdapterErrorCode,
  WorkerRequest,
  WorkerResponse,
} from "./protocol.ts";

const workerScope = self as unknown as DedicatedWorkerGlobalScope;

void initialize();

async function initialize(): Promise<void> {
  try {
    const generatedModuleUrl = "/analysis.js";
    const wasm = await import(/* @vite-ignore */ generatedModuleUrl) as typeof AnalysisWasm;
    await wasm.default({ module_or_path: "/analysis_bg.wasm" });
    const owner = new wasm.AnalysisOwner();

    workerScope.addEventListener("message", (event: MessageEvent<WorkerRequest>) => {
      handleRequest(owner, event.data);
    });
    postResponse({ type: "ready" });
  } catch (error) {
    postResponse({ type: "initialization-error", message: errorMessage(error) });
  }
}

function handleRequest(owner: InstanceType<typeof AnalysisWasm.AnalysisOwner>, request: WorkerRequest): void {
  const requestId = request.requestId;
  try {
    if (request.type === "create") {
      postResponse({ type: "created", requestId, sessionId: owner.create() });
      return;
    }
    if (request.type === "dispose") {
      owner.dispose(request.sessionId);
      postResponse({ type: "disposed", requestId, sessionId: request.sessionId });
      return;
    }
    throw new TypeError("Unknown analysis request");
  } catch (error) {
    postResponse({
      type: "rejected",
      requestId,
      code: rejectionCode(error),
      message: errorMessage(error),
    });
  }
}

function rejectionCode(error: unknown): AdapterErrorCode | "worker-error" {
  if (
    error === "session-exists"
    || error === "no-session"
    || error === "session-mismatch"
    || error === "invalid-session-id"
  ) {
    return error;
  }
  return "worker-error";
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function postResponse(response: WorkerResponse): void {
  workerScope.postMessage(response);
}

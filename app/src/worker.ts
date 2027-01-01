/**
 * Loads the generated web-target WASM module and constructs one `AnalysisOwner`.
 * Posts `ready` JSON text after initialization or an `initialization-error`
 * response after startup failure.
 * Accepts JSON text requests only. Non-string input throws `TypeError`.
 * Delegates request strings to `AnalysisOwner.handle`.
 * Unexpected adapter exceptions for envelopes with `type: "operation"` and a safe
 * request ID become nonfatal correlated `worker-error` rejections.
 * Adapter `invalid-request` faults and unidentifiable envelope faults escape to
 * the worker fatal error path.
 */
import type * as AnalysisWasm from "../../build/wasm/analysis.js";
import {
  OPERATIONS,
  encodeInitializationErrorResponse,
  encodeReadyResponse,
  errorMessage,
  isSafeRequestId,
} from "./protocol.ts";

const workerScope = self as unknown as DedicatedWorkerGlobalScope;

void initialize();

async function initialize(): Promise<void> {
  try {
    const wasm = await loadGeneratedModule();
    await wasm.default({ module_or_path: "/analysis_bg.wasm" });
    const owner = new wasm.AnalysisOwner();

    workerScope.addEventListener("message", (event: MessageEvent<unknown>) => {
      handleRequest(owner, event.data);
    });
    workerScope.postMessage(encodeReadyResponse());
  } catch (error) {
    workerScope.postMessage(encodeInitializationErrorResponse(describeError(error)));
  }
}

async function loadGeneratedModule(): Promise<typeof AnalysisWasm> {
  const response = await fetch("/analysis.js");
  if (!response.ok) {
    throw new Error(`Generated module request failed with status ${response.status}`);
  }

  const moduleUrl = URL.createObjectURL(await response.blob());
  try {
    return await import(/* @vite-ignore */ moduleUrl) as typeof AnalysisWasm;
  } finally {
    URL.revokeObjectURL(moduleUrl);
  }
}

function handleRequest(
  owner: InstanceType<typeof AnalysisWasm.AnalysisOwner>,
  data: unknown,
): void {
  if (typeof data !== "string") {
    throw new TypeError("The analysis worker accepts JSON text requests only");
  }
  try {
    const response = owner.handle(data);
    workerScope.postMessage(response);
  } catch (error) {
    if (thrownCode(error) === "invalid-request") {
      throw error;
    }
    const rejection = workerErrorResponse(data, error);
    if (rejection === null) {
      throw error;
    }
    workerScope.postMessage(rejection);
  }
}

function workerErrorResponse(requestText: string, error: unknown): string | null {
  let value: unknown;
  try {
    value = JSON.parse(requestText);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  const record = value as Record<string, unknown>;
  if (record.type !== "operation" || !isSafeRequestId(record.requestId)) {
    return null;
  }
  let operation: string | null = null;
  const command = record.command;
  if (typeof command === "object" && command !== null && !Array.isArray(command)) {
    const candidate = (command as Record<string, unknown>).operation;
    if (typeof candidate === "string" && (OPERATIONS as readonly string[]).includes(candidate)) {
      operation = candidate;
    }
  }
  return JSON.stringify({
    type: "rejected",
    requestId: record.requestId,
    operation,
    code: "worker-error",
    message: errorMessage("worker-error"),
    sessionId: null,
    currentRevision: null,
  });
}

function thrownCode(error: unknown): string | undefined {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return undefined;
}

function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

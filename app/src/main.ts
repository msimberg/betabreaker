/**
 * Browser entry module with one module Web Worker and one exported client.
 * Wires the DOM status and session display.
 * Starts the client by module side effect.
 */
import {
  AnalysisClient,
  ClientClosedError,
  NotReadyError,
  OperationRejectedError,
} from "./analysis-client.ts";

const status = requiredElement<HTMLParagraphElement>("status");
const session = requiredElement<HTMLParagraphElement>("session");
const errorText = requiredElement<HTMLParagraphElement>("error");
const createButton = requiredElement<HTMLButtonElement>("create");
const disposeButton = requiredElement<HTMLButtonElement>("dispose");

let currentSessionId: string | null = null;
let currentRevision: string | null = null;
let operationPending = false;
let terminal = false;
let hostReady = false;
let notReadyErrorVisible = false;

/**
 * Singleton client for page scripts and browser tests.
 * The module starts it by side effect. For `persisted === true` (back-forward
 * cache), the `pagehide` handler leaves the client, worker, and cached session
 * unchanged. For `persisted === false`, `close` rejects startup and pending
 * operations with `ClientClosedError`, clears the cache, terminates the worker,
 * and removes listeners without error callbacks. It sends no dispose request.
 */
export const analysisClient = new AnalysisClient(new Worker(new URL("./worker.ts", import.meta.url), {
  type: "module",
  name: "analysis",
}), {
  onInitializationError(error) {
    showTerminalError("initialization-error", `Initialization error: ${error.message}`);
  },
  onFatalError(error) {
    currentSessionId = null;
    currentRevision = null;
    showTerminalError("fatal-runtime", `Fatal runtime error: ${error.message}`);
  },
});
createButton.addEventListener("click", () => {
  void runOperation(async () => {
    const result = await analysisClient.createSession();
    currentSessionId = result.snapshot.sessionId;
    currentRevision = result.snapshot.sessionRevision;
  });
});

disposeButton.addEventListener("click", () => {
  if (currentSessionId === null || currentRevision === null) {
    return;
  }
  const sessionId = currentSessionId;
  const expectedRevision = currentRevision;
  void runOperation(async () => {
    await analysisClient.disposeSession(sessionId, expectedRevision);
    currentSessionId = null;
    currentRevision = null;
  });
});

globalThis.addEventListener("pagehide", (event: PageTransitionEvent) => {
  if (!event.persisted) {
    analysisClient.close();
  }
});

render();
void analysisClient.start().then(updateStartupState, updateStartupState);
function updateStartupState(): void {
  if (terminal) {
    return;
  }
  if (analysisClient.readiness !== "ready") {
    showTerminalError("closed", describeError(new ClientClosedError()));
    return;
  }

  hostReady = true;
  if (notReadyErrorVisible) {
    notReadyErrorVisible = false;
    errorText.textContent = "";
  }
  render();
}

async function runOperation(operation: () => Promise<void>): Promise<void> {
  if (operationPending || terminal) {
    return;
  }

  operationPending = true;
  errorText.textContent = "";
  render();
  try {
    await operation();
  } catch (error) {
    if (terminal) {
      return;
    }
    if (error instanceof OperationRejectedError) {
      errorText.textContent = `${error.code}: ${error.message}`;
    } else if (error instanceof NotReadyError && analysisClient.readiness === "starting") {
      notReadyErrorVisible = true;
      errorText.textContent = describeError(error);
    } else {
      if (error instanceof ClientClosedError) {
        currentSessionId = null;
        currentRevision = null;
      }
      showTerminalError(
        error instanceof ClientClosedError ? "closed" : "operation-unavailable",
        describeError(error),
      );
    }
  } finally {
    operationPending = false;
    render();
  }
}

function showTerminalError(state: string, message: string): void {
  terminal = true;
  hostReady = false;
  notReadyErrorVisible = false;
  status.dataset.state = state;
  status.textContent = message;
  errorText.textContent = "";
  render();
}

function describeError(error: unknown): string {
  return error instanceof Error ? `${error.name}: ${error.message}` : String(error);
}

function render(): void {
  if (!terminal) {
    if (!hostReady) {
      status.dataset.state = "loading";
      status.textContent = "Loading";
    } else if (currentSessionId === null) {
      status.dataset.state = "ready";
      status.textContent = "Ready";
    } else {
      status.dataset.state = "session";
      status.textContent = "Session created";
    }
  }

  session.textContent = currentSessionId === null
    ? "No session"
    : `Session ID: ${currentSessionId}`;
  createButton.disabled = terminal || operationPending || !hostReady;
  disposeButton.disabled = terminal
    || operationPending
    || !hostReady
    || currentSessionId === null
    || currentRevision === null;
}

function requiredElement<ElementType extends HTMLElement>(id: string): ElementType {
  const element = document.getElementById(id);
  if (element === null) {
    throw new Error(`Missing element ${id}`);
  }
  return element as ElementType;
}

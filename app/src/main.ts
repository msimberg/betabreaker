import { AnalysisClient, OperationRejectedError } from "./analysis-client.ts";

const status = requiredElement<HTMLParagraphElement>("status");
const session = requiredElement<HTMLParagraphElement>("session");
const errorText = requiredElement<HTMLParagraphElement>("error");
const createButton = requiredElement<HTMLButtonElement>("create");
const disposeButton = requiredElement<HTMLButtonElement>("dispose");

let currentSessionId: string | null = null;
let operationPending = false;
let terminal = false;
let hostReady = false;

export const analysisClient = new AnalysisClient(new Worker(new URL("./worker.ts", import.meta.url), {
  type: "module",
  name: "analysis",
}), {
  onInitializationError(error) {
    showTerminalError("initialization-error", `Initialization error: ${error.message}`);
  },
  onFatalError(error) {
    currentSessionId = null;
    showTerminalError("fatal-runtime", `Fatal runtime error: ${error.message}`);
  },
});
createButton.addEventListener("click", () => {
  void runOperation(async () => {
    currentSessionId = await analysisClient.createSession();
  });
});

disposeButton.addEventListener("click", () => {
  if (currentSessionId === null) {
    return;
  }
  const sessionId = currentSessionId;
  void runOperation(async () => {
    await analysisClient.disposeSession(sessionId);
    currentSessionId = null;
  });
});

globalThis.addEventListener("pagehide", () => {
  analysisClient.close();
});

render();
void analysisClient.start().then(() => {
  hostReady = true;
  render();
}).catch(() => undefined);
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
    if (error instanceof OperationRejectedError) {
      errorText.textContent = `${error.code}: ${error.message}`;
    }
  } finally {
    operationPending = false;
    render();
  }
}

function showTerminalError(state: string, message: string): void {
  terminal = true;
  status.dataset.state = state;
  status.textContent = message;
  errorText.textContent = "";
  render();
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
  disposeButton.disabled = terminal || operationPending || currentSessionId === null;
}


function requiredElement<ElementType extends HTMLElement>(id: string): ElementType {
  const element = document.getElementById(id);
  if (element === null) {
    throw new Error(`Missing element ${id}`);
  }
  return element as ElementType;
}

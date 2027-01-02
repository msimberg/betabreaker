/**
 * Browser entry module with one module Web Worker, one exported client, and local
 * video inspection. Wires DOM status, session declarations, and decoded metadata.
 * Starts the client by module side effect.
 */
import {
  AnalysisClient,
  ClientClosedError,
  NotReadyError,
  OperationRejectedError,
} from "./analysis-client.ts";
import type { Snapshot } from "./protocol.ts";
import { VideoInput } from "./video-input.ts";

type SelectedFrame = {
  sequence: string;
  timestamp: string;
  width: number;
  height: number;
  byteStride: number;
  camera: string;
};

const status = requiredElement<HTMLParagraphElement>("status");
const session = requiredElement<HTMLParagraphElement>("session");
const errorText = requiredElement<HTMLParagraphElement>("error");
const createButton = requiredElement<HTMLButtonElement>("create");
const disposeButton = requiredElement<HTMLButtonElement>("dispose");
const videoFileInput = requiredElement<HTMLInputElement>("video-file");
const videoPreview = requiredElement<HTMLVideoElement>("video-preview");
const videoStatus = requiredElement<HTMLParagraphElement>("video-status");
const videoMetadata = requiredElement<HTMLPreElement>("video-metadata");
const videoInput = new VideoInput();

let currentSessionId: string | null = null;
let currentRevision: string | null = null;
let operationPending = false;
let videoPending = false;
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
    syncSession(result.snapshot);
  });
});

disposeButton.addEventListener("click", () => {
  if (currentSessionId === null || currentRevision === null) {
    return;
  }
  const sessionId = currentSessionId;
  const expectedRevision = liveRevision() ?? currentRevision;
  void runOperation(async () => {
    await analysisClient.disposeSession(sessionId, expectedRevision);
    currentSessionId = null;
    currentRevision = null;
    resetVideoUi();
  });
});

videoFileInput.addEventListener("change", () => {
  const file = videoFileInput.files?.[0];
  if (file === undefined) {
    return;
  }
  void runVideoLoad(file);
});

globalThis.addEventListener("pagehide", (event: PageTransitionEvent) => {
  if (!event.persisted) {
    videoInput.close();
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

async function runVideoLoad(file: File): Promise<void> {
  if (videoPending || operationPending || terminal || !hostReady) {
    return;
  }
  videoPending = true;
  render();
  try {
    const loaded = await videoInput.loadFile(file);
    if (videoInput.currentUrl !== null) {
      videoPreview.src = videoInput.currentUrl;
    }

    let sessionId: string;
    let revision: string;
    if (currentSessionId === null) {
      const result = await analysisClient.createSession();
      sessionId = result.snapshot.sessionId;
      revision = result.snapshot.sessionRevision;
      syncSession(result.snapshot);
    } else {
      const expectedRevision = liveRevision() ?? currentRevision;
      if (expectedRevision === null) {
        throw new Error("The active session revision is unavailable");
      }
      const result = await analysisClient.replaceSession(currentSessionId, expectedRevision);
      sessionId = result.snapshot.sessionId;
      revision = result.snapshot.sessionRevision;
      syncSession(result.snapshot);
    }
    render();

    const declared = await analysisClient.declareSource(sessionId, revision, {
      kind: "recorded-video",
      name: loaded.name,
    });
    revision = declared.snapshot.sessionRevision;
    syncSession(declared.snapshot);
    render();
    const sourceId = latestSourceId(declared.snapshot);
    let selected: SelectedFrame | null = null;

    const result = await videoInput.readFrames(sourceId, async (frame): Promise<"continue"> => {
      if (frame.frame.frameId.sourceSequence === "1") {
        const declaredFrame = await analysisClient.declareFrame(sessionId, revision, {
          sourceId: frame.frame.frameId.sourceId,
          sourceSequence: frame.frame.frameId.sourceSequence,
          timestampMicroseconds: frame.frame.timestampMicroseconds,
          width: frame.frame.width,
          height: frame.frame.height,
        });
        revision = declaredFrame.snapshot.sessionRevision;
        syncSession(declaredFrame.snapshot);
        render();
        selected = {
          sequence: frame.frame.frameId.sourceSequence,
          timestamp: frame.frame.timestampMicroseconds,
          width: frame.frame.width,
          height: frame.frame.height,
          byteStride: frame.byteStride,
          camera: frame.camera.status,
        };
      }
      return "continue";
    });
    videoStatus.dataset.videoState = "complete";
    videoStatus.textContent = "Video loaded";
    videoMetadata.textContent = metadataText(result.decodedFrames, selected);
  } catch (error) {
    videoStatus.dataset.videoState = "error";
    videoStatus.textContent = `Video input error: ${describeError(error)}`;
  } finally {
    videoPending = false;
    render();
  }
}

function latestSourceId(snapshot: Snapshot): string {
  const evidence = snapshot.outputs.find((output) => output.revision.kind === "evidence");
  if (evidence?.declaration.kind !== "evidence") {
    throw new Error("The evidence output is missing");
  }
  let latest: string | null = null;
  for (const source of evidence.declaration.sources) {
    if (latest === null || BigInt(source.sourceId) > BigInt(latest)) {
      latest = source.sourceId;
    }
  }
  if (latest === null) {
    throw new Error("The declared source is missing");
  }
  return latest;
}

function metadataText(decoded: number, selected: SelectedFrame | null): string {
  if (selected === null) {
    throw new Error("No decoded image was selected");
  }
  return `decoded=${decoded} selected=${selected.sequence} ts=${selected.timestamp} size=${selected.width}x${selected.height} stride=${selected.byteStride} camera=${selected.camera}`;
}

function syncSession(snapshot: Snapshot): void {
  currentSessionId = snapshot.sessionId;
  currentRevision = snapshot.sessionRevision;
}

function liveRevision(): string | null {
  const snapshot = analysisClient.currentSession;
  if (snapshot?.sessionId === currentSessionId) {
    return snapshot.sessionRevision;
  }
  return currentRevision;
}

function resetVideoUi(): void {
  videoInput.close();
  videoPreview.removeAttribute("src");
  videoPreview.load();
  videoStatus.dataset.videoState = "idle";
  videoStatus.textContent = "No video selected";
  videoMetadata.textContent = "";
}

function showTerminalError(state: string, message: string): void {
  videoInput.close();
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
  createButton.disabled = terminal || operationPending || videoPending || !hostReady;
  disposeButton.disabled = terminal
    || operationPending
    || videoPending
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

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
let videoInput = new VideoInput();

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
      syncFromClient();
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
    videoFileInput.value = "";
    return;
  }
  const input = videoInput;
  videoPending = true;
  errorText.textContent = "";
  videoMetadata.textContent = "";
  videoStatus.dataset.videoState = "loading";
  videoStatus.textContent = "Loading video";
  render();
  let selected: SelectedFrame | null = null;
  try {
    const loaded = await input.loadFile(file);
    if (terminal || input !== videoInput) {
      return;
    }
    if (input.currentUrl !== null) {
      videoPreview.src = input.currentUrl;
    }

    const snapshot = await openVideoSession();
    if (terminal || input !== videoInput) {
      return;
    }
    syncSession(snapshot);
    const sessionId = snapshot.sessionId;
    let revision = snapshot.sessionRevision;
    render();

    const declared = await analysisClient.declareSource(sessionId, revision, {
      kind: "recorded-video",
      name: loaded.name,
    });
    revision = declared.snapshot.sessionRevision;
    syncSession(declared.snapshot);
    render();
    const sourceId = latestSourceId(declared.snapshot);

    const result = await input.readFrames(sourceId, async (frame): Promise<"continue"> => {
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
        selected = {
          sequence: frame.frame.frameId.sourceSequence,
          timestamp: frame.frame.timestampMicroseconds,
          width: frame.frame.width,
          height: frame.frame.height,
          byteStride: frame.byteStride,
          camera: frame.camera.status,
        };
        render();
      }
      return "continue";
    });
    if (terminal || input !== videoInput) {
      return;
    }
    if (result.status === "incomplete") {
      videoStatus.dataset.videoState = "incomplete";
      videoStatus.textContent = `Video incomplete: reason=${result.reason} decoded=${result.decodedFrames}`;
      videoMetadata.textContent = selected === null ? "" : selectedMetadataText(selected);
      if (result.reason === "adapter-closed") {
        videoPreview.removeAttribute("src");
        videoPreview.load();
      }
    } else if (selected !== null) {
      videoStatus.dataset.videoState = "complete";
      videoStatus.textContent = "Video loaded";
      videoMetadata.textContent = metadataText(result.decodedFrames, selected);
    }
  } catch (error) {
    if (terminal || input !== videoInput) {
      return;
    }
    videoStatus.dataset.videoState = "error";
    videoStatus.textContent = `Video input error: ${describeError(error)}`;
    videoMetadata.textContent = selected === null ? "" : selectedMetadataText(selected);
  } finally {
    videoPending = false;
    render();
  }
}

async function openVideoSession(): Promise<Snapshot> {
  try {
    const current = analysisClient.currentSession;
    return current === null
      ? (await analysisClient.createSession()).snapshot
      : (await analysisClient.replaceSession(current.sessionId, current.sessionRevision)).snapshot;
  } catch (error) {
    if (
      !(error instanceof OperationRejectedError)
      || (error.code !== "no-session"
        && error.code !== "session-mismatch"
        && error.code !== "stale-revision"
        && error.code !== "session-exists")
    ) {
      throw error;
    }
    const current = analysisClient.currentSession;
    return current === null
      ? (await analysisClient.createSession()).snapshot
      : (await analysisClient.replaceSession(current.sessionId, current.sessionRevision)).snapshot;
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

function metadataText(decoded: number, selected: SelectedFrame): string {
  return `decoded=${decoded} ${selectedMetadataText(selected)}`;
}

function selectedMetadataText(selected: SelectedFrame): string {
  return `selected=${selected.sequence} ts=${selected.timestamp} size=${selected.width}x${selected.height} stride=${selected.byteStride} camera=${selected.camera}`;
}

function syncFromClient(): void {
  const snapshot = analysisClient.currentSession;
  if (snapshot === null) {
    currentSessionId = null;
    currentRevision = null;
  } else {
    syncSession(snapshot);
  }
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
  videoInput = new VideoInput();
  videoPreview.removeAttribute("src");
  videoPreview.load();
  videoStatus.dataset.videoState = "idle";
  videoStatus.textContent = "No video selected";
  videoMetadata.textContent = "";
}

function showTerminalError(state: string, message: string): void {
  videoInput.close();
  videoPreview.removeAttribute("src");
  videoPreview.load();
  videoMetadata.textContent = "";
  videoStatus.dataset.videoState = "closed";
  videoStatus.textContent = "Video closed";
  currentSessionId = null;
  currentRevision = null;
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
    syncFromClient();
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
  videoFileInput.disabled = terminal || operationPending || videoPending || !hostReady;
}

function requiredElement<ElementType extends HTMLElement>(id: string): ElementType {
  const element = document.getElementById(id);
  if (element === null) {
    throw new Error(`Missing element ${id}`);
  }
  return element as ElementType;
}

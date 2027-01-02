/**
 * Decodes one selected local video into display-oriented canonical RGBA frames.
 * Owns media waits, object URLs, native frame cleanup, and pixel-handle lifetime.
 */
import {
  MAX_I64,
  MIN_I64,
  parsePositiveU64,
  utf8ByteLength,
} from "./protocol.ts";
import type { Frame } from "./protocol.ts";

const DEFAULT_TIMEOUT_MS = 10_000;
const DEFAULT_MAX_INPUT_BYTES = 268_435_456;
const DEFAULT_MAX_DIMENSION = 8192;
const INITIAL_SEEK_SECONDS = 0.000001;
const INITIAL_SEEK_US = 1;
const EPSILON_US = 1_000;
const MAX_STALL_SEEKS = 32;
const MAX_NAME_BYTES = 256;
const FALLBACK_NAME = "local-video";

type RotationDegrees = 0 | 90 | 180 | 270;
type Dimensions = { width: number; height: number };
type WaitPhase = "metadata" | "load" | "read";

/** Identifies media, timestamp, pixel-lifetime, close, concurrency, and repeat-read failures. */
export type VideoInputErrorCode =
  | "unsupported-media"
  | "decode-failed"
  | "invalid-timestamp"
  | "pixel-handle-closed"
  | "closed"
  | "busy"
  | "already-read";

/**
 * Configures wait time in milliseconds, input size in bytes, and maximum dimension
 * in pixels. Defaults are 10,000 ms, 268,435,456 bytes, and 8,192 pixels per dimension.
 * Browser facilities are replaceable.
 */
export type VideoInputOptions = {
  timeoutMs?: number;
  maxInputBytes?: number;
  maxDimension?: number;
  env?: Partial<VideoInputEnv>;
};

/** Supplies object-URL and media-element operations without module-level DOM access. */
export type VideoInputEnv = {
  createObjectURL(bytes: Uint8Array, type: string): string;
  revokeObjectURL(url: string): void;
  openVideo(url: string): MediaVideo;
};

/**
 * Describes media operations for the decoder and test doubles. Time values and
 * seek targets are seconds. Media waits reject on errors or timeouts. Set
 * `timeSeek` to true when `seek` positions by timeline time (HTML video element)
 * so a capture at or below the last delivered timestamp after a forward seek
 * is a replay of an already-presented position. Omit `timeSeek` or set false
 * for frame-stepping test doubles that return distinct source positions per
 * seek. `duration` is media duration in seconds.
 */
export type MediaVideo = {
  readonly readyState: number;
  readonly duration: number;
  readonly error: { code: number } | null;
  currentTime: number;
  readonly timeSeek?: boolean;
  waitLoadedMetadata(): Promise<void>;
  waitLoadedData(): Promise<void>;
  seek(targetSeconds: number): Promise<void>;
  captureFrame(): NativeVideoFrame;
  release(): void;
};

/**
 * Describes one native frame. Timestamps are safe integers within signed-i64 microseconds.
 * Durations are nominal interval hints in microseconds or null and never cause rejection. Dimensions are pixels.
 * `extractPixels` returns display-sized RGBA bytes. `close` releases the frame.
 */
export type NativeVideoFrame = {
  readonly timestamp: number;
  readonly duration: number | null;
  readonly displayWidth: number;
  readonly displayHeight: number;
  readonly codedWidth: number;
  readonly codedHeight: number;
  readonly rotationDegrees: RotationDegrees;
  extractPixels(): Uint8Array;
  close(): void;
};

/**
 * Contains one display-oriented, tightly packed RGBA8 image in top-to-bottom rows.
 * `byteStride` is bytes per row, alpha is 255, and camera metadata is explicitly
 * unavailable. Source dimensions are coded and unrotated. Display dimensions
 * equal the domain frame dimensions. The pixel handle owns its buffer until
 * the consumer or adapter closes it.
 */
export type CanonicalFrame = {
  frame: Frame;
  byteStride: number;
  pixelFormat: "rgba8";
  rowOrder: "top-to-bottom";
  sourceDimensions: Dimensions;
  displayDimensions: Dimensions;
  normalization: {
    alpha: "force-255";
    rotationDegrees: RotationDegrees;
    scaling: "none";
  };
  camera: { status: "unavailable" };
  pixels: CanonicalPixelHandle;
};

/**
 * Describes loaded media. Duration is a canonical positive integer microsecond
 * decimal rounded to the nearest microsecond from the media duration in seconds
 * (`Math.round(seconds * 1_000_000)`, ties toward +Infinity). Source dimensions
 * are coded and unrotated. Display dimensions include native rotation.
 */
export type LoadedLocalVideo = {
  kind: "recorded-video";
  name: string;
  durationMicroseconds: string;
  sourceDimensions: Dimensions;
  displayDimensions: Dimensions;
  rotationDegrees: RotationDegrees;
};

/**
 * Reports a complete drain or an incomplete drain. `decodedFrames` counts only
 * consumer calls that resolved successfully, including a call that returned `stop`.
 */
export type VideoDrainResult =
  | { status: "complete"; decodedFrames: number }
  | {
    status: "incomplete";
    decodedFrames: number;
    reason: "consumer-stop" | "adapter-closed";
  };

/**
 * Reports a media, concurrency, repeat-read, or pixel-lifetime failure.
 * `decodedFrames` counts resolved consumer calls for the failing drain. Load
 * failures, pixel-handle reads, concurrency or repeat-read rejections, and closed calls use zero.
 */
export class VideoInputError extends Error {
  readonly code: VideoInputErrorCode;
  readonly decodedFrames: number;

  constructor(code: VideoInputErrorCode, decodedFrames: number) {
    super(code);
    this.name = "VideoInputError";
    this.code = code;
    this.decodedFrames = decodedFrames;
  }
}

/**
 * Owns one canonical pixel buffer and returns independent copies to readers.
 * The constructor takes ownership of the supplied buffer without copying it.
 */
export class CanonicalPixelHandle {
  private buffer: Uint8Array | null;

  constructor(pixels: Uint8Array) {
    this.buffer = pixels;
  }

  /** Returns whether `close` has released the owned buffer. */
  get closed(): boolean {
    return this.buffer === null;
  }

  /**
   * Returns a fresh pixel copy. After close, throws `pixel-handle-closed` with
   * `decodedFrames === 0`. A copy made before close remains valid.
   */
  readPixels(): Uint8Array {
    const pixels = this.buffer;
    if (pixels === null) {
      throw new VideoInputError("pixel-handle-closed", 0);
    }
    return pixels.slice();
  }

  /** Releases the owned buffer. Repeated calls have no effect. */
  close(): void {
    this.buffer = null;
  }
}

type ActiveVideo = {
  video: MediaVideo;
  url: string;
  loaded: LoadedLocalVideo;
  durationUs: number;
  sourceSequence: bigint;
  readStarted: boolean;
};

type CapturedCanonical = {
  canonical: CanonicalFrame;
  timestamp: number;
  durationHint: number | null;
};

class ConsumerFailure extends Error {
  readonly consumerError: unknown;

  constructor(error: unknown) {
    super();
    this.consumerError = error;
  }
}

/** Owns one local-video load and its serialized decode operations. */
export class VideoInput {
  private readonly timeoutMs: number;
  private readonly maxInputBytes: number;
  private readonly maxDimension: number;
  private readonly env: VideoInputEnv;
  private readonly closePromise: Promise<void>;
  private resolveClose!: () => void;
  private closed = false;
  private busy = false;
  private active: ActiveVideo | null = null;

  /** Stores options without opening media or accessing browser globals. */
  constructor(options: VideoInputOptions = {}) {
    this.timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.maxInputBytes = options.maxInputBytes ?? DEFAULT_MAX_INPUT_BYTES;
    this.maxDimension = options.maxDimension ?? DEFAULT_MAX_DIMENSION;
    this.env = { ...this.defaultEnv(), ...options.env };
    this.closePromise = new Promise((resolve) => {
      this.resolveClose = resolve;
    });
  }

  /**
   * Loads a `File` through a local object URL and returns its display metadata.
   * A successful call replaces the prior video and revokes its URL. A media
   * failure leaves the prior video unchanged, cleans the new URL and media element,
   * and rejects with `VideoInputError`. `close()` during the call rejects `closed`
   * after cleanup. Invalid argument types throw `TypeError` before media work.
   * A successful load resets the per-load source sequence to "1" and allows one
   * new `readFrames` drain on the new active video.
   */
  async loadFile(file: File): Promise<LoadedLocalVideo> {
    if (typeof File === "undefined" || !(file instanceof File)) {
      throw new TypeError("loadFile expects a File");
    }
    this.rejectIfUnavailable();
    this.busy = true;
    let url: string | null = null;
    let urlCreated = false;
    let video: MediaVideo | null = null;
    try {
      if (
        !Number.isSafeInteger(file.size)
        || file.size <= 0
        || file.size > this.maxInputBytes
      ) {
        throw new VideoInputError("unsupported-media", 0);
      }
      const bytes = await this.readFileBytes(file);
      url = this.env.createObjectURL(bytes, file.type === "" ? "video/mp4" : file.type);
      urlCreated = true;
      video = this.env.openVideo(url);
      if (!await this.waitForMedia(video, video.waitLoadedMetadata(), "metadata", 0)) {
        throw new VideoInputError("closed", 0);
      }
      if (video.readyState < 2) {
        if (!await this.waitForMedia(video, video.waitLoadedData(), "load", 0)) {
          throw new VideoInputError("closed", 0);
        }
      }
      if (!await this.waitForMedia(video, video.seek(INITIAL_SEEK_SECONDS), "load", 0)) {
        throw new VideoInputError("closed", 0);
      }
      this.throwForMediaError(video, "load", 0);
      const native = video.captureFrame();
      let loaded: LoadedLocalVideo;
      let durationUs: number;
      try {
        this.throwForMediaError(video, "load", 0);
        canonicalTimestamp(native.timestamp, 0);
        durationUs = validateVideoDuration(video.duration, 0);
        const sourceDimensions = validateDimensions(
          native.codedWidth,
          native.codedHeight,
          this.maxDimension,
          0,
        );
        const displayDimensions = validateDimensions(
          native.displayWidth,
          native.displayHeight,
          this.maxDimension,
          0,
        );
        validatePixelByteLength(displayDimensions.width, displayDimensions.height, 0);
        loaded = {
          kind: "recorded-video",
          name: normalizeName(file.name),
          durationMicroseconds: String(durationUs),
          sourceDimensions,
          displayDimensions,
          rotationDegrees: native.rotationDegrees,
        };
      } finally {
        native.close();
      }
      if (this.closed) {
        throw new VideoInputError("closed", 0);
      }
      const prior = this.active;
      if (prior !== null) {
        this.env.revokeObjectURL(prior.url);
        prior.video.release();
      }
      this.active = { video, url, loaded, durationUs, sourceSequence: 1n, readStarted: false };
      return loaded;
    } catch (error) {
      if (video !== null) {
        video.release();
      }
      if (urlCreated && url !== null) {
        this.env.revokeObjectURL(url);
      }
      throw this.loadFailure(error, video);
    } finally {
      this.busy = false;
    }
  }

  /**
   * Decodes one pass over the active video in source order and calls `consume` for
   * each emitted frame. A load supports one `readFrames` drain: after a drain has
   * started and settled, another `readFrames` call on an open adapter rejects with
   * `VideoInputError` code `already-read` and `decodedFrames` 0 for any `sourceId`.
   * A concurrent call while a drain or load is active rejects with `busy` and
   * `decodedFrames` 0. A closed adapter retains the `closed` error precedence.
   * Source sequences start at `"1"` per `loadFile` and increase by one per emitted
   * frame, independent of signed-i64 microsecond timestamps. When `MediaVideo`
   * `timeSeek` is true, a seek capture with timestamp at or below the last
   * delivered timestamp is skipped without `consume` until media duration is
   * reached, so timestamps alone never suppress scripted repeated timestamps on
   * handles with `timeSeek` false. `NativeVideoFrame` durations are optional step
   * hints only and never reject frames. The adapter closes each native frame after
   * capture and before `consume` (or after capture when skipped), and closes each
   * pixel handle after `consume` settles or before a pre-consume stall rejection.
   * A resolved `stop` call is counted and returns `consumer-stop`; a thrown
   * consumer value propagates unchanged. Media failures reject with
   * `VideoInputError` and the successful-consume count.
   */
  async readFrames(
    sourceId: string,
    consume: (frame: CanonicalFrame) => Promise<"continue" | "stop"> | "continue" | "stop",
  ): Promise<VideoDrainResult> {
    if (parsePositiveU64(sourceId) === null) {
      throw new TypeError("readFrames expects a canonical positive source ID");
    }
    if (typeof consume !== "function") {
      throw new TypeError("readFrames expects a consume function");
    }
    this.rejectIfUnavailable();
    const active = this.active;
    if (active === null) {
      throw new VideoInputError("unsupported-media", 0);
    }
    if (active.readStarted) {
      throw new VideoInputError("already-read", 0);
    }
    active.readStarted = true;
    this.busy = true;
    let decodedFrames = 0;
    const incomplete = (reason: "consumer-stop" | "adapter-closed"): VideoDrainResult => ({
      status: "incomplete",
      decodedFrames,
      reason,
    });
    try {
      let targetUs = INITIAL_SEEK_US;
      if (!await this.waitForMedia(
        active.video,
        active.video.seek(INITIAL_SEEK_SECONDS),
        "read",
        decodedFrames,
      )) {
        return incomplete("adapter-closed");
      }
      let lastDeliveredTimestamp: number | null = null;
      let stalledSeeks = 0;
      let stepUs = EPSILON_US;
      while (true) {
        if (this.closed) {
          return incomplete("adapter-closed");
        }
        this.throwForMediaError(active.video, "read", decodedFrames);
        const captured = this.captureCanonical(
          active,
          sourceId,
          decodedFrames,
          lastDeliveredTimestamp,
        );
        if (captured === null) {
          if (targetUs >= active.durationUs) {
            return { status: "complete", decodedFrames };
          }
          stalledSeeks += 1;
          if (stalledSeeks >= MAX_STALL_SEEKS) {
            throw new VideoInputError("decode-failed", decodedFrames);
          }
          const nextTargetUs = Math.min(active.durationUs, targetUs + stepUs);
          stepUs = Math.min(stepUs * 2, active.durationUs);
          if (!await this.waitForMedia(
            active.video,
            active.video.seek(nextTargetUs / 1_000_000),
            "read",
            decodedFrames,
          )) {
            return incomplete("adapter-closed");
          }
          targetUs = nextTargetUs;
          continue;
        }
        if (active.video.timeSeek === true) {
          stalledSeeks = 0;
        } else if (lastDeliveredTimestamp !== null && captured.timestamp <= lastDeliveredTimestamp) {
          stalledSeeks += 1;
          if (stalledSeeks >= MAX_STALL_SEEKS) {
            captured.canonical.pixels.close();
            throw new VideoInputError("decode-failed", decodedFrames);
          }
        } else {
          stalledSeeks = 0;
        }
        if (this.closed) {
          captured.canonical.pixels.close();
          return incomplete("adapter-closed");
        }
        let decision: "continue" | "stop";
        try {
          decision = await consume(captured.canonical);
        } catch (error) {
          throw new ConsumerFailure(error);
        } finally {
          captured.canonical.pixels.close();
        }
        decodedFrames += 1;
        lastDeliveredTimestamp = lastDeliveredTimestamp === null
          ? captured.timestamp
          : Math.max(lastDeliveredTimestamp, captured.timestamp);
        this.throwForMediaError(active.video, "read", decodedFrames);
        if (this.closed) {
          return incomplete("adapter-closed");
        }
        if (decision === "stop") {
          return incomplete("consumer-stop");
        }
        const durationHint = captured.durationHint;
        let nextTargetUs: number;
        if (active.video.timeSeek === true) {
          if (targetUs >= active.durationUs) {
            return { status: "complete", decodedFrames };
          }
          stepUs = EPSILON_US;
          const hintTargetUs = durationHint !== null
            ? captured.timestamp + durationHint + 1
            : targetUs + EPSILON_US;
          nextTargetUs = Math.min(active.durationUs, Math.max(targetUs + EPSILON_US, hintTargetUs));
        } else {
          if (durationHint !== null && captured.timestamp + durationHint >= active.durationUs) {
            return { status: "complete", decodedFrames };
          }
          const hintTargetUs = durationHint !== null
            ? captured.timestamp + durationHint + 1
            : targetUs + EPSILON_US;
          nextTargetUs = Math.max(targetUs + EPSILON_US, hintTargetUs);
        }
        if (!await this.waitForMedia(
          active.video,
          active.video.seek(nextTargetUs / 1_000_000),
          "read",
          decodedFrames,
        )) {
          return incomplete("adapter-closed");
        }
        targetUs = nextTargetUs;
      }
    } catch (error) {
      if (error instanceof ConsumerFailure) {
        throw error.consumerError;
      }
      if (error instanceof VideoInputError) {
        if (error.decodedFrames === decodedFrames) {
          throw error;
        }
        throw new VideoInputError(error.code, decodedFrames);
      }
      throw new VideoInputError(mediaFailureCode(active.video, "read"), decodedFrames);
    } finally {
      this.busy = false;
    }
  }

  /**
   * Closes the adapter, wakes pending waits, releases active media, and revokes its
   * URL once. A drain returns `adapter-closed` when close is observed before
   * another failure. Repeated calls have no effect.
   */
  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    const active = this.active;
    this.active = null;
    this.resolveClose();
    if (active !== null) {
      this.env.revokeObjectURL(active.url);
      active.video.release();
    }
  }

  /** Returns the active local object URL, or `null` when no video is active. */
  get currentUrl(): string | null {
    return this.active?.url ?? null;
  }

  private defaultEnv(): VideoInputEnv {
    return {
      createObjectURL: (bytes, type) => {
        const copy = new Uint8Array(bytes);
        return URL.createObjectURL(new Blob([copy.buffer], { type }));
      },
      revokeObjectURL: (url) => URL.revokeObjectURL(url),
      openVideo: (url) => new BrowserMedia(url, this.timeoutMs, this.maxDimension),
    };
  }

  private rejectIfUnavailable(): void {
    if (this.closed) {
      throw new VideoInputError("closed", 0);
    }
    if (this.busy) {
      throw new VideoInputError("busy", 0);
    }
  }

  private async readFileBytes(file: File): Promise<Uint8Array> {
    const result = await Promise.race([
      file.arrayBuffer().then((buffer) => ({ bytes: new Uint8Array(buffer) })),
      this.closePromise.then(() => null),
    ]);
    if (result === null || this.closed) {
      throw new VideoInputError("closed", 0);
    }
    return result.bytes;
  }

  private async waitForMedia(
    video: MediaVideo,
    operation: Promise<void>,
    phase: WaitPhase,
    decodedFrames: number,
  ): Promise<boolean> {
    const observed = operation.then(
      () => "done" as const,
      (error: unknown) => ({ error }) as const,
    );
    if (this.closed) {
      return false;
    }
    this.throwForMediaError(video, phase, decodedFrames);
    let timer: number | undefined;
    const timeout = new Promise<"timeout">((resolve) => {
      timer = setTimeout(() => resolve("timeout"), this.timeoutMs);
    });
    try {
      const result = await Promise.race([
        observed,
        timeout,
        this.closePromise.then(() => "closed" as const),
      ]);
      if (this.closed || result === "closed") {
        return false;
      }
      if (result === "timeout") {
        throw new VideoInputError(
          phase === "metadata" ? "unsupported-media" : "decode-failed",
          decodedFrames,
        );
      }
      if (typeof result === "object") {
        throw new VideoInputError(mediaFailureCode(video, phase), decodedFrames);
      }
      this.throwForMediaError(video, phase, decodedFrames);
      return true;
    } finally {
      if (timer !== undefined) {
        clearTimeout(timer);
      }
    }
  }

  private throwForMediaError(
    video: MediaVideo,
    phase: WaitPhase,
    decodedFrames: number,
  ): void {
    if (video.error !== null) {
      throw new VideoInputError(mediaFailureCode(video, phase), decodedFrames);
    }
  }

  private loadFailure(error: unknown, video: MediaVideo | null): unknown {
    if (this.closed) {
      return new VideoInputError("closed", 0);
    }
    if (error instanceof VideoInputError) {
      return error;
    }
    return new VideoInputError(
      video === null ? "unsupported-media" : mediaFailureCode(video, "load"),
      0,
    );
  }

  private captureCanonical(
    active: ActiveVideo,
    sourceId: string,
    decodedFrames: number,
    lastDeliveredTimestamp: number | null,
  ): CapturedCanonical | null {
    const native = active.video.captureFrame();
    try {
      this.throwForMediaError(active.video, "read", decodedFrames);
      const timestamp = native.timestamp;
      const timestampText = canonicalTimestamp(timestamp, decodedFrames);
      const durationHint = frameDurationHint(native.duration);
      const displayDimensions = validateDimensions(
        native.displayWidth,
        native.displayHeight,
        this.maxDimension,
        decodedFrames,
      );
      const sourceDimensions = validateDimensions(
        native.codedWidth,
        native.codedHeight,
        this.maxDimension,
        decodedFrames,
      );
      if (
        displayDimensions.width !== active.loaded.displayDimensions.width
        || displayDimensions.height !== active.loaded.displayDimensions.height
      ) {
        throw new VideoInputError("decode-failed", decodedFrames);
      }
      const expectedBytes = validatePixelByteLength(
        displayDimensions.width,
        displayDimensions.height,
        decodedFrames,
      );
      if (
        active.video.timeSeek === true
        && lastDeliveredTimestamp !== null
        && timestamp <= lastDeliveredTimestamp
      ) {
        return null;
      }
      const pixels = native.extractPixels();
      if (pixels.byteLength !== expectedBytes) {
        throw new VideoInputError("decode-failed", decodedFrames);
      }
      for (let index = 3; index < pixels.byteLength; index += 4) {
        pixels[index] = 255;
      }
      const sourceSequence = active.sourceSequence;
      active.sourceSequence += 1n;
      const width = displayDimensions.width;
      const height = displayDimensions.height;
      const canonical: CanonicalFrame = {
        frame: {
          frameId: { sourceId, sourceSequence: String(sourceSequence) },
          timestampMicroseconds: timestampText,
          width,
          height,
        },
        byteStride: width * 4,
        pixelFormat: "rgba8",
        rowOrder: "top-to-bottom",
        sourceDimensions,
        displayDimensions,
        normalization: {
          alpha: "force-255",
          rotationDegrees: native.rotationDegrees,
          scaling: "none",
        },
        camera: { status: "unavailable" },
        pixels: new CanonicalPixelHandle(pixels),
      };
      return { canonical, timestamp, durationHint };
    } finally {
      native.close();
    }
  }
}

function normalizeName(name: string): string {
  let normalized = "";
  let byteLength = 0;
  for (const character of name) {
    const codeUnit = character.charCodeAt(0);
    const scalar = character.length === 1 && codeUnit >= 0xd800 && codeUnit <= 0xdfff
      ? "\uFFFD"
      : character;
    const scalarBytes = utf8ByteLength(scalar);
    if (byteLength + scalarBytes > MAX_NAME_BYTES) {
      break;
    }
    normalized += scalar;
    byteLength += scalarBytes;
  }
  return normalized === "" ? FALLBACK_NAME : normalized;
}

function canonicalTimestamp(timestamp: number, decodedFrames: number): string {
  if (!Number.isSafeInteger(timestamp)) {
    throw new VideoInputError("invalid-timestamp", decodedFrames);
  }
  const value = BigInt(timestamp);
  if (value < MIN_I64 || value > MAX_I64) {
    throw new VideoInputError("invalid-timestamp", decodedFrames);
  }
  return value.toString();
}

function frameDurationHint(duration: number | null): number | null {
  return duration !== null && Number.isSafeInteger(duration) && duration > 0 ? duration : null;
}

function validateVideoDuration(duration: number, decodedFrames: number): number {
  const microseconds = Math.round(duration * 1_000_000);
  if (!Number.isFinite(duration) || duration <= 0 || !Number.isSafeInteger(microseconds) || microseconds <= 0) {
    throw new VideoInputError("unsupported-media", decodedFrames);
  }
  return microseconds;
}

function validateDimensions(
  width: number,
  height: number,
  maxDimension: number,
  decodedFrames: number,
): Dimensions {
  if (
    !Number.isInteger(width)
    || !Number.isInteger(height)
    || width <= 0
    || height <= 0
    || width > maxDimension
    || height > maxDimension
  ) {
    throw new VideoInputError("unsupported-media", decodedFrames);
  }
  return { width, height };
}

function validatePixelByteLength(width: number, height: number, decodedFrames: number): number {
  const byteLength = width * height * 4;
  if (!Number.isSafeInteger(byteLength)) {
    throw new VideoInputError("unsupported-media", decodedFrames);
  }
  return byteLength;
}

function mediaFailureCode(video: MediaVideo, phase: WaitPhase): VideoInputErrorCode {
  if (phase === "read" || video.error?.code === 3) {
    return "decode-failed";
  }
  return "unsupported-media";
}

class BrowserNativeFrame implements NativeVideoFrame {
  readonly timestamp: number;
  readonly duration: number | null;
  readonly displayWidth: number;
  readonly displayHeight: number;
  readonly codedWidth: number;
  readonly codedHeight: number;
  readonly rotationDegrees: RotationDegrees;
  private native: VideoFrame | null;
  private readonly maxDimension: number;

  constructor(native: VideoFrame, maxDimension: number, rotationDegrees: RotationDegrees) {
    this.native = native;
    this.maxDimension = maxDimension;
    this.timestamp = native.timestamp;
    this.duration = native.duration;
    this.displayWidth = native.displayWidth;
    this.displayHeight = native.displayHeight;
    this.codedWidth = native.codedWidth;
    this.codedHeight = native.codedHeight;
    this.rotationDegrees = rotationDegrees;
  }

  extractPixels(): Uint8Array {
    const native = this.native;
    if (native === null) {
      throw new Error("The native frame is closed");
    }
    const { width, height } = validateDimensions(
      this.displayWidth,
      this.displayHeight,
      this.maxDimension,
      0,
    );
    validatePixelByteLength(width, height, 0);
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (context === null) {
      throw new Error("A 2D canvas context is unavailable");
    }
    context.drawImage(native, 0, 0);
    const image = context.getImageData(0, 0, width, height);
    return new Uint8Array(image.data);
  }

  close(): void {
    const native = this.native;
    this.native = null;
    native?.close();
  }
}

class BrowserMedia implements MediaVideo {
  readonly timeSeek = true;
  private readonly video: HTMLVideoElement;
  private readonly timeoutMs: number;
  private readonly maxDimension: number;
  private readonly pending = new Set<(error: Error) => void>();
  private released = false;

  constructor(url: string, timeoutMs: number, maxDimension: number) {
    this.timeoutMs = timeoutMs;
    this.maxDimension = maxDimension;
    this.video = document.createElement("video");
    this.video.muted = true;
    this.video.playsInline = true;
    this.video.preload = "auto";
    this.video.src = url;
  }

  get readyState(): number {
    return this.video.readyState;
  }

  get duration(): number {
    return this.video.duration;
  }

  get error(): { code: number } | null {
    return this.video.error;
  }

  get currentTime(): number {
    return this.video.currentTime;
  }

  set currentTime(value: number) {
    this.video.currentTime = value;
  }

  waitLoadedMetadata(): Promise<void> {
    return this.waitForEvent("loadedmetadata", 1);
  }

  waitLoadedData(): Promise<void> {
    return this.waitForEvent("loadeddata", 2);
  }

  async seek(targetSeconds: number): Promise<void> {
    const sought = this.waitForEvent("seeked", null);
    void sought.catch(() => {});
    try {
      this.currentTime = targetSeconds;
    } catch (error) {
      this.cancelWaits(new Error("The media seek could not start", { cause: error }));
      throw error;
    }
    await sought;
    await this.waitForAnimationFrame();
  }

  captureFrame(): NativeVideoFrame {
    if (this.released) {
      throw new Error("The media element is released");
    }
    const native = new VideoFrame(this.video);
    try {
      const rotation = "rotation" in native && typeof native.rotation === "number"
        ? native.rotation as RotationDegrees
        : 0;
      return new BrowserNativeFrame(native, this.maxDimension, rotation);
    } catch (error) {
      native.close();
      throw error;
    }
  }

  release(): void {
    if (this.released) {
      return;
    }
    this.released = true;
    this.cancelWaits(new Error("The media element was released"));
    this.video.pause();
    this.video.removeAttribute("src");
    this.video.load();
  }

  private waitForEvent(type: string, minimumReadyState: number | null): Promise<void> {
    if (this.released) {
      return Promise.reject(new Error("The media element is released"));
    }
    if (this.video.error !== null) {
      return Promise.reject(new Error("The media element failed"));
    }
    if (minimumReadyState !== null && this.video.readyState >= minimumReadyState) {
      return Promise.resolve();
    }
    return new Promise((resolve, reject) => {
      let timer: number | undefined;
      const cleanup = (): void => {
        this.video.removeEventListener(type, succeeded);
        this.video.removeEventListener("error", failed);
        this.pending.delete(cancel);
        if (timer !== undefined) {
          clearTimeout(timer);
        }
      };
      const succeeded = (): void => {
        cleanup();
        resolve();
      };
      const failed = (): void => {
        cleanup();
        reject(new Error("The media element failed"));
      };
      const cancel = (error: Error): void => {
        cleanup();
        reject(error);
      };
      this.pending.add(cancel);
      this.video.addEventListener(type, succeeded);
      this.video.addEventListener("error", failed);
      timer = setTimeout(() => cancel(new Error("The media wait timed out")), this.timeoutMs);
    });
  }

  private waitForAnimationFrame(): Promise<void> {
    if (this.released) {
      return Promise.reject(new Error("The media element is released"));
    }
    if (this.video.error !== null) {
      return Promise.reject(new Error("The media element failed"));
    }
    return new Promise((resolve, reject) => {
      let timer: number | undefined;
      let animationFrame = 0;
      const cleanup = (): void => {
        this.video.removeEventListener("error", failed);
        this.pending.delete(cancel);
        cancelAnimationFrame(animationFrame);
        if (timer !== undefined) {
          clearTimeout(timer);
        }
      };
      const succeeded = (): void => {
        cleanup();
        resolve();
      };
      const failed = (): void => {
        cleanup();
        reject(new Error("The media element failed"));
      };
      const cancel = (error: Error): void => {
        cleanup();
        reject(error);
      };
      this.pending.add(cancel);
      this.video.addEventListener("error", failed);
      animationFrame = requestAnimationFrame(succeeded);
      timer = setTimeout(() => cancel(new Error("The media wait timed out")), this.timeoutMs);
    });
  }

  private cancelWaits(error: Error): void {
    for (const cancel of [...this.pending]) {
      cancel(error);
    }
  }
}

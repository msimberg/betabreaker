import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { chromium } from "@playwright/test";

const repoRoot = path.resolve(fileURLToPath(new URL("../", import.meta.url)));
const fixturesRoot = path.join(repoRoot, "build", "fixtures");

function executablePath() {
  const executable = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
  if (!executable || executable.trim() === "") {
    throw new Error("PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH is required");
  }
  let stat;
  try {
    stat = fs.statSync(executable);
    fs.accessSync(executable, fs.constants.X_OK);
  } catch (error) {
    throw new Error(`Chromium executable is not accessible: ${executable}`, { cause: error });
  }
  if (!stat.isFile()) {
    throw new Error(`Chromium executable is not a regular file: ${executable}`);
  }
  return executable;
}

function validateOutputDirectory(outDir) {
  const resolved = path.resolve(outDir);
  const relativeToFixtures = path.relative(fixturesRoot, resolved);
  const directChild = relativeToFixtures !== ""
    && !relativeToFixtures.startsWith("..")
    && !path.isAbsolute(relativeToFixtures)
    && !relativeToFixtures.includes(path.sep)
    && /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(relativeToFixtures);
  if (relativeToFixtures !== "" && !directChild) {
    throw new Error("Fixture output must be build/fixtures or one direct child");
  }
  const relativeToRoot = path.relative(repoRoot, resolved);
  if (relativeToRoot.startsWith("..") || path.isAbsolute(relativeToRoot)) {
    throw new Error("Fixture output escapes the repository");
  }
  let cursor = repoRoot;
  for (const component of relativeToRoot.split(path.sep)) {
    if (!component) continue;
    cursor = path.join(cursor, component);
    let stat;
    try {
      stat = fs.lstatSync(cursor);
    } catch (error) {
      if (error?.code === "ENOENT") break;
      throw error;
    }
    if (stat.isSymbolicLink()) {
      throw new Error(`Fixture output refuses symbolic link: ${cursor}`);
    }
    if (!stat.isDirectory()) {
      throw new Error(`Fixture output component is not a directory: ${cursor}`);
    }
  }
  return resolved;
}

async function encodePass(context) {
  const page = await context.newPage();
  try {
    await page.route("https://fixture-gen.local/**", (route) => route.fulfill({
      status: 200,
      contentType: "text/html",
      body: "<!doctype html><html><head></head><body></body></html>",
    }));
    await page.goto("https://fixture-gen.local/");
    const ready = await page.evaluate(() => globalThis.isSecureContext === true
      && typeof VideoEncoder === "function");
    if (!ready) {
      throw new Error("WebCodecs VideoEncoder requires an intercepted secure origin");
    }
    return await page.evaluate(async () => {
      const W = 64;
      const H = 48;
      const TS = [0, 40000, 90000, 123456];
      const DUR = [40000, 50000, 33456, 40000];
      const PALETTE = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
      ];
      const RECTANGLES = [
        [4, 3, 20, 18],
        [40, 3, 20, 18],
        [4, 27, 20, 18],
        [40, 27, 20, 18],
      ];
      const hex = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
      const chunks = [];
      let decoderConfigCodec = null;
      let descriptionHex = null;
      let rejectFailure;
      const failure = new Promise((_, reject) => {
        rejectFailure = reject;
      });
      const encoder = new VideoEncoder({
        output(chunk, meta) {
          try {
            const bytes = new Uint8Array(chunk.byteLength);
            chunk.copyTo(bytes);
            chunks.push({
              type: chunk.type,
              timestamp: chunk.timestamp,
              duration: chunk.duration,
              data: hex(bytes),
            });
            if (meta?.decoderConfig) {
              decoderConfigCodec = meta.decoderConfig.codec;
              const description = meta.decoderConfig.description;
              if (description) {
                const view = description instanceof ArrayBuffer
                  ? new Uint8Array(description)
                  : new Uint8Array(description.buffer, description.byteOffset, description.byteLength);
                descriptionHex = hex(view);
              }
            }
          } catch (error) {
            rejectFailure(error);
          }
        },
        error(error) {
          rejectFailure(error instanceof Error ? error : new Error(String(error)));
        },
      });
      let timer;
      const timeout = new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error("WebCodecs encode exceeded 30000 ms")), 30000);
      });
      try {
        encoder.configure({
          codec: "avc1.42001f",
          width: 64,
          height: 48,
          hardwareAcceleration: "prefer-software",
          avc: { format: "avc" },
        });
        const work = (async () => {
          for (let i = 0; i < 4; i += 1) {
            const rgba = new Uint8Array(W * H * 4);
            for (let pixel = 0; pixel < W * H; pixel += 1) {
              rgba.set([24, 24, 24, 255], pixel * 4);
            }
            for (let panel = 0; panel < 4; panel += 1) {
              const [x, y, width, height] = RECTANGLES[panel];
              const color = PALETTE[(panel + i) % 4];
              for (let row = y; row < y + height; row += 1) {
                for (let column = x; column < x + width; column += 1) {
                  rgba.set(color, (row * W + column) * 4);
                }
              }
            }
            const frame = new VideoFrame(rgba, {
              format: "RGBA",
              codedWidth: 64,
              codedHeight: 48,
              timestamp: TS[i],
              duration: DUR[i],
            });
            try {
              encoder.encode(frame, { keyFrame: i === 0 });
            } finally {
              frame.close();
            }
          }
          await encoder.flush();
        })();
        await Promise.race([work, failure, timeout]);
      } finally {
        clearTimeout(timer);
        if (encoder.state !== "closed") {
          encoder.close();
        }
      }
      if (decoderConfigCodec !== "avc1.42001f") {
        throw new Error(`Unexpected decoder codec: ${decoderConfigCodec}`);
      }
      if (!descriptionHex) {
        throw new Error("WebCodecs returned no avcC description");
      }
      if (chunks.length !== 4) {
        throw new Error(`WebCodecs returned ${chunks.length} chunks instead of 4`);
      }
      return { codec: decoderConfigCodec, descriptionHex, chunks };
    });
  } finally {
    await page.close();
  }
}

function comparePasses(first, second) {
  for (const field of ["codec", "descriptionHex"]) {
    if (first[field] !== second[field]) {
      throw new Error(`WebCodecs encode passes differ in ${field}`);
    }
  }
  if (first.chunks.length !== second.chunks.length) {
    throw new Error("WebCodecs encode passes differ in chunk count");
  }
  for (let index = 0; index < first.chunks.length; index += 1) {
    for (const field of ["type", "timestamp", "duration", "data"]) {
      if (first.chunks[index][field] !== second.chunks[index][field]) {
        throw new Error(`WebCodecs encode passes differ at chunk ${index} field ${field}`);
      }
    }
  }
}

export async function generateFixtures(outDir) {
  const resolvedOutDir = validateOutputDirectory(outDir);
  const executable = executablePath();
  const browser = await chromium.launch({ executablePath: executable, headless: true });
  let first;
  try {
    const context = await browser.newContext();
    first = await encodePass(context);
    const second = await encodePass(context);
    comparePasses(first, second);
  } finally {
    await browser.close();
  }

  const payload = {
    timescale: 1_000_000,
    codedWidth: 64,
    codedHeight: 48,
    videoCodec: first.codec,
    avcC: first.descriptionHex,
    chunks: first.chunks,
  };
  const relativeOutDir = path.relative(repoRoot, resolvedOutDir).split(path.sep).join("/");
  const result = spawnSync(
    "cargo",
    [
      "run",
      "--package",
      "analysis",
      "--bin",
      "fixture_vectors",
      "--locked",
      "--target-dir",
      "build/cargo",
      "--",
      relativeOutDir,
    ],
    {
      cwd: repoRoot,
      input: JSON.stringify(payload),
      encoding: "utf8",
      stdio: ["pipe", "inherit", "inherit"],
      maxBuffer: 16 * 1024 * 1024,
    },
  );
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`fixture_vectors exited with status ${result.status}, signal ${result.signal}`);
  }
}

const isMain = process.argv[1] !== undefined
  && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
if (isMain) {
  const args = process.argv.slice(2);
  if (args.length > 1) {
    console.error("Usage: node scripts/build-fixtures.mjs [output-directory]");
    process.exitCode = 1;
  } else {
    generateFixtures(args[0] ?? "build/fixtures").catch((error) => {
      console.error(error instanceof Error ? error.message : String(error));
      process.exitCode = 1;
    });
  }
}

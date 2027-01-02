import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawnSync, execFileSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";
import { inspectMp4, Mp4MetadataError } from "./lib/mp4-metadata.mjs";
import { validateInputPathPolicy } from "./lib/path-policy.mjs";

class InputIoError extends Error {}

function inside(root, candidate) {
  const relative = path.relative(root, candidate);
  return relative === "" || (
    relative !== ".."
    && !relative.startsWith(`..${path.sep}`)
    && !path.isAbsolute(relative)
  );
}

function parseArguments(args) {
  if (args.length !== 4) return null;
  let input = null;
  let metadata = null;
  for (let index = 0; index < args.length; index += 2) {
    const flag = args[index];
    const value = args[index + 1];
    if (!value || value === "--input" || value === "--metadata") return null;
    if (flag === "--input" && input === null) {
      input = value;
    } else if (flag === "--metadata" && metadata === null) {
      metadata = value;
    } else {
      return null;
    }
  }
  return input !== null && metadata !== null ? { input, metadata } : null;
}

async function main() {
  const args = parseArguments(process.argv.slice(2));
  if (args === null) {
    console.error("Usage: inspect-real-wall --input <path> --metadata <path>");
    process.exitCode = 2;
    return;
  }
  const scriptRepoRoot = path.resolve(fileURLToPath(new URL("../", import.meta.url)));
  let gitRoot;
  try {
    gitRoot = path.resolve(execFileSync("git", ["rev-parse", "--show-toplevel"], {
      cwd: scriptRepoRoot,
      encoding: "utf8",
    }).trim());
    if (fs.realpathSync(gitRoot) !== fs.realpathSync(scriptRepoRoot)) {
      throw new Error("repository root mismatch");
    }
  } catch (error) {
    console.error(`Cannot verify repository root: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 2;
    return;
  }

  const inputAbs = path.resolve(process.cwd(), args.input);
  const metadataAbs = path.resolve(process.cwd(), args.metadata);
  const policyFailure = (message) => {
    console.error(message);
    process.exitCode = 2;
  };
  if (inputAbs === metadataAbs) {
    policyFailure("Input and metadata paths must differ");
    return;
  }
  if (fs.existsSync(metadataAbs)) {
    try {
      if (fs.realpathSync(metadataAbs) === fs.realpathSync(inputAbs)) {
        policyFailure("Input and metadata paths must differ");
        return;
      }
    } catch (error) {
      policyFailure(`Cannot resolve input paths: ${error instanceof Error ? error.message : String(error)}`);
      return;
    }
  }
  if (!inside(scriptRepoRoot, inputAbs) || !inside(scriptRepoRoot, metadataAbs)) {
    policyFailure("Input and metadata paths must stay inside this repository");
    return;
  }
  for (const target of [inputAbs, metadataAbs]) {
    const relative = path.relative(scriptRepoRoot, target);
    const ignored = spawnSync("git", ["check-ignore", "-q", "--", relative], {
      cwd: scriptRepoRoot,
      stdio: "ignore",
    });
    if (ignored.error !== undefined || ignored.status !== 0) {
      policyFailure(`Path is not ignored by Git: ${relative}`);
      return;
    }
    const tracked = spawnSync("git", ["ls-files", "--error-unmatch", "--", relative], {
      cwd: scriptRepoRoot,
      stdio: "ignore",
    });
    if (tracked.error !== undefined || tracked.status === 0) {
      policyFailure(`Path is tracked by Git: ${relative}`);
      return;
    }
  }
  if (inside(path.join(scriptRepoRoot, "app"), metadataAbs)
    || inside(path.join(scriptRepoRoot, "build"), metadataAbs)) {
    policyFailure("Metadata target is inside a production or generated asset directory");
    return;
  }
  const trackedMedia = spawnSync("git", ["ls-files", "--", "*.mp4"], {
    cwd: scriptRepoRoot,
    encoding: "utf8",
  });
  if (trackedMedia.error !== undefined || trackedMedia.status !== 0 || trackedMedia.stdout.trim() !== "") {
    policyFailure("Tracked MP4 files are not allowed");
    return;
  }

  let inputPolicy;
  try {
    inputPolicy = validateInputPathPolicy(scriptRepoRoot, inputAbs);
  } catch (error) {
    policyFailure(`Cannot validate input path: ${error instanceof Error ? error.message : String(error)}`);
    return;
  }
  if (inputPolicy !== null) {
    policyFailure(inputPolicy);
    return;
  }

  let inputStat;
  try {
    inputStat = fs.lstatSync(inputAbs);
  } catch (error) {
    console.error(`Input is unavailable: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 3;
    return;
  }
  if (inputStat.isSymbolicLink() || !inputStat.isFile()) {
    policyFailure("Input must be a non-symlink regular file");
    return;
  }

  const metadataParent = path.dirname(metadataAbs);
  let nearest = metadataParent;
  while (!fs.existsSync(nearest)) {
    const parent = path.dirname(nearest);
    if (parent === nearest) {
      policyFailure("Metadata parent has no existing ancestor");
      return;
    }
    nearest = parent;
  }
  try {
    if (!inside(fs.realpathSync(scriptRepoRoot), fs.realpathSync(nearest))) {
      policyFailure("Metadata parent escapes the repository");
      return;
    }
  } catch (error) {
    policyFailure(`Cannot resolve metadata parent: ${error instanceof Error ? error.message : String(error)}`);
    return;
  }
  const parentRelative = path.relative(scriptRepoRoot, metadataParent);
  let cursor = scriptRepoRoot;
  for (const component of parentRelative.split(path.sep)) {
    if (!component) continue;
    cursor = path.join(cursor, component);
    if (!fs.existsSync(cursor)) break;
    const stat = fs.lstatSync(cursor);
    if (stat.isSymbolicLink() || !stat.isDirectory()) {
      policyFailure("Metadata parent contains a symlink or non-directory component");
      return;
    }
  }
  if (fs.existsSync(metadataAbs)) {
    const stat = fs.lstatSync(metadataAbs);
    if (stat.isSymbolicLink() || !stat.isFile()) {
      policyFailure("Metadata target must be a non-symlink regular file");
      return;
    }
  }

  let fd;
  try {
    fs.accessSync(inputAbs, fs.constants.R_OK);
    fd = fs.openSync(inputAbs, "r");
  } catch (error) {
    console.error(`Input is unreadable: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 3;
    return;
  }
  let stat;
  let container;
  try {
    try {
      stat = fs.fstatSync(fd);
      if (!stat.isFile() || stat.size <= 0 || !Number.isSafeInteger(stat.size)) {
        throw new InputIoError("Input is not a non-empty regular file");
      }
    } catch (error) {
      console.error(`Cannot stat input: ${error instanceof Error ? error.message : String(error)}`);
      process.exitCode = 3;
      return;
    }
    const reader = {
      byteLength: stat.size,
      readSlice(offset, length) {
        if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length)
          || offset < 0 || length < 0 || offset + length > stat.size) {
          throw new InputIoError("Invalid input slice bounds");
        }
        if (length > 65536) {
          throw new Mp4MetadataError("invalid-slice", "MP4 metadata slice exceeds 65536 bytes");
        }
        const buffer = Buffer.alloc(length);
        let filled = 0;
        while (filled < length) {
          let count;
          try {
            count = fs.readSync(fd, buffer, filled, length - filled, offset + filled);
          } catch (error) {
            throw new InputIoError(error instanceof Error ? error.message : String(error));
          }
          if (count === 0) throw new InputIoError("Unexpected end of input");
          filled += count;
        }
        return buffer;
      },
    };
    try {
      container = inspectMp4(reader);
    } catch (error) {
      console.error(error instanceof Error ? error.message : String(error));
      process.exitCode = error instanceof InputIoError ? 3 : 4;
      return;
    }
  } finally {
    fs.closeSync(fd);
  }

  let sha256;
  let streamBytes = 0;
  try {
    const hash = crypto.createHash("sha256");
    for await (const chunk of fs.createReadStream(inputAbs)) {
      hash.update(chunk);
      streamBytes += chunk.length;
    }
    if (!Number.isSafeInteger(streamBytes) || streamBytes !== stat.size) {
      throw new InputIoError("Streamed byte count differs from file size");
    }
    sha256 = hash.digest("hex");
  } catch (error) {
    console.error(`Cannot hash input: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 3;
    return;
  }

  if (!Number.isSafeInteger(stat.size) || stat.size <= 0
    || !/^[0-9a-f]{64}$/.test(sha256)
    || !Number.isSafeInteger(container.dimensions.codedWidth)
    || !Number.isSafeInteger(container.dimensions.codedHeight)
    || container.dimensions.codedWidth <= 0
    || container.dimensions.codedHeight <= 0
    || !/^(0|[1-9][0-9]*)$/.test(container.duration.durationMicroseconds)) {
    console.error("Container metadata self-check failed");
    process.exitCode = 4;
    return;
  }

  const metadata = {
    format: 1,
    inspectionScope: "container-metadata-and-read-access",
    suitabilityClaim: "not-evaluated",
    path: inputAbs,
    byteSize: stat.size,
    sha256,
    mediaFormat: container.mediaFormat,
    dimensions: container.dimensions,
    duration: container.duration,
    tracks: container.tracks,
    reportedByUser: { multipleRoutes: true, noPeople: true },
    distributionPermission: "not-established",
  };
  const temporary = path.join(
    path.dirname(metadataAbs),
    `.${path.basename(metadataAbs)}.${process["pid"]}.${crypto.randomBytes(6).toString("hex")}.tmp`,
  );
  try {
    fs.mkdirSync(path.dirname(metadataAbs), { recursive: true });
    fs.writeFileSync(temporary, `${JSON.stringify(metadata, null, 2)}\n`, { flag: "wx" });
    fs.renameSync(temporary, metadataAbs);
  } catch (error) {
    if (fs.existsSync(temporary)) fs.unlinkSync(temporary);
    console.error(`Cannot write metadata: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 3;
    return;
  }
  console.log(`Wrote real-wall container metadata to ${metadataAbs}`);
}

const isMain = process.argv[1] !== undefined
  && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
if (isMain) {
  main().catch((error) => {
    console.error(error instanceof Error ? error.message : String(error));
    process.exitCode = 3;
  });
}

import fs from "node:fs";
import path from "node:path";

function inside(root, candidate) {
  const relative = path.relative(root, candidate);
  return relative === "" || (
    relative !== ".."
    && !relative.startsWith(`..${path.sep}`)
    && !path.isAbsolute(relative)
  );
}

function pathExists(candidate) {
  try {
    fs.lstatSync(candidate);
    return true;
  } catch (error) {
    if (error && error.code === "ENOENT") return false;
    throw error;
  }
}

/**
 * Returns an input policy error, or null when path checks pass.
 * Asset paths, repository escapes, and symlink parents are rejected.
 * A missing final input is allowed so the caller can report an I/O error.
 */
export function validateInputPathPolicy(repoRoot, inputAbs) {
  const assetRoots = [path.join(repoRoot, "app"), path.join(repoRoot, "build")];
  if (assetRoots.some((root) => inside(root, inputAbs))) {
    return "Input is inside a production or generated asset directory";
  }

  const inputParent = path.dirname(inputAbs);
  if (!inside(repoRoot, inputParent)) return "Input parent escapes the repository";
  let nearest = inputParent;
  while (!pathExists(nearest)) {
    const parent = path.dirname(nearest);
    if (parent === nearest) return "Input parent has no existing ancestor";
    nearest = parent;
  }

  const parentRelative = path.relative(repoRoot, inputParent);
  let cursor = repoRoot;
  for (const component of parentRelative.split(path.sep)) {
    if (!component) continue;
    cursor = path.join(cursor, component);
    if (!pathExists(cursor)) break;
    const stat = fs.lstatSync(cursor);
    if (stat.isSymbolicLink() || !stat.isDirectory()) {
      return "Input parent contains a symlink or non-directory component";
    }
  }

  const realRepo = fs.realpathSync(repoRoot);
  const realNearest = fs.realpathSync(nearest);
  if (!inside(realRepo, realNearest)) return "Input parent escapes the repository";
  const realAssetRoots = [path.join(realRepo, "app"), path.join(realRepo, "build")];
  if (realAssetRoots.some((root) => inside(root, realNearest))) {
    return "Input resolves inside a production or generated asset directory";
  }

  if (pathExists(inputAbs)) {
    const realInput = fs.realpathSync(inputAbs);
    if (!inside(realRepo, realInput)) return "Input escapes the repository";
    if (realAssetRoots.some((root) => inside(root, realInput))) {
      return "Input resolves inside a production or generated asset directory";
    }
  }
  return null;
}

import { readFileSync } from "node:fs";

const manifest = JSON.parse(
  readFileSync(new URL("../../build/web/.vite/manifest.json", import.meta.url), "utf8"),
);

export function entryModuleUrl(page) {
  const entry = manifest["src/main.ts"];
  if (!entry) {
    throw new Error("The src/main.ts entry is missing from the build manifest");
  }
  return new URL(`/${entry.file}`, page.url()).href;
}

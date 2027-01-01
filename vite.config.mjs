import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const appDir = fileURLToPath(new URL("./app", import.meta.url));

export default defineConfig({
  root: "app",
  publicDir: "../build/wasm",
  cacheDir: "../build/vite-cache",
  build: {
    manifest: true,
    modulePreload: false,
    outDir: "../build/web",
    emptyOutDir: true,
    rollupOptions: {
      input: [`${appDir}/index.html`, `${appDir}/src/main.ts`],
      preserveEntrySignatures: "strict",
    },
  },
  server: {
    host: "127.0.0.1",
    port: 5173,
    strictPort: true,
    fs: {
      strict: true,
      deny: [
        ".env",
        ".env.*",
        "*.{crt,pem}",
        "**/.git/**",
        "**/.pi/**",
        "**/wall.mp4",
      ],
    },
  },
  preview: {
    host: "127.0.0.1",
    port: 4173,
    strictPort: true,
  },
});

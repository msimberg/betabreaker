import { defineConfig } from "vite";

export default defineConfig({
  root: "app",
  publicDir: "../build/wasm",
  cacheDir: "../build/vite-cache",
  build: {
    modulePreload: false,
    outDir: "../build/web",
    emptyOutDir: true,
    rollupOptions: {
      input: ["app/index.html", "app/src/main.ts"],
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

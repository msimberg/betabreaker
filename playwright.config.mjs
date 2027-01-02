import { defineConfig } from "@playwright/test";

const executablePath = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
if (!executablePath) {
  throw new Error("PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH is required");
}

export default defineConfig({
  testDir: "./tests/browser/preview",
  fullyParallel: false,
  workers: 2,
  reporter: "list",
  outputDir: "build/test-results/preview",
  use: {
    baseURL: "http://127.0.0.1:4173",
    headless: true,
    launchOptions: {
      executablePath,
      ignoreDefaultArgs: ["--disable-back-forward-cache"],
    },
  },
  webServer: {
    command: "npm run preview",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: false,
    stdout: "pipe",
    stderr: "pipe",
  },
});

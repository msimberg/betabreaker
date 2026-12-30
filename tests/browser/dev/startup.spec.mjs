import { expect, test } from "@playwright/test";

test("development assets initialize the real WASM owner", async ({ page }) => {
  const workers = [];
  page.on("worker", (worker) => workers.push(worker));
  const wasmResponsePromise = page.waitForResponse(
    (response) => response.url().endsWith("/analysis_bg.wasm"),
  );

  await page.goto("/");
  const wasmResponse = await wasmResponsePromise;
  expect(wasmResponse.ok()).toBe(true);
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#create")).toBeEnabled();
  expect(workers).toHaveLength(1);
});

import { expect, test } from "@playwright/test";

async function entryModuleUrl(page) {
  const source = await page.locator('script[type="module"]').getAttribute("src");
  if (!source) {
    throw new Error("The entry module script is missing");
  }
  return new URL(source, page.url()).href;
}

async function loadClient(page) {
  const url = await entryModuleUrl(page);
  return page.evaluate(async (moduleUrl) => {
    const module = await import(moduleUrl);
    return {
      ready: await module.analysisClient.start().then(
        () => true,
        (error) => ({ name: error.name, message: error.message }),
      ),
    };
  }, url);
}

test("loads real WASM and reports Ready from one worker", async ({ page }) => {
  let releaseWasm;
  const wasmGate = new Promise((resolve) => {
    releaseWasm = resolve;
  });
  const workers = [];
  page.on("worker", (worker) => workers.push(worker));
  await page.route("**/analysis_bg.wasm", async (route) => {
    await wasmGate;
    await route.continue();
  });

  const workerPromise = page.waitForEvent("worker");
  const wasmResponsePromise = page.waitForResponse(
    (response) => response.url().endsWith("/analysis_bg.wasm"),
  );
  await page.goto("/", { waitUntil: "domcontentloaded" });
  await expect(page.locator("#status")).toHaveText("Loading");
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();

  releaseWasm();
  const wasmResponse = await wasmResponsePromise;
  const worker = await workerPromise;
  expect(wasmResponse.ok()).toBe(true);
  expect(wasmResponse.request().resourceType()).toBe("fetch");
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#status")).toHaveAttribute("data-state", "ready");
  await expect(page.locator("#create")).toBeEnabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  expect(workers).toHaveLength(1);
  expect(worker.url()).toContain("worker");
});

test("creates, disposes, and recreates Rust-owned sessions", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");

  await page.locator("#create").click();
  await expect(page.locator("#status")).toHaveText("Session created");
  await expect(page.locator("#create")).toBeEnabled();
  await expect(page.locator("#dispose")).toBeEnabled();
  const firstId = await page.locator("#session").textContent();
  expect(firstId).toMatch(/Session ID: [1-9][0-9]*/);

  await page.locator("#dispose").click();
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#dispose")).toBeDisabled();

  await page.locator("#create").click();
  await expect(page.locator("#status")).toHaveText("Session created");
  const secondId = await page.locator("#session").textContent();
  expect(secondId).not.toEqual(firstId);
});

test("controls suppress duplicate submission while Rust work is pending", async ({ page }) => {
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const worker = await workerPromise;
  await worker.evaluate(() => {
    const postMessage = self.postMessage.bind(self);
    self.postMessage = (message) => {
      if (typeof message === "string" && message.includes('"type":"accepted"')) {
        setTimeout(() => postMessage(message), 200);
      } else {
        postMessage(message);
      }
    };
  });

  await page.locator("#create").evaluate((button) => {
    button.click();
    button.click();
  });
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  await expect(page.locator("#status")).toHaveText("Session created");
  await expect(page.locator("#error")).toHaveText("");
  await expect(page.locator("#create")).toBeEnabled();
  await expect(page.locator("#dispose")).toBeEnabled();
});

test("contains no analysis-result fields", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("main")).not.toContainText(/frame|geometry|route|beta/i);
  await expect(page.locator('[id*="frame"], [id*="wall"], [id*="route"], [id*="beta"]')).toHaveCount(0);
});

test("a real WASM request failure uses only initialization failure", async ({ page }) => {
  const workerPromise = page.waitForEvent("worker");
  await page.route("**/analysis_bg.wasm", (route) => route.abort("failed"));
  await page.goto("/", { waitUntil: "domcontentloaded" });
  const worker = await workerPromise;
  const workerClosed = new Promise((resolve) => worker.once("close", resolve));

  await expect(page.locator("#status")).toHaveAttribute("data-state", "initialization-error");
  await expect(page.locator("#status")).toContainText("Initialization error:");
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  await expect(page.locator("#session")).toHaveText("No session");
  await workerClosed;

  const result = await loadClient(page);
  expect(result.ready).toMatchObject({ name: "InitializationError" });
  await expect(page.locator("#status")).not.toContainText("Fatal runtime error");
  await expect(page.locator("#status")).not.toHaveText("Ready");
});

test("an uncaught worker exception uses fatal runtime cleanup", async ({ page }) => {
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  await page.locator("#create").click();
  await expect(page.locator("#session")).toContainText("Session ID:");
  const worker = await workerPromise;
  const workerClosed = new Promise((resolve) => worker.once("close", resolve));

  await worker.evaluate(() => {
    setTimeout(() => {
      throw new Error("injected fatal runtime failure");
    }, 0);
  });
  await expect(page.locator("#status")).toHaveAttribute("data-state", "fatal-runtime");
  await expect(page.locator("#status")).toContainText("injected fatal runtime failure");
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#status")).not.toContainText("Initialization error");
  await workerClosed;
});

test("duplicate UI creation preserves the original Rust session", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  await page.locator("#create").click();
  await expect(page.locator("#session")).toContainText("Session ID:");
  const originalId = await page.locator("#session").textContent();

  await page.locator("#create").click();
  await expect(page.locator("#error")).toContainText("session-exists");
  await expect(page.locator("#status")).toHaveText("Session created");
  await expect(page.locator("#session")).toHaveText(originalId);

  await page.locator("#dispose").click();
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#session")).toHaveText("No session");
});

test("the real adapter returns every expected code and stays usable", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const url = await entryModuleUrl(page);

  const results = await page.evaluate(async (moduleUrl) => {
    const { analysisClient: client } = await import(moduleUrl);
    const capture = async (operation) => {
      try {
        return { value: await operation };
      } catch (error) {
        return { code: error.code, name: error.name, message: error.message };
      }
    };

    const noSession = await capture(client.disposeSession("1", "1"));
    const created = await client.createSession();
    const firstId = created.snapshot.sessionId;
    const firstRevision = created.snapshot.sessionRevision;
    const invalidId = await capture(client.disposeSession("not-a-number", firstRevision));
    const disposedAfterInvalid = await capture(client.disposeSession(firstId, firstRevision));

    const second = await client.createSession();
    const secondId = second.snapshot.sessionId;
    const mismatch = await capture(client.disposeSession("999", firstRevision));
    const disposedAfterMismatch = await capture(client.disposeSession(secondId, second.snapshot.sessionRevision));

    const third = await client.createSession();
    const thirdId = third.snapshot.sessionId;
    const duplicate = await capture(client.createSession());
    const disposedAfterDuplicate = await capture(client.disposeSession(thirdId, third.snapshot.sessionRevision));

    const fourth = await client.createSession();
    const fourthId = fourth.snapshot.sessionId;
    const malformed = await capture(client.disposeSession(null, fourth.snapshot.sessionRevision));
    const disposedAfterMalformed = await capture(client.disposeSession(fourthId, fourth.snapshot.sessionRevision));

    return {
      noSession,
      firstId,
      invalidId,
      disposedAfterInvalid,
      secondId,
      mismatch,
      disposedAfterMismatch,
      duplicate,
      disposedAfterDuplicate,
      malformed,
      disposedAfterMalformed,
    };
  }, url);

  expect(results.noSession.code).toBe("no-session");
  expect(results.invalidId.code).toBe("invalid-session-id");
  expect(results.mismatch.code).toBe("session-mismatch");
  expect(results.duplicate.code).toBe("session-exists");
  expect(results.malformed.code).toBe("invalid-request");
  expect(results.disposedAfterInvalid.value).toMatchObject({ kind: "disposed" });
  expect(results.disposedAfterMismatch.value).toMatchObject({ kind: "disposed" });
  expect(results.disposedAfterDuplicate.value).toMatchObject({ kind: "disposed" });
  expect(results.disposedAfterMalformed.value).toMatchObject({ kind: "disposed" });
  expect(results.secondId).not.toBe(results.firstId);
  await expect(page.locator("#status")).not.toHaveAttribute("data-state", "fatal-runtime");
});

import { expect, test } from "@playwright/test";

async function entryModuleUrl(page) {
  const source = await page.locator('script[type="module"]').getAttribute("src");
  if (!source) {
    throw new Error("The entry module script is missing");
  }
  return new URL(source, page.url()).href;
}

async function dispatchControl(page, id) {
  await page.locator(`#${id}`).evaluate((button) => {
    button.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
}

async function readiness(page) {
  const url = await entryModuleUrl(page);
  return page.evaluate(async (moduleUrl) => {
    const { analysisClient } = await import(moduleUrl);
    return analysisClient.readiness;
  }, url);
}

async function navigationSnapshot(page, moduleUrl) {
  return page.evaluate(async (url) => {
    const observation = globalThis.__navigationObservation;
    const { analysisClient } = await import(url);
    if (observation.clientId === null) {
      observation.clientId = crypto.randomUUID();
      observation.client = analysisClient;
    }
    return {
      documentId: observation.documentId,
      clientId: observation.clientId,
      sameClient: observation.client === analysisClient,
      workerId: observation.workerId,
      analysisWorkerConstructions: observation.analysisWorkerConstructions,
      readiness: analysisClient.readiness,
      events: observation.events,
    };
  }, moduleUrl);
}

test("healthy not-ready operation recovers after real initialization", async ({ page }) => {
  let releaseWasm;
  const wasmGate = new Promise((resolve) => {
    releaseWasm = resolve;
  });
  await page.route("**/analysis_bg.wasm", async (route) => {
    await wasmGate;
    await route.continue();
  });
  const wasmResponsePromise = page.waitForResponse(
    (response) => response.url().endsWith("/analysis_bg.wasm"),
  );
  await page.goto("/", { waitUntil: "domcontentloaded" });
  await expect(page.locator("#status")).toHaveText("Loading");

  await dispatchControl(page, "create");
  await expect(page.locator("#error")).toContainText("NotReadyError");
  await expect(page.locator("#error")).toContainText("The analysis worker is not ready");
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  await expect(page.locator("#status")).toHaveText("Loading");
  expect(await readiness(page)).toBe("starting");

  releaseWasm();
  expect((await wasmResponsePromise).ok()).toBe(true);
  await expect(page.locator("#status")).toHaveText("Ready");
  await expect(page.locator("#error")).toHaveText("");
  await expect(page.locator("#create")).toBeEnabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  expect(await readiness(page)).toBe("ready");

  await page.locator("#create").click();
  await expect(page.locator("#status")).toHaveText("Session created");
  await expect(page.locator("#session")).toContainText("Session ID:");
  await expect(page.locator("#dispose")).toBeEnabled();
});

test("actual singleton close is visible and terminates its worker", async ({ page }) => {
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  await page.locator("#create").click();
  await expect(page.locator("#status")).toHaveText("Session created");
  const worker = await workerPromise;
  const workerClosed = new Promise((resolve) => worker.once("close", resolve));
  const url = await entryModuleUrl(page);

  await page.evaluate(async (moduleUrl) => {
    const { analysisClient } = await import(moduleUrl);
    analysisClient.close();
  }, url);
  await dispatchControl(page, "create");

  await expect(page.locator("#status")).toHaveAttribute("data-state", "closed");
  await expect(page.locator("#status")).toContainText("ClientClosedError");
  await expect(page.locator("#status")).not.toHaveText("Ready");
  await expect(page.locator("#status")).not.toHaveText("Session created");
  await expect(page.locator("#session")).toHaveText("No session");
  await expect(page.locator("#create")).toBeDisabled();
  await expect(page.locator("#dispose")).toBeDisabled();
  expect(await readiness(page)).toBe("closed");
  await workerClosed;
});

test("controlled pagehide inputs select retention and unload cleanup", async ({ page }) => {
  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  const worker = await workerPromise;
  let workerClosed = false;
  worker.once("close", () => {
    workerClosed = true;
  });

  await page.evaluate(() => {
    globalThis.dispatchEvent(new PageTransitionEvent("pagehide", { persisted: true }));
  });
  console.log("Controlled pagehide input: persisted=true; the document remains open.");
  expect(await readiness(page)).toBe("ready");
  expect(workerClosed).toBe(false);
  await page.locator("#create").click();
  await expect(page.locator("#session")).toContainText("Session ID:");

  const closed = new Promise((resolve) => worker.once("close", resolve));
  await page.evaluate(() => {
    globalThis.dispatchEvent(new PageTransitionEvent("pagehide", { persisted: false }));
  });
  console.log("Controlled pagehide input: persisted=false; close and cleanup are required.");
  await closed;
  expect(await readiness(page)).toBe("closed");
  expect(workerClosed).toBe(true);
  await dispatchControl(page, "dispose");
  await expect(page.locator("#status")).toHaveAttribute("data-state", "closed");
  await expect(page.locator("#status")).toContainText("ClientClosedError");
  await expect(page.locator("#session")).toHaveText("No session");
});

test("real navigation reports cached restoration or fresh initialization", async ({ page }) => {
  const lifecycleEvents = [];
  const workers = [];
  let wasmResponses = 0;
  page.on("console", (message) => {
    const text = message.text();
    if (text.startsWith("navigation:")) {
      lifecycleEvents.push(JSON.parse(text.slice("navigation:".length)));
    }
  });
  page.on("worker", (worker) => workers.push(worker));
  page.on("response", (response) => {
    if (response.url().endsWith("/analysis_bg.wasm")) {
      wasmResponses += 1;
    }
  });
  await page.addInitScript(() => {
    const observation = {
      documentId: crypto.randomUUID(),
      clientId: null,
      client: null,
      workerId: null,
      worker: null,
      analysisWorkerConstructions: 0,
      events: [],
    };
    Object.defineProperty(globalThis, "__navigationObservation", { value: observation });
    const NativeWorker = globalThis.Worker;
    globalThis.Worker = new Proxy(NativeWorker, {
      construct(target, args) {
        const worker = Reflect.construct(target, args);
        if (args[1]?.name === "analysis") {
          observation.workerId = crypto.randomUUID();
          observation.worker = worker;
          observation.analysisWorkerConstructions += 1;
        }
        return worker;
      },
    });
    const record = (type, event) => {
      const entry = { type, persisted: event.persisted, documentId: observation.documentId };
      observation.events.push(entry);
      console.log(`navigation:${JSON.stringify(entry)}`);
    };
    globalThis.addEventListener("pagehide", (event) => record("pagehide", event));
    globalThis.addEventListener("pageshow", (event) => record("pageshow", event));
  });

  const workerPromise = page.waitForEvent("worker");
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("Ready");
  await page.locator("#create").click();
  await expect(page.locator("#status")).toHaveText("Session created");
  const originalSession = await page.locator("#session").textContent();
  const originalWorker = await workerPromise;
  let originalWorkerClosed = false;
  originalWorker.once("close", () => {
    originalWorkerClosed = true;
  });
  const url = await entryModuleUrl(page);
  const before = await navigationSnapshot(page, url);

  await page.goto("about:blank");
  await page.goBack({ waitUntil: "commit" });
  const after = await navigationSnapshot(page, url);
  const originalPagehide = lifecycleEvents.find(
    (event) => event.documentId === before.documentId && event.type === "pagehide",
  );
  const restoredPageshow = after.events.at(-1);
  const mode = before.documentId === after.documentId
    && before.clientId === after.clientId
    && after.sameClient
    && before.workerId === after.workerId
    && originalPagehide?.persisted === true
    && restoredPageshow?.type === "pageshow"
    && restoredPageshow.persisted === true
    ? "cached-restore"
    : before.documentId !== after.documentId && before.clientId !== after.clientId
      ? "fresh-document"
      : "unclassified";
  console.log(JSON.stringify({
    check: "real Chromium navigation",
    mode,
    originalPagehide,
    restoredPageshow,
    before,
    after,
    workerCount: workers.length,
    wasmResponses,
    cachedRestorationVerified: mode === "cached-restore",
    playwrightOriginalWorkerCloseObserved: originalWorkerClosed,
    note: mode === "fresh-document" ? "Cached restoration was not verified in this run." : undefined,
  }));
  expect(mode).not.toBe("unclassified");

  if (mode === "cached-restore") {
    await expect(page.locator("#status")).toHaveText("Session created");
    await expect(page.locator("#session")).toHaveText(originalSession);
    await expect(page.locator("#create")).toBeEnabled();
    await expect(page.locator("#dispose")).toBeEnabled();
    expect(after.readiness).toBe("ready");
    expect(workers).toHaveLength(1);
    expect(workers[0]).toBe(originalWorker);
    expect(before.workerId).toBe(after.workerId);
    expect(after.analysisWorkerConstructions).toBe(1);
    expect(wasmResponses).toBe(1);

    await page.locator("#dispose").click();
    await expect(page.locator("#status")).toHaveText("Ready");
    await page.locator("#create").click();
    await expect(page.locator("#status")).toHaveText("Session created");
    const replacementSession = await page.locator("#session").textContent();
    expect(replacementSession).not.toBe(originalSession);
    expect(Number(replacementSession.replace("Session ID: ", ""))).toBeGreaterThan(
      Number(originalSession.replace("Session ID: ", "")),
    );
    expect(workers).toHaveLength(1);
    const afterOperations = await navigationSnapshot(page, url);
    expect(afterOperations.clientId).toBe(before.clientId);
    expect(afterOperations.workerId).toBe(before.workerId);
    expect(afterOperations.analysisWorkerConstructions).toBe(1);
    expect(wasmResponses).toBe(1);
  } else {
    await expect(page.locator("#status")).toHaveText("Ready");
    await expect(page.locator("#session")).toHaveText("No session");
    await expect(page.locator("#create")).toBeEnabled();
    await expect(page.locator("#dispose")).toBeDisabled();
    expect(originalPagehide).toMatchObject({ type: "pagehide" });
    expect(typeof originalPagehide?.persisted).toBe("boolean");
    expect(restoredPageshow).toMatchObject({ type: "pageshow", persisted: false });
    expect(workers).toHaveLength(2);
    expect(workers[1]).not.toBe(originalWorker);
    expect(after.workerId).not.toBe(before.workerId);
    expect(after.analysisWorkerConstructions).toBe(1);
    await expect.poll(() => originalWorkerClosed).toBe(true);
    expect(wasmResponses).toBe(2);

    await page.locator("#create").click();
    await expect(page.locator("#status")).toHaveText("Session created");
    await page.locator("#dispose").click();
    await expect(page.locator("#status")).toHaveText("Ready");
    expect(workers).toHaveLength(2);
  }
});

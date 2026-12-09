import type { Page } from "@playwright/test";
import { createAccount } from "../support/flows";
import { expect, test } from "../support/test";

const KB = 1024;
const PAGE_BUDGET = 20 * KB;
const STYLES_AND_SCRIPTS_BUDGET = 60 * KB;
const RESPONSE_BUDGET_MS = 100;
const RESPONSE_SAMPLES = 7;

type Download = { path: string; type: string; bytes: number; cache: string | undefined };

async function downloadsFor(page: Page, path: string): Promise<Download[]> {
  const downloads: Promise<Download>[] = [];
  page.on("response", (response) => {
    downloads.push(
      response.request().sizes().then((sizes) => ({
        path: new URL(response.url()).pathname,
        type: response.request().resourceType(),
        bytes: sizes.responseBodySize,
        cache: response.headers()["cache-control"],
      })),
    );
  });
  await page.goto(path, { waitUntil: "networkidle" });
  return Promise.all(downloads);
}

const total = (downloads: Download[]) => downloads.reduce((sum, download) => sum + download.bytes, 0);

for (const path of ["/", "/login", "/pricing"]) {
  test(`${path} stays within its download budget`, async ({ page }) => {
    const downloads = await downloadsFor(page, path);
    const document = downloads.filter((download) => download.type === "document");
    const stylesAndScripts = downloads.filter((download) => ["stylesheet", "script"].includes(download.type));

    expect(stylesAndScripts.length).toBeGreaterThan(1);
    expect(total(document)).toBeLessThanOrEqual(PAGE_BUDGET);
    expect(total(stylesAndScripts)).toBeLessThanOrEqual(STYLES_AND_SCRIPTS_BUDGET);
  });
}

for (const path of ["/", "/login", "/pricing"]) {
  test(`${path} is answered within its time budget`, async ({ request, browserName }) => {
    test.skip(browserName !== "chromium", "The server's answer time doesn't depend on the browser");
    const times: number[] = [];
    for (let sample = 0; sample < RESPONSE_SAMPLES; sample++) {
      const started = performance.now();
      const response = await request.get(path);
      await response.body();
      times.push(performance.now() - started);
      expect(response.status()).toBe(200);
    }
    const median = times.sort((a, b) => a - b)[Math.floor(RESPONSE_SAMPLES / 2)];

    expect(median, `median of ${RESPONSE_SAMPLES} requests to ${path}`).toBeLessThanOrEqual(RESPONSE_BUDGET_MS);
  });
}

test("styles and scripts have a fingerprinted address browsers can keep for good", async ({ page }) => {
  const downloads = await downloadsFor(page, "/");
  const stylesAndScripts = downloads.filter((download) => ["stylesheet", "script"].includes(download.type));

  for (const download of stylesAndScripts) {
    expect(download.path, download.path).toMatch(/-[0-9a-f]{16}\.(css|js)$/);
    expect(download.cache, download.path).toBe("public, max-age=31536000, immutable");
  }
});

test("signed-in browsers can keep styles and scripts for good too", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Asset Cacher");

  const downloads = await downloadsFor(page, "/account");
  const stylesAndScripts = downloads.filter((download) => ["stylesheet", "script"].includes(download.type));

  expect(stylesAndScripts.length).toBeGreaterThan(1);
  for (const download of stylesAndScripts) {
    expect(download.cache, download.path).toBe("public, max-age=31536000, immutable");
  }
});

test("styles and scripts are compressed on the way to the browser", async ({ page, request }) => {
  const downloads = await downloadsFor(page, "/");
  const stylesheet = downloads.find((download) => download.type === "stylesheet")!;

  const response = await request.get(stylesheet.path, { headers: { "Accept-Encoding": "br" } });

  expect(response.headers()["content-encoding"]).toBe("br");
});

test("fonts carry a version in their address and can be kept for good", async ({ page, request }) => {
  const downloads = await downloadsFor(page, "/");
  const stylesheet = downloads.find((download) => download.type === "stylesheet")!;
  const css = await (await request.get(stylesheet.path)).text();
  const fonts = [...css.matchAll(/url\((\/assets\/fonts\/[^)]+)\)/g)].map((match) => match[1]);

  expect(fonts.length).toBeGreaterThan(0);
  for (const font of fonts) {
    expect(font).toMatch(/\.woff2\?v=[0-9a-f]{16}$/);
    const response = await request.get(font);
    expect(response.status(), font).toBe(200);
    expect(response.headers()["cache-control"], font).toBe("public, max-age=31536000, immutable");
  }
});

import { test as base, type ConsoleMessage, expect, type TestInfo } from "@playwright/test";
import { isBeingBuilt, unbuiltScenarios } from "./specs";
import { guardBrowser, guardContext, isLeaving } from "./navigation";
import { adoptStyles } from "./styles";

type Fixtures = {
  allowedConsoleErrors: RegExp[];
  holdToasts: boolean;
  runUnbuilt: boolean;
  expectUnbuiltToFail: void;
  failOnJavaScriptErrors: void;
  holdToastsOpen: void;
};

const HELD_TOAST_CSS =
  ".a-toaster--is-open { animation-play-state: paused !important; pointer-events: none !important; }";

const INLINE_STYLE_REFUSED =
  /^Refused to apply a stylesheet because its hash, its nonce, or 'unsafe-inline' does not appear in the style-src directive/;

const RUNTIME_ERROR = "[topcoat] ";
const FAILED_REQUEST = /^TypeError: (Load failed|NetworkError when attempting to fetch resource\.|Failed to fetch)$/;

async function describe(message: ConsoleMessage, text: string): Promise<string | null> {
  if (!text.startsWith(RUNTIME_ERROR) || !text.includes("JSHandle@")) return text;
  const error = message.args()[1];
  const described = await error?.evaluate((value) => String(value)).catch(() => null);
  return described ? `${RUNTIME_ERROR}${described}` : null;
}

function failedRequest(described: string | null): boolean {
  if (described === null) return true;
  return described.startsWith(RUNTIME_ERROR) && FAILED_REQUEST.test(described.slice(RUNTIME_ERROR.length));
}

function fromFailureScreenshot(browserName: string, testInfo: TestInfo, text: string): boolean {
  return browserName === "webkit" && testInfo.errors.length > 0 && INLINE_STYLE_REFUSED.test(text);
}

export const test = base.extend<Fixtures>({
  browser: [
    async ({ browser }, use) => {
      guardBrowser(browser);
      await use(browser);
    },
    { scope: "worker" },
  ],
  context: async ({ context }, use) => {
    guardContext(context);
    await use(context);
  },
  allowedConsoleErrors: [[], { option: true }],
  holdToasts: [true, { option: true }],
  runUnbuilt: [false, { option: true }],

  expectUnbuiltToFail: [
    async ({ runUnbuilt }, use, testInfo) => {
      const id = testInfo.title.match(/^(S\d+)\b/)?.[1];
      if (!runUnbuilt && id && testInfo.file.includes("/scenarios/") && !isBeingBuilt(testInfo.file)) {
        const unbuilt = unbuiltScenarios(testInfo.file);
        testInfo.fail(
          unbuilt.includes(id),
          `${id} is listed as unbuilt in its spec; once it passes, remove it from the spec's unbuilt: line`,
        );
      }
      await use();
    },
    { auto: true },
  ],

  holdToastsOpen: [
    async ({ page, holdToasts }, use) => {
      if (holdToasts) {
        await page.addInitScript(adoptStyles, HELD_TOAST_CSS);
      }
      await use();
    },
    { auto: true },
  ],

  failOnJavaScriptErrors: [
    async ({ page, allowedConsoleErrors, browserName }, use, testInfo) => {
      const errors: string[] = [];
      const checks: Promise<void>[] = [];

      page.on("pageerror", (error) => {
        errors.push(`Uncaught exception: ${error.message}`);
      });

      page.on("console", (message) => {
        if (message.type() !== "error") return;
        const text = message.text();
        if (allowedConsoleErrors.some((pattern) => pattern.test(text))) return;
        if (fromFailureScreenshot(browserName, testInfo, text)) return;
        const leaving = isLeaving(page);
        checks.push(
          (async () => {
            const described = await describe(message, text);
            if (leaving && failedRequest(described)) return;
            errors.push(`Console error: ${described ?? text}`);
          })(),
        );
      });

      await use();
      await Promise.all(checks);

      expect(errors, "the page logged JavaScript errors").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };

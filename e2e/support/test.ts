import { test as base, expect, type TestInfo } from "@playwright/test";
import { isBeingBuilt, unbuiltScenarios } from "./specs";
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

function fromFailureScreenshot(browserName: string, testInfo: TestInfo, text: string): boolean {
  return browserName === "webkit" && testInfo.errors.length > 0 && INLINE_STYLE_REFUSED.test(text);
}

export const test = base.extend<Fixtures>({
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

      page.on("pageerror", (error) => {
        errors.push(`Uncaught exception: ${error.message}`);
      });

      page.on("console", (message) => {
        if (message.type() !== "error") return;
        const text = message.text();
        if (allowedConsoleErrors.some((pattern) => pattern.test(text))) return;
        if (fromFailureScreenshot(browserName, testInfo, text)) return;
        errors.push(`Console error: ${text}`);
      });

      await use();

      expect(errors, "the page logged JavaScript errors").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };

import type { Page } from "@playwright/test";

type Recorder = { times: Record<string, number> };

function recordWhenShown(texts: string[]) {
  const recorder: Recorder = { times: {} };
  (window as unknown as { __textTimes: Recorder }).__textTimes = recorder;
  const check = () => {
    const shown = document.body?.innerText ?? "";
    for (const text of texts) {
      if (recorder.times[text] === undefined && shown.includes(text)) {
        recorder.times[text] = performance.now();
      }
    }
  };
  setInterval(check, 20);
}

export async function watchTextTimes(page: Page, texts: string[]) {
  await page.addInitScript(recordWhenShown, texts);
}

export async function textTimes(page: Page): Promise<Record<string, number>> {
  return page.evaluate(
    () => (window as unknown as { __textTimes?: Recorder }).__textTimes?.times ?? {},
  );
}

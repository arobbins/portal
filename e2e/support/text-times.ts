import type { Page } from "@playwright/test";

type Recorder = { times: Record<string, number>; check: () => void };

function recordWhenShown(texts: string[]) {
  const recorder: Recorder = { times: {}, check: () => undefined };
  (window as unknown as { __textTimes: Recorder }).__textTimes = recorder;
  recorder.check = () => {
    const shown = document.body?.innerText ?? "";
    for (const text of texts) {
      if (recorder.times[text] === undefined && shown.includes(text)) {
        recorder.times[text] = performance.now();
      }
    }
  };
  new MutationObserver(recorder.check).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    characterData: true,
  });
  setInterval(recorder.check, 20);
}

export async function watchTextTimes(page: Page, texts: string[]) {
  await page.addInitScript(recordWhenShown, texts);
}

export async function textTimes(page: Page): Promise<Record<string, number>> {
  return page.evaluate(() => {
    const recorder = (window as unknown as { __textTimes?: Recorder }).__textTimes;
    recorder?.check();
    return recorder?.times ?? {};
  });
}

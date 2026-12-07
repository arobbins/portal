import { expect, test } from "../support/test";

const NOTICE_CLICK_TIMEOUT_MS = 2_000;
const NOTICE_FADE_TIMEOUT_MS = 5_000;
const NOTICE_TIMEOUT_MS = 30_000;

test("clicking a dismissible notice fades it out and removes it", async ({ page }) => {
  await page.goto("/styleguide");
  const notice = page.getByText("Info: This is a dismissible notice.");
  await expect(notice).toBeVisible();

  await expect(async () => {
    if (await notice.isVisible()) await notice.click({ timeout: NOTICE_CLICK_TIMEOUT_MS });
    await expect(notice).toBeHidden({ timeout: NOTICE_FADE_TIMEOUT_MS });
  }).toPass({ timeout: NOTICE_TIMEOUT_MS });
});

test("plain notices can't be dismissed", async ({ page }) => {
  await page.goto("/styleguide");
  const notice = page.getByText("Info: This is a notice.", { exact: true });

  await notice.click();

  await expect(notice).toBeVisible();
});

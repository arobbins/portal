import type { Locator, Page } from "@playwright/test";
import { createAccount } from "../support/flows";
import { expect, test } from "../support/test";

function control(page: Page, name: string): Locator {
  return page.getByRole("button", { name, exact: true, includeHidden: true });
}

async function expectAllHidden(controls: Locator) {
  await expect(controls).not.toHaveCount(0);
  for (const each of await controls.all()) {
    await expect(each).toHaveCSS("display", "none");
  }
}

test.describe("without JavaScript", () => {
  test.use({ javaScriptEnabled: false });

  test("sign-in says passkeys need JavaScript instead of offering a button that does nothing", async ({
    page,
  }) => {
    await page.goto("/login");

    await expect(page.getByRole("button", { name: "Sign in with a passkey" })).toBeHidden();
    await expect(page.getByText("Signing in with a passkey needs JavaScript.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Sign in", exact: true })).toBeVisible();
  });

  test("buttons that only work with JavaScript are hidden", async ({ page }, testInfo) => {
    await createAccount(page, testInfo, "No Script Buttons");

    await page.goto("/account/settings/authentication");
    await expectAllHidden(control(page, "Show password"));
    await expectAllHidden(control(page, "Copy"));

    await page.goto("/account/settings/time-zone");
    await expectAllHidden(control(page, "Use this device's time zone"));
  });
});

test("with JavaScript, sign-in offers the passkey button and no note", async ({ page }) => {
  await page.goto("/login");

  await expect(page.getByRole("button", { name: "Sign in with a passkey" })).toBeVisible();
  await expect(page.getByText("Signing in with a passkey needs JavaScript.")).toBeHidden();
});

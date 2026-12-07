import type { Page } from "@playwright/test";
import { createAccount } from "../support/flows";
import { stripe, stripeStubUrl, type Delivery } from "../support/stripe";
import { expect, test } from "../support/test";
import { letTimePass } from "../support/time";

const CONFIRMING = "Confirming your payment…";
const CONFIRMED = "You're on Pro!";
const LATE_SCRIPT_MS = 500;

function expectAccepted(deliveries: Delivery[]) {
  for (const delivery of deliveries) {
    expect(delivery.status, `${delivery.type} gets 200`).toBe(200);
  }
}

async function openCheckoutForPro(page: Page) {
  await page.goto("/pricing?billing=monthly");
  await page.locator("main").getByRole("button", { name: "Choose Pro" }).first().click();
  await expect(page).toHaveURL((url) => url.href.startsWith(stripeStubUrl()));
}

async function loadPageScriptLate(page: Page) {
  await page.route(/\/_topcoat\/assets\/topcoat-[^/]*\.js$/, async (route) => {
    await letTimePass(LATE_SCRIPT_MS);
    await route.continue();
  });
}

async function pay(page: Page) {
  await page.getByRole("button", { name: "Pay", exact: true }).click();
  await expect(page).toHaveURL(/\/account\/billing\/plan$/);
}

test("the confirmation modal opens when the page's script loads late", async ({
  page,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Late Script Payer");
  await openCheckoutForPro(page);
  await loadPageScriptLate(page);

  await pay(page);

  await expect(page.getByRole("dialog", { name: CONFIRMING })).toBeVisible();
  expectAccepted(await stripe.send(email, "checkout_completed"));
  await expect(page.getByRole("dialog", { name: CONFIRMED })).toBeVisible({ timeout: 15_000 });
});

test("a payment Stripe confirmed before the return is confirmed when the page's script loads late", async ({
  page,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Late Script Quick Payer");
  await openCheckoutForPro(page);
  let holdReturn = true;
  await page.route(
    (url) => holdReturn && !url.href.startsWith(stripeStubUrl()),
    async (route) => {
      holdReturn = false;
      expectAccepted(await stripe.send(email, "checkout_completed"));
      await route.continue();
    },
  );
  await loadPageScriptLate(page);

  await pay(page);

  expect(holdReturn, "Stripe confirmed before the account got back").toBe(false);
  await expect(page.getByRole("dialog", { name: CONFIRMED })).toBeVisible({ timeout: 15_000 });
});

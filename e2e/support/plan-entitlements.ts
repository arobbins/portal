import { expect, type Page } from "@playwright/test";
import { stripe, stripeStubUrl } from "./stripe";

const PLAN = "/account/billing/plan";

function main(page: Page) {
  return page.locator("main");
}

function planBadge(page: Page, state: string) {
  return page.locator("#your-plan").getByText(new RegExp(`^Status:\\s*(?:${state})$`));
}

async function untilPlanShows(page: Page, check: () => Promise<void>) {
  await expect(async () => {
    await page.goto(PLAN);
    await expect(
      page.getByRole("heading", { name: "Billing", level: 1 }),
    ).toBeVisible();
    await check();
  }).toPass({ timeout: 15_000 });
}

export async function subscribeToPro(page: Page, email: string) {
  await page.goto("/pricing?billing=monthly");
  await main(page)
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name: "Pro", exact: true }) })
    .getByRole("button", { name: "Choose Pro" })
    .first()
    .click();
  await expect(page).toHaveURL(
    new RegExp(
      `^${stripeStubUrl().replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}/checkout/`,
    ),
  );
  await page.getByRole("button", { name: "Pay", exact: true }).click();
  await page.waitForURL((url) => !url.href.startsWith(stripeStubUrl()));
  for (const delivery of await stripe.send(email, "checkout_completed")) {
    expect(delivery.status, `${delivery.type} gets 200`).toBe(200);
  }
  await untilPlanShows(page, () =>
    expect(planBadge(page, "Active")).toBeVisible({ timeout: 1_000 }),
  );
}

export async function endSubscription(page: Page, email: string) {
  for (const delivery of await stripe.send(email, "ended")) {
    expect(delivery.status, `${delivery.type} gets 200`).toBe(200);
  }
  await untilPlanShows(page, () =>
    expect(planBadge(page, "Free")).toBeVisible({ timeout: 1_000 }),
  );
}

async function signedInEmail(page: Page): Promise<string> {
  await page.goto("/account");
  const details = await page.locator("#your-details").innerText();
  const email = details.match(/[^\s@]+@[^\s@]+\.[^\s@]+/)?.[0];
  expect(email, "the account page shows the signed-in email").toBeTruthy();
  return email!;
}

export async function ensurePro(page: Page) {
  await page.goto(PLAN);
  await expect(
    page.getByRole("heading", { name: "Billing", level: 1 }),
  ).toBeVisible();
  if ((await planBadge(page, "Active|Past due|Cancelling").count()) > 0) return;
  await subscribeToPro(page, await signedInEmail(page));
}

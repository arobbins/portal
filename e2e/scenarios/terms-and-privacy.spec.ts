import type { Page, TestInfo } from "@playwright/test";
import { openAdmin } from "../support/admin";
import { bearer, createToken, getMe } from "../support/api";
import { clearTerms } from "../support/console";
import { parseCsv } from "../support/csv";
import { ACCOUNT_PASSWORD, createAccount } from "../support/flows";
import { expect, test } from "../support/test";
import { expectNotShown, expectShown, isShown } from "../support/toasts";
import { readZip } from "../support/zip";

const VERSION = "2026-11-29";
const NOTICE = "We've updated our Terms and Privacy policy.";
const REGISTER_SENTENCE = "By registering, you agree to the Terms and Privacy policy.";
const AGREED_ACTIVITY = `Agreed to the Terms (version ${VERSION})`;
const SHOWN_ACTIVITY = `Shown the updated Terms (version ${VERSION})`;
const ACCOUNT_PAGES = ["/account", "/account/settings/devices", "/account/developer"];

const testWithLiveToasts = test.extend<{ holdToasts: boolean }>({
  holdToasts: [false, { option: true }],
});

function termsToast(page: Page) {
  return page.getByRole("status").filter({ hasText: NOTICE });
}

function readTheTerms(page: Page) {
  const toast = termsToast(page);
  return toast
    .getByRole("button", { name: "Read the Terms" })
    .or(toast.getByRole("link", { name: "Read the Terms" }));
}

function dismiss(page: Page) {
  return termsToast(page).getByRole("button", { name: "Dismiss" });
}

async function expectTermsToast(page: Page, where: string) {
  await expectShown(termsToast(page), `Terms toast on ${where}`);
  await expect(readTheTerms(page)).toBeVisible();
  await expect(dismiss(page)).toBeVisible();
}

function activity(page: Page) {
  return page.locator("#activity").getByRole("listitem");
}

function footer(page: Page) {
  return page.getByRole("contentinfo");
}

async function signInWithoutTermsRecord(page: Page, testInfo: TestInfo): Promise<string> {
  const email = await createAccount(page, testInfo, "Terms Returner");
  clearTerms(email);
  await page.reload();
  return email;
}

async function openUser(page: Page, email: string) {
  await page.getByLabel("Search by email or name").fill(email);
  await page.getByLabel("Search by email or name").press("Enter");
  const row = page.getByRole("row", { name: new RegExp(email) });
  await expect(row).toHaveCount(1);
  await row.getByRole("link").click();
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

async function expectPolicyPage(page: Page, path: string, heading: string) {
  await page.goto(path);
  await expect(page.getByRole("heading", { level: 1, name: heading, exact: true })).toBeVisible();
  await expect(page.getByText("Last updated November 29, 2026")).toBeVisible();
  await expect(page.getByText("Replace before launch:")).toBeVisible();
}

test("S1 the Terms and Privacy pages are public and linked in the footer", async ({
  page,
  browser,
  baseURL,
}, testInfo) => {
  await expectPolicyPage(page, "/terms", "Terms");
  await expectPolicyPage(page, "/privacy", "Privacy policy");

  await page.goto("/");
  await footer(page).getByRole("link", { name: "Terms", exact: true }).click();
  await expect(page).toHaveURL("/terms");
  await footer(page).getByRole("link", { name: "Privacy", exact: true }).click();
  await expect(page).toHaveURL("/privacy");

  const plain = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const plainPage = await plain.newPage();
  await expectPolicyPage(plainPage, "/terms", "Terms");
  await expectPolicyPage(plainPage, "/privacy", "Privacy policy");
  await plain.close();

  await createAccount(page, testInfo, "Footer Reader");
  await footer(page).getByRole("link", { name: "Terms", exact: true }).click();
  await expect(page).toHaveURL("/terms");
  await footer(page).getByRole("link", { name: "Privacy", exact: true }).click();
  await expect(page).toHaveURL("/privacy");
});

test("S2 registering records agreement to the current Terms", async ({ page, browser, baseURL }, testInfo) => {
  await page.goto("/register");
  const sentence = page.getByText(REGISTER_SENTENCE);
  await expect(sentence).toBeVisible();
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  await sentence.getByRole("link", { name: "Terms", exact: true }).click();
  await expect(page).toHaveURL("/terms");
  await page.goto("/register");
  await page.getByText(REGISTER_SENTENCE).getByRole("link", { name: "Privacy policy" }).click();
  await expect(page).toHaveURL("/privacy");

  const email = await createAccount(page, testInfo, "Terms Agreer");
  await expectNotShown(termsToast(page), "no Terms toast on /account");
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: AGREED_ACTIVITY })).toHaveCount(1);
  await expectNotShown(termsToast(page), "no Terms toast on Devices");

  const admin = await browser.newContext({ baseURL });
  const adminPage = await admin.newPage();
  await openAdmin(adminPage);
  await openUser(adminPage, email);
  await expect(
    adminPage.getByText(new RegExp(`Terms: agreed to ${VERSION} on .+`)),
  ).toBeVisible();
  await admin.close();
});

testWithLiveToasts("S3 an account with no record sees the toast until it dismisses it", async ({
  page,
}, testInfo) => {
  await signInWithoutTermsRecord(page, testInfo);

  for (const path of ACCOUNT_PAGES) {
    await page.goto(path);
    await expectTermsToast(page, path);
  }

  await page.goto("/account/settings/devices");
  await expectTermsToast(page, "Devices");
  const redirected = page.waitForResponse(
    (response) =>
      response.request().isNavigationRequest() &&
      response.request().method() === "GET" &&
      new URL(response.url()).pathname === "/account/settings/devices",
  );
  await dismiss(page).click();
  await redirected;
  await page.waitForLoadState("load");
  await expectNotShown(termsToast(page), "Terms toast gone after Dismiss");
  await page.reload();
  await expect(page.locator("#activity")).toBeVisible();
  await expectNotShown(termsToast(page), "Terms toast gone after a reload");
  await page.goto("/account");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expectNotShown(termsToast(page), "Terms toast gone on /account");

  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: SHOWN_ACTIVITY })).toHaveCount(1);
  await expect(activity(page).first()).toContainText(SHOWN_ACTIVITY);
});

testWithLiveToasts("S4 reading the Terms from the toast clears it", async ({ page }, testInfo) => {
  await signInWithoutTermsRecord(page, testInfo);
  await page.goto("/account");
  await expectTermsToast(page, "/account");

  await readTheTerms(page).click();
  await expect(page).toHaveURL("/terms");

  await page.goto("/account");
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expectNotShown(termsToast(page), "Terms toast gone after reading the Terms");
});

test("S5 the toast never blocks pages, forms or the API", async ({ page, request }, testInfo) => {
  await signInWithoutTermsRecord(page, testInfo);

  await page.goto("/account/settings/devices");
  await expectTermsToast(page, "Devices");
  await expect(activity(page).first()).toBeVisible();

  await page.goto("/account");
  await expectTermsToast(page, "/account");
  await page.getByRole("button", { name: "Edit profile" }).click();
  await page.getByLabel("Name").fill("Still Working");
  await page.getByLabel("Name").press("Enter");
  await expect(page.getByText("Profile saved.")).toHaveCSS("opacity", "1");

  const token = await createToken(page, "Toast script");
  const response = await getMe(request, bearer(token).Authorization);
  expect(response.status()).toBe(200);

  await page.goto("/account/developer");
  await expect(page.locator("#api-tokens").getByText("Toast script")).toBeVisible();
  await expectTermsToast(page, "/account/developer");
});

testWithLiveToasts("S6 Dismiss works without JavaScript", async ({ page, browser, baseURL }, testInfo) => {
  await signInWithoutTermsRecord(page, testInfo);
  const plain = await browser.newContext({
    javaScriptEnabled: false,
    baseURL,
    storageState: await page.context().storageState(),
  });
  const plainPage = await plain.newPage();
  await plainPage.goto("/account/settings/devices");
  await expectTermsToast(plainPage, "Devices without JavaScript");

  await dismiss(plainPage).click();

  await expect(plainPage).toHaveURL("/account/settings/devices");
  await expectNotShown(termsToast(plainPage), "Terms toast gone after a plain Dismiss");
  await plain.close();
});

test("S7 the data export includes the terms record", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Terms Exporter");
  await page.goto("/account");
  await page.getByRole("button", { name: "Export data" }).click();
  const dialog = page.getByRole("dialog", { name: "Export data" });
  await expect(dialog).toBeVisible();
  const download = page.waitForEvent("download");
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");

  const files = await readZip(await (await download).path());
  const termsFile = files.get("terms.csv");
  expect(termsFile, "terms.csv is in the export").toBeDefined();
  const terms = parseCsv(termsFile!);
  expect(terms.header).toEqual(expect.arrayContaining(["version", "kind", "recorded_at"]));
  expect(terms.rows, "one terms record").toHaveLength(1);
  expect.soft(terms.rows[0].version).toBe(VERSION);
  expect.soft(terms.rows[0].kind).toBe("agreed");
  expect.soft(terms.rows[0].recorded_at).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z$/);
});

testWithLiveToasts("S8 the toast shows only on account pages and stays open", async ({
  page,
}, testInfo) => {
  test.setTimeout(90_000);
  await signInWithoutTermsRecord(page, testInfo);
  await page.goto("/account");
  await expectTermsToast(page, "/account");

  for (const path of ["/pricing", "/"]) {
    await page.goto(path);
    await page.waitForLoadState("load");
    await expectNotShown(termsToast(page), `no Terms toast on ${path}`);
  }

  await page.goto("/account");
  await expectTermsToast(page, "/account");
  await page.waitForTimeout(10_000);
  expect(await isShown(termsToast(page)), "Terms toast still open after 10 seconds").toBe(true);

  await termsToast(page).getByText(NOTICE).click();
  await page.waitForTimeout(1_500);
  expect(await isShown(termsToast(page)), "Terms toast still open after clicking its text").toBe(
    true,
  );
});

test("S9 a confirmation toast after a redirect wins over the Terms toast", async ({
  page,
  browser,
  baseURL,
}, testInfo) => {
  await signInWithoutTermsRecord(page, testInfo);
  const plain = await browser.newContext({
    javaScriptEnabled: false,
    baseURL,
    storageState: await page.context().storageState(),
  });
  const plainPage = await plain.newPage();
  await plainPage.goto("/account/settings/time-zone");
  await plainPage.getByRole("button", { name: "Change time zone" }).click();
  const dialog = plainPage.getByRole("dialog", { name: "Change time zone" });
  await dialog.getByLabel("Time zone").selectOption("America/New_York");
  await dialog.getByRole("button", { name: "Save time zone" }).click();

  await expect(plainPage).toHaveURL("/account/settings/time-zone");
  await expect(plainPage.getByText("Time zone saved.")).toBeVisible();
  await expectNotShown(termsToast(plainPage), "Terms toast waits behind the confirmation");

  await plainPage.goto("/account/settings/devices");
  await expectTermsToast(plainPage, "the next account page");
  await plain.close();
});

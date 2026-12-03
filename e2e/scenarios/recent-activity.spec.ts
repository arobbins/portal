import type { Browser, Page } from "@playwright/test";
import { openAdmin } from "../support/admin";
import { parseCsv } from "../support/csv";
import { ACCOUNT_PASSWORD, createAccount } from "../support/flows";
import { expect, test } from "../support/test";
import { readZip } from "../support/zip";

const ACTIVITY = "/account/settings/devices";
const NOTIFICATIONS = "/account/settings/notifications";

function activity(page: Page) {
  return page.locator("#activity").getByRole("listitem");
}

async function openActivity(page: Page) {
  await page.goto(ACTIVITY);
  await expect(activity(page).first()).toBeVisible();
  return activity(page);
}

async function changeName(page: Page, name: string) {
  await page.goto("/account");
  await page.getByRole("button", { name: "Edit profile" }).click();
  await page.getByLabel("Name").fill(name);
  await page.getByLabel("Name").press("Enter");
  await expect(page.getByText("Profile saved.")).toBeVisible();
  await expect(page.locator("#your-details")).toContainText(name);
}

async function flipAlerts(page: Page, on: boolean) {
  await page.goto(NOTIFICATIONS);
  const alerts = page.getByRole("switch", { name: "New sign-in alerts" });
  await alerts.click();
  await expect(page.getByText("Notification settings saved.")).toBeVisible();
  await page.reload();
  const reloaded = page.getByRole("switch", { name: "New sign-in alerts" });
  if (on) await expect(reloaded).toBeChecked();
  else await expect(reloaded).not.toBeChecked();
}

async function openUserAsAdmin(browser: Browser, email: string) {
  const admin = await (await browser.newContext()).newPage();
  await openAdmin(admin);
  await admin.getByLabel("Search by email or name").fill(email);
  await admin.getByLabel("Search by email or name").press("Enter");
  const row = admin.getByRole("row", { name: new RegExp(email) });
  await expect(row).toHaveCount(1);
  await row.getByRole("link").click();
  await expect(admin.getByRole("heading", { level: 1 })).toBeVisible();
  return admin;
}

test("S1 a name change shows as Name changed", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Renamed Person");

  await changeName(page, "Renamed Again");

  const entries = await openActivity(page);
  await expect(entries.filter({ hasText: "Name changed" })).toHaveCount(1);
  await expect(entries.filter({ hasText: "Profile updated" })).toHaveCount(0);
  await expect(entries.filter({ hasText: "Renamed Again" })).toHaveCount(0);
});

test("S2 turning sign-in alerts off and on names which", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Alert Flipper");

  await flipAlerts(page, false);
  await flipAlerts(page, true);

  const entries = await openActivity(page);
  await expect(entries.filter({ hasText: "Sign-in alerts turned off" })).toHaveCount(1);
  await expect(entries.filter({ hasText: "Sign-in alerts turned on" })).toHaveCount(1);
});

test("S3 a time zone change names the new zone", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Zone Mover");
  await page.goto("/account/settings/time-zone");

  await page.locator("#time-zone").getByRole("button", { name: "Change time zone" }).click();
  const dialog = page.getByRole("dialog", { name: "Change time zone" });
  await dialog.getByLabel("Time zone").selectOption("Europe/Paris");
  await dialog.getByRole("button", { name: "Save time zone" }).click();
  await expect(page.getByText("Time zone saved.")).toBeVisible();

  const entries = await openActivity(page);
  await expect(entries.filter({ hasText: "Time zone changed to Europe/Paris" })).toHaveCount(1);
});

test("S4 the admin user page shows Name changed", async ({ page, browser }, testInfo) => {
  const email = await createAccount(page, testInfo, "Watched Renamer");
  await changeName(page, "Watched Again");

  const admin = await openUserAsAdmin(browser, email);
  await expect(admin.getByText("Name changed", { exact: true })).toBeVisible();
  await admin.context().close();
});

test("S5 the export's activity.csv says Name changed", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Exported Renamer");
  await changeName(page, "Exported Again");

  await page.goto("/account");
  await page.getByRole("button", { name: "Export data" }).click();
  const dialog = page.getByRole("dialog", { name: "Export data" });
  await expect(dialog).toBeVisible();
  const download = page.waitForEvent("download");
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");
  const files = await readZip(await (await download).path());

  const { header, rows } = parseCsv(files.get("activity.csv") ?? "");
  expect(header).toContain("what");
  expect(rows.map((row) => row.what)).toContain("Name changed");
});

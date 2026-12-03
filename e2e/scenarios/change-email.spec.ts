import type { Browser, Page, TestInfo } from "@playwright/test";
import { ACCOUNT_PASSWORD, createAccount, logIn, uniqueEmail } from "../support/flows";
import { confirmEmailLink, emailsAbout, expectNoEmails, waitForEmailAbout } from "../support/mail";
import { expect, test } from "../support/test";

const SENT =
  "Check your new inbox for a link to confirm the change. Your email stays the same until you do.";
const CONFIRM_SUBJECT = "Confirm your new email";
const CHANGED = "Your email has been changed.";
const OTHER_CHANGED = "The other account's email has been changed.";
const WRONG_PASSWORD = "Your current password is incorrect.";

function dialog(page: Page) {
  return page.getByRole("dialog", { name: "Change email" });
}

async function openChangeEmail(page: Page) {
  await page.goto("/account");
  await page.getByRole("button", { name: "Change email" }).click();
  await expect(dialog(page)).toBeVisible();
}

async function requestChange(page: Page, newEmail: string, password = ACCOUNT_PASSWORD) {
  await openChangeEmail(page);
  await dialog(page).getByLabel("New email").fill(newEmail);
  await dialog(page).getByLabel("Current password").fill(password);
  await dialog(page).getByLabel("Current password").press("Enter");
}

async function withoutJavaScript(browser: Browser) {
  return (await browser.newContext({ javaScriptEnabled: false })).newPage();
}

async function accountWithPendingChange(browser: Browser, testInfo: TestInfo, name: string) {
  const page = await browser.newPage();
  const oldEmail = await createAccount(page, testInfo, name);
  const newEmail = uniqueEmail(testInfo, "moved");
  await requestChange(page, newEmail);
  await expect(page.getByText(SENT)).toBeVisible();
  const link = confirmEmailLink(await waitForEmailAbout(newEmail, CONFIRM_SUBJECT));
  return { page, oldEmail, newEmail, link };
}

function signedInAsNote(address: string) {
  return `You're signed in as ${address}. This link changes the email of a different account; you'll stay signed in.`;
}

test("S1 change email without JavaScript sends the confirmation link", async ({
  browser,
}, testInfo) => {
  const page = await withoutJavaScript(browser);
  const oldEmail = await createAccount(page, testInfo, "Plain Mover");
  const newEmail = uniqueEmail(testInfo, "plain-moved");

  await requestChange(page, newEmail);

  await expect(page).toHaveURL("/account");
  await expect(page.getByText(SENT)).toBeVisible();
  await expect(page.locator("#email")).toContainText(oldEmail);
  await waitForEmailAbout(newEmail, CONFIRM_SUBJECT);
  await page.context().close();
});

test("S2 a wrong password without JavaScript reopens the dialog with the error", async ({
  browser,
}, testInfo) => {
  const page = await withoutJavaScript(browser);
  await createAccount(page, testInfo, "Plain Wrong");
  const newEmail = uniqueEmail(testInfo, "plain-wrong");

  await requestChange(page, newEmail, "not-my-password");

  await expect(page).toHaveURL(/\/account(?:[?#].*)?$/);
  await expect(dialog(page)).toBeVisible();
  await expect(dialog(page).getByText(WRONG_PASSWORD)).toBeVisible();
  await expect(dialog(page).getByLabel("Current password")).toHaveAttribute("aria-invalid", "true");
  await expect(dialog(page).getByLabel("Current password")).toHaveValue("");
  await expect(dialog(page).getByLabel("New email")).toHaveValue(newEmail);
  await expectNoEmails(newEmail);
  await page.context().close();
});

test("S3 confirming another account's link says so and keeps this browser's account", async ({
  browser,
  page,
}, testInfo) => {
  const other = await accountWithPendingChange(browser, testInfo, "Link Owner");
  await other.page.close();
  const myEmail = await createAccount(page, testInfo, "Link Opener");

  await page.goto(other.link);

  await expect(page.getByRole("heading", { name: "Confirm your new email" })).toBeVisible();
  await expect(page.getByText(signedInAsNote(myEmail))).toBeVisible();
  await expect(page.locator("body")).not.toContainText(other.oldEmail);

  await page.getByRole("button", { name: "Confirm email" }).press("Enter");

  await expect(page).toHaveURL("/account");
  await expect(page.getByText(OTHER_CHANGED)).toBeVisible();
  await expect(page.getByText(CHANGED, { exact: true })).toHaveCount(0);
  await expect(page.locator("#email")).toContainText(myEmail);
  await expect(page.locator("#email")).not.toContainText(other.newEmail);

  const fresh = await (await browser.newContext()).newPage();
  await logIn(fresh, other.oldEmail, ACCOUNT_PASSWORD);
  await expect(fresh.getByText("Invalid email or password.")).toBeVisible();
  await logIn(fresh, other.newEmail, ACCOUNT_PASSWORD);
  await expect(fresh).toHaveURL("/account");
  await expect(fresh.locator("#email")).toContainText(other.newEmail);
  await waitForEmailAbout(other.oldEmail, "Your email was changed");
  expect(await emailsAbout(other.oldEmail, "Your email was changed")).toHaveLength(1);
  await fresh.context().close();
});

test("S4 confirming your own link has no signed-in-as note", async ({ browser }, testInfo) => {
  const mine = await accountWithPendingChange(browser, testInfo, "Own Link");
  const page = mine.page;

  await page.goto(mine.link);

  await expect(page.getByRole("heading", { name: "Confirm your new email" })).toBeVisible();
  await expect(page.getByText("You're signed in as")).toHaveCount(0);

  await page.getByRole("button", { name: "Confirm email" }).press("Enter");

  await expect(page).toHaveURL("/account");
  await expect(page.getByText(CHANGED, { exact: true })).toBeVisible();
  await expect(page.getByText(OTHER_CHANGED)).toHaveCount(0);
  await expect(page.locator("#email")).toContainText(mine.newEmail);
  await page.close();
});

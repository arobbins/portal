import type { APIRequestContext, Browser, Page } from "@playwright/test";
import { openAdmin } from "../support/admin";
import { ACCOUNT_PASSWORD, createAccount, logIn, uniqueEmail } from "../support/flows";
import {
  confirmEmailLink,
  emailHeader,
  emailsAbout,
  resetLink,
  waitForEmailAbout,
  waitForEmails,
  type Email,
} from "../support/mail";
import {
  newBounceId,
  postToPostmarkWebhook,
  postmark,
  postmarkReport,
  type PostmarkReport,
} from "../support/postmark";
import { expect, test } from "../support/test";

const NEW_SIGN_IN = "New sign-in to your account";
const ALERTS_OFF_EMAIL = "Sign-in alerts were turned off";
const RESET_SUBJECT = "Reset your password";
const NOTIFICATIONS = "/account/settings/notifications";
const ACCOUNT_PAGES = [
  "/account",
  "/account/settings/authentication",
  "/account/settings/devices",
  NOTIFICATIONS,
  "/account/billing/plan",
];

const bouncing = (address: string) =>
  `Emails to ${address} are bouncing, so you may miss sign-in alerts and other messages.`;
const reportedAsSpam = (address: string) =>
  `Emails to ${address} were reported as spam, so we've stopped sending optional emails.`;
const reactivated = (address: string) => `We'll send to ${address} again.`;
const couldNotReactivate = (address: string) =>
  `We couldn't reactivate ${address}. Try changing your email instead.`;

test.use({ allowedConsoleErrors: [/status of 400/] });

function changeEmail(page: Page) {
  return page.getByRole("link", { name: "Change email", exact: true });
}

function tryAgain(page: Page) {
  return page.getByRole("button", { name: "Try again", exact: true });
}

function activity(page: Page) {
  return page.locator("#activity").getByRole("listitem");
}

function alertsSwitch(page: Page) {
  return page.getByRole("switch", { name: "New sign-in alerts" });
}

async function report(
  request: APIRequestContext,
  email: string,
  type: PostmarkReport,
  id = newBounceId(),
) {
  expect(await postToPostmarkWebhook(request, postmarkReport(email, type, id))).toBe(200);
  return id;
}

async function newPage(browser: Browser) {
  return (await browser.newContext()).newPage();
}

async function signInElsewhere(browser: Browser, email: string) {
  const other = await newPage(browser);
  await logIn(other, email, ACCOUNT_PASSWORD);
  await expect(other).toHaveURL("/account");
  await other.context().close();
}

async function openUserAsAdmin(browser: Browser, email: string) {
  const admin = await newPage(browser);
  await openAdmin(admin);
  await admin.getByLabel("Search by email or name").fill(email);
  await admin.getByLabel("Search by email or name").press("Enter");
  const row = admin.getByRole("row", { name: new RegExp(email) });
  await expect(row).toHaveCount(1);
  await row.getByRole("link").click();
  await expect(admin.getByRole("heading", { level: 1 })).toBeVisible();
  return admin;
}

async function signInAlert(browser: Browser, email: string): Promise<Email> {
  await signInElsewhere(browser, email);
  return waitForEmailAbout(email, NEW_SIGN_IN);
}

async function footerLink(page: Page, email: Email): Promise<string> {
  const reader = await page.context().newPage();
  await reader.setContent(email.html);
  const href = await reader
    .getByRole("link", { name: "Turn off these alerts" })
    .getAttribute("href", { timeout: 2_000 });
  await reader.close();
  expect(href, "the alert's footer has a Turn off these alerts link").toBeTruthy();
  return href!;
}

async function unsubscribeLink(page: Page, browser: Browser, email: string): Promise<string> {
  return footerLink(page, await signInAlert(browser, email));
}

function tampered(link: string): string {
  const last = link.at(-1);
  return `${link.slice(0, -1)}${last === "A" ? "B" : "A"}`;
}

async function expectAlertsSwitch(page: Page, on: boolean) {
  await page.goto(NOTIFICATIONS);
  if (on) await expect(alertsSwitch(page)).toBeChecked();
  else await expect(alertsSwitch(page)).not.toBeChecked();
}

test("S1 a hard bounce shows the bouncing notice, activity and admin status", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Bounce Receiver");

  await report(request, email, "HardBounce");

  for (const path of ACCOUNT_PAGES) {
    await page.goto(path);
    await expect(page.getByText(bouncing(email))).toBeVisible();
    await expect(tryAgain(page)).toBeVisible();
  }
  for (const path of ACCOUNT_PAGES) {
    await page.goto(path);
    await expect(changeEmail(page)).toBeVisible();
  }
  await page.goto("/account/settings/devices");
  await changeEmail(page).click();
  await expect(page).toHaveURL(/\/account([?#].*)?$/);
  await expect(page.getByRole("dialog", { name: "Change email" })).toBeVisible();

  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Emails started bouncing" })).toHaveCount(1);

  const admin = await openUserAsAdmin(browser, email);
  await expect(admin.getByText(/Email delivery: Bouncing since [A-Z][a-z]{2} \d{1,2}, \d{4}/)).toBeVisible();
  await admin.context().close();
});

test("S2 Try again reactivates when Postmark agrees and keeps the notice when it refuses", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Bounce Retrier");
  const agreed = await report(request, email, "HardBounce");

  await page.goto("/account/settings/devices");
  await expect(page.getByText(bouncing(email))).toBeVisible();
  await postmark.reactivation(agreed, "agree");
  await tryAgain(page).click();

  await expect(page).toHaveURL("/account/settings/devices");
  await expect(page.getByText(reactivated(email))).toHaveCSS("opacity", "1");
  await page.goto("/account/settings/devices");
  await expect(page.getByText(bouncing(email))).toHaveCount(0);
  await expect(tryAgain(page)).toHaveCount(0);
  await expect(activity(page).filter({ hasText: "Emails reactivated" })).toHaveCount(1);

  const refused = await report(request, email, "HardBounce");
  await page.goto("/account/settings/devices");
  await expect(page.getByText(bouncing(email))).toBeVisible();
  await postmark.reactivation(refused, "refuse");
  await tryAgain(page).click();

  await expect(page.getByText(couldNotReactivate(email))).toBeVisible();
  await page.goto("/account/settings/devices");
  await expect(page.getByText(bouncing(email))).toBeVisible();
  await expect(activity(page).filter({ hasText: "Emails reactivated" })).toHaveCount(1);

  const plain = await (await browser.newContext({ javaScriptEnabled: false })).newPage();
  await logIn(plain, email, ACCOUNT_PASSWORD);
  await expect(plain).toHaveURL("/account");
  const plainAgreed = await report(request, email, "HardBounce");
  await plain.goto("/account/settings/notifications");
  await expect(plain.getByText(bouncing(email))).toBeVisible();
  await postmark.reactivation(plainAgreed, "agree");
  await tryAgain(plain).click();
  await expect(plain.getByText(reactivated(email))).toBeVisible();
  await plain.goto("/account/settings/devices");
  await expect(plain.getByText(bouncing(email))).toHaveCount(0);
  await expect(activity(plain).filter({ hasText: "Emails reactivated" })).toHaveCount(2);
  await plain.context().close();
});

test("S3 a spam complaint offers only Change email and a new address clears it", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Spam Reporter");
  const newEmail = uniqueEmail(testInfo, "unspammed");

  await report(request, email, "SpamComplaint");

  await page.goto("/account/settings/devices");
  await expect(page.getByText(reportedAsSpam(email))).toBeVisible();
  await expect(changeEmail(page)).toBeVisible();
  await expect(tryAgain(page)).toHaveCount(0);
  await expect(page.getByText(bouncing(email))).toHaveCount(0);
  await expect(activity(page).filter({ hasText: "Emails were reported as spam" })).toHaveCount(1);

  await changeEmail(page).click();
  await expect(page).toHaveURL(/\/account([?#].*)?$/);
  const dialog = page.getByRole("dialog", { name: "Change email" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("New email").fill(newEmail);
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");
  await expect(dialog).toBeHidden();

  await page.goto(confirmEmailLink((await waitForEmails(newEmail))[0]));
  await page.getByRole("button", { name: "Confirm email" }).press("Enter");
  await expect(page).toHaveURL("/account");
  await expect(page.locator("#email")).toContainText(newEmail);

  for (const path of ACCOUNT_PAGES) {
    await page.goto(path);
    await expect(page.getByText(reportedAsSpam(email))).toHaveCount(0);
    await expect(page.getByText(reportedAsSpam(newEmail))).toHaveCount(0);
  }
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Emails reactivated" })).toHaveCount(1);
});

test("S4 a marked account gets no sign-in alert but still gets a reset link", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Quiet Bouncer");
  await expectAlertsSwitch(page, true);

  await report(request, email, "HardBounce");
  await page.goto("/account");
  await expect(page.getByText(bouncing(email))).toBeVisible();

  await signInElsewhere(browser, email);
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  expect(await emailsAbout(email, NEW_SIGN_IN)).toEqual([]);

  const resetter = await newPage(browser);
  await resetter.goto("/reset-password");
  await resetter.getByLabel("Email").fill(email);
  await resetter.getByLabel("Email").press("Enter");
  await expect(resetter.getByText("Check your inbox")).toBeVisible();
  const reset = await waitForEmailAbout(email, RESET_SUBJECT);
  expect(resetLink(reset)).toMatch(/\/reset-password\//);
  await resetter.context().close();
});

test("S5 wrong credentials or a soft bounce mark nothing", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Unmarked Person");

  expect(
    await postToPostmarkWebhook(request, postmarkReport(email, "HardBounce"), {
      user: "postmark-e2e",
      password: "not-the-webhook-password",
    }),
  ).toBe(401);
  expect(await postToPostmarkWebhook(request, postmarkReport(email, "HardBounce"), null)).toBe(401);
  expect(await postToPostmarkWebhook(request, postmarkReport(email, "SpamComplaint"), null)).toBe(
    401,
  );
  await report(request, email, "SoftBounce");

  for (const path of ACCOUNT_PAGES) {
    await page.goto(path);
    await expect(page.getByText(bouncing(email))).toHaveCount(0);
    await expect(page.getByText(reportedAsSpam(email))).toHaveCount(0);
    await expect(tryAgain(page)).toHaveCount(0);
  }
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Emails started bouncing" })).toHaveCount(0);

  const admin = await openUserAsAdmin(browser, email);
  await expect(admin.getByText("Email delivery: OK")).toBeVisible();
  await admin.context().close();
});

test("S6 the alert's unsubscribe link turns alerts off and back on", async ({
  page,
  browser,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Alert Unsubscriber");
  const alert = await signInAlert(browser, email);

  const listUnsubscribe = emailHeader(alert, "List-Unsubscribe");
  expect(listUnsubscribe, "the alert has a List-Unsubscribe header").toBeTruthy();
  expect(emailHeader(alert, "List-Unsubscribe-Post")).toBe("List-Unsubscribe=One-Click");
  const headerLink = listUnsubscribe!.match(/<(https?:[^>]+)>/)?.[1];
  const link = await footerLink(page, alert);
  expect(headerLink).toBe(link);
  expect(new URL(link).pathname).toMatch(/^\/unsubscribe\/[^/]+$/);

  const stranger = await newPage(browser);
  await stranger.goto(link);
  await expect(stranger.getByRole("heading", { name: "Turn off new sign-in alerts?" })).toBeVisible();
  await expect(stranger.getByText(email)).toHaveCount(0);
  await expectAlertsSwitch(page, true);

  await stranger.getByRole("button", { name: "Turn off alerts" }).click();
  await expect(stranger.getByText("New sign-in alerts are off.")).toBeVisible();
  await expect(stranger.getByText(email)).toHaveCount(0);
  await expectAlertsSwitch(page, false);
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Sign-in alerts turned off" })).toHaveCount(1);
  const notice = await waitForEmailAbout(email, ALERTS_OFF_EMAIL);
  expect(notice.text).toContain("/account/settings/notifications");

  await stranger.getByRole("button", { name: "Turn them back on" }).click();
  await expect(stranger.getByText("New sign-in alerts are on.")).toBeVisible();
  await expectAlertsSwitch(page, true);
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Sign-in alerts turned off" })).toHaveCount(1);
  await expect(activity(page).filter({ hasText: "Sign-in alerts turned on" })).toHaveCount(1);
  await stranger.context().close();
});

test("S7 a mail client's one-click POST turns alerts off", async ({
  page,
  browser,
  playwright,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "One Click Person");
  const link = await unsubscribeLink(page, browser, email);

  const mailClient = await playwright.request.newContext();
  const response = await mailClient.post(link, {
    form: { "List-Unsubscribe": "One-Click" },
    maxRedirects: 0,
  });
  expect(response.status()).toBe(200);
  expect(await response.text()).toContain("New sign-in alerts are off.");
  await mailClient.dispose();

  await expectAlertsSwitch(page, false);
});

test("S8 a tampered unsubscribe link isn't valid and changes nothing", async ({
  page,
  browser,
  playwright,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Link Tamperer");
  const link = tampered(await unsubscribeLink(page, browser, email));

  const stranger = await newPage(browser);
  const opened = await stranger.goto(link);
  expect(opened!.status()).toBe(400);
  await expect(stranger.getByText("This link isn't valid.")).toBeVisible();
  await expect(stranger.getByRole("button", { name: "Turn off alerts" })).toHaveCount(0);
  await stranger.context().close();

  const mailClient = await playwright.request.newContext();
  const posted = await mailClient.post(link, {
    form: { "List-Unsubscribe": "One-Click" },
    maxRedirects: 0,
  });
  expect(posted.status()).toBe(400);
  await mailClient.dispose();

  await expectAlertsSwitch(page, true);
  await page.goto("/account/settings/devices");
  await expect(activity(page).filter({ hasText: "Sign-in alerts turned off" })).toHaveCount(0);
  await expect(activity(page).filter({ hasText: "Sign-in alerts turned on" })).toHaveCount(0);
});

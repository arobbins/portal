import type { Page, TestInfo } from "@playwright/test";
import { ACCOUNT_PASSWORD, createAccount, logIn, logOut, uniqueEmail } from "../support/flows";
import { confirmEmailLink, expectNoEmails, waitForEmails } from "../support/mail";
import { addPasskeyToAccount, addVirtualAuthenticator } from "../support/passkeys";
import { expect, test } from "../support/test";

const SENT = "Check your new inbox for a link to confirm the change. Your email stays the same until you do.";
const CHANGED = "Your email has been changed.";

function dialog(page: Page) {
  return page.getByRole("dialog", { name: "Change email" });
}

async function requestChange(page: Page, newEmail: string, password = ACCOUNT_PASSWORD) {
  await page.goto("/account");
  await page.getByRole("button", { name: "Change email" }).click();
  await expect(dialog(page)).toBeVisible();
  await dialog(page).getByLabel("New email").fill(newEmail);
  await dialog(page).getByLabel("Current password").fill(password);
  await dialog(page).getByLabel("Current password").press("Enter");
}

function newAddress(testInfo: TestInfo) {
  return uniqueEmail(testInfo, "moved");
}

test("a user changes their email after confirming the new address", async ({
  page,
}, testInfo) => {
  const oldEmail = await createAccount(page, testInfo, "Mover");
  const newEmail = newAddress(testInfo);

  await page.goto("/account");
  await page.getByRole("button", { name: "Change email" }).click();
  await expect(dialog(page).getByLabel("Current email")).toHaveAttribute("readonly", "");
  await expect(dialog(page).getByLabel("Current email")).not.toBeEditable();
  await expect(dialog(page).getByLabel("Current email")).toHaveValue(oldEmail);
  await dialog(page).getByRole("button", { name: "Close" }).click();

  await requestChange(page, newEmail);

  await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");
  await expect(dialog(page)).toBeHidden();
  await expect(page.locator("#email")).toContainText(oldEmail);

  const [email] = await waitForEmails(newEmail);
  const link = confirmEmailLink(email);
  await page.goto(link);
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "Confirm your new email" })).toBeVisible();
  await expect(page.getByText(newEmail)).toBeVisible();
  await page.getByRole("button", { name: "Confirm email" }).press("Enter");

  await expect(page).toHaveURL("/account");
  await expect(page.getByText(CHANGED)).toHaveCSS("opacity", "1");
  await expect(page.locator("#email")).toContainText(newEmail);
  const notices = await waitForEmails(oldEmail, 2);
  expect(notices.map((sent) => sent.subject)).toContain("Your email was changed");

  const spent = await page.request.get(link);
  expect(spent.status()).toBe(400);
  expect(await spent.text()).toContain("This link has expired");

  await logOut(page, "Mover");
  await logIn(page, oldEmail, ACCOUNT_PASSWORD);
  await expect(page.getByText("Invalid email or password.")).toBeVisible();
  await logIn(page, newEmail, ACCOUNT_PASSWORD);
  await expect(page).toHaveURL("/account");
});

test("a wrong current password is shown on that field", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Wrong Password");
  const newEmail = newAddress(testInfo);

  await requestChange(page, newEmail, "not-my-password");

  await expect(dialog(page).getByRole("alert")).toHaveText("Your current password is incorrect.");
  await expect(dialog(page).getByLabel("Current password")).toHaveAttribute("aria-invalid", "true");
  await expect(dialog(page).getByLabel("New email")).toHaveAttribute("aria-invalid", "false");
  await expectNoEmails(newEmail);
});

test("the same address is rejected on the email field", async ({ page }, testInfo) => {
  const email = await createAccount(page, testInfo, "Same");

  await requestChange(page, email);

  await expect(dialog(page).getByRole("alert")).toHaveText("That's already your email address.");
  await expect(dialog(page).getByLabel("New email")).toHaveAttribute("aria-invalid", "true");
});

test("an address that has an account looks the same but only gets a notice", async ({
  browser,
  page,
}, testInfo) => {
  await createAccount(page, testInfo, "Taker");
  const other = await browser.newPage();
  const taken = await createAccount(other, testInfo, "Owner");
  await other.close();
  const before = (await waitForEmails(taken)).length;

  await requestChange(page, taken);

  await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");
  const emails = await waitForEmails(taken, before + 1);
  const latest = emails[emails.length - 1];
  expect(latest.subject).toBe("This email already has an account");
  expect(latest.text).not.toContain("/confirm-email/");
});

test("confirming a new email signs out every other device", async ({ browser, page }, testInfo) => {
  const oldEmail = await createAccount(page, testInfo, "Devices");
  const newEmail = newAddress(testInfo);
  const other = await browser.newPage();
  await logIn(other, oldEmail, ACCOUNT_PASSWORD);
  await expect(other).toHaveURL("/account");

  await requestChange(page, newEmail);
  await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");
  await page.goto(confirmEmailLink((await waitForEmails(newEmail))[0]));
  await page.getByRole("button", { name: "Confirm email" }).press("Enter");

  await expect(page).toHaveURL("/account");
  await expect(page.locator("#email")).toContainText(newEmail);
  await other.goto("/account");
  await expect(other).toHaveURL("/login");
  await other.close();
});

test("without a passkey, the password is asked for and adding one is suggested", async ({
  page,
}, testInfo) => {
  await createAccount(page, testInfo, "No Passkey");
  await page.goto("/account");
  await page.getByRole("button", { name: "Change email" }).click();

  await expect(dialog(page).getByLabel("Current password")).toBeVisible();
  await expect(dialog(page).getByRole("button", { name: "Use a passkey instead" })).toHaveCount(0);
  await expect(
    dialog(page).getByRole("link", { name: "Add a passkey for faster authentication" }),
  ).toHaveAttribute("href", "/account/settings/authentication#passkeys");
});

test.describe("with a passkey", () => {
  test.skip(
    ({ browserName }) => browserName !== "chromium",
    "virtual authenticators are Chromium-only",
  );

  test("the passkey is asked for by default when changing the email", async ({
    page,
  }, testInfo) => {
    await addVirtualAuthenticator(page);
    await createAccount(page, testInfo, "Passkey Mover");
    await addPasskeyToAccount(page);
    const newEmail = newAddress(testInfo);

    await page.goto("/account");
    await page.getByRole("button", { name: "Change email" }).click();
    await expect(dialog(page).getByLabel("Current password")).toBeHidden();
    await dialog(page).getByLabel("New email").fill(newEmail);
    await dialog(page).getByLabel("New email").press("Enter");

    await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");
    await expect(dialog(page)).toBeHidden();
    await waitForEmails(newEmail);
  });

  test("the password can still be used instead of the passkey", async ({ page }, testInfo) => {
    await addVirtualAuthenticator(page);
    await createAccount(page, testInfo, "Password Mover");
    await addPasskeyToAccount(page);
    const newEmail = newAddress(testInfo);

    await page.goto("/account");
    await page.getByRole("button", { name: "Change email" }).click();
    await dialog(page).getByRole("button", { name: "Use your password instead" }).click();
    await dialog(page).getByLabel("New email").fill(newEmail);
    await dialog(page).getByLabel("Current password").fill("not-my-password");
    await dialog(page).getByLabel("Current password").press("Enter");
    await expect(dialog(page).getByRole("alert")).toHaveText("Your current password is incorrect.");

    await dialog(page).getByLabel("Current password").fill(ACCOUNT_PASSWORD);
    await dialog(page).getByLabel("Current password").press("Enter");
    await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");

    await page.getByRole("button", { name: "Change email" }).click();
    await expect(dialog(page).getByLabel("Current password")).toBeHidden();
    await expect(dialog(page).getByRole("button", { name: "Use your password instead" })).toBeVisible();
  });
});

test("a link opened while signed in to another account says so and keeps that account", async ({
  browser,
  page,
}, testInfo) => {
  const mover = await browser.newPage();
  const moverEmail = await createAccount(mover, testInfo, "Other Mover");
  const newEmail = newAddress(testInfo);
  await requestChange(mover, newEmail);
  await expect(mover.getByText(SENT)).toHaveCSS("opacity", "1");
  await mover.close();
  const viewer = await createAccount(page, testInfo, "Viewer");

  await page.goto(confirmEmailLink((await waitForEmails(newEmail))[0]));
  await expect(
    page.getByText(
      `You're signed in as ${viewer}. This link changes the email of a different account; you'll stay signed in.`,
    ),
  ).toBeVisible();
  await expect(page.getByText(moverEmail)).toHaveCount(0);
  await page.getByRole("button", { name: "Confirm email" }).press("Enter");

  await expect(page).toHaveURL("/account");
  await expect(page.getByText("The other account's email has been changed.")).toHaveCSS(
    "opacity",
    "1",
  );
  await expect(page.getByText(CHANGED)).toHaveCount(0);
  await expect(page.locator("#email")).toContainText(viewer);
});

test("a link opened by its own account has no signed-in note", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Own Mover");
  const newEmail = newAddress(testInfo);
  await requestChange(page, newEmail);
  await expect(page.getByText(SENT)).toHaveCSS("opacity", "1");

  await page.goto(confirmEmailLink((await waitForEmails(newEmail))[0]));
  await expect(page.getByRole("heading", { name: "Confirm your new email" })).toBeVisible();
  await expect(page.getByText("You're signed in as")).toHaveCount(0);
});

test.describe("without JavaScript", () => {
  test.use({ javaScriptEnabled: false });

  test("an accepted request lands on Profile with the sent message", async ({
    page,
  }, testInfo) => {
    await createAccount(page, testInfo, "No Script Mover");
    const newEmail = newAddress(testInfo);

    await requestChange(page, newEmail);

    await expect(page).toHaveURL("/account");
    await expect(page.getByText(SENT)).toBeVisible();
    const [email] = await waitForEmails(newEmail);
    expect(email.subject).toBe("Confirm your new email");
  });

  test("a refused request reopens the dialog with the error and the typed address", async ({
    page,
  }, testInfo) => {
    await createAccount(page, testInfo, "No Script Wrong");
    const newEmail = newAddress(testInfo);

    await requestChange(page, newEmail, "not-my-password");

    await expect(page).toHaveURL("/account");
    await expect(dialog(page)).toBeVisible();
    await expect(dialog(page).getByRole("alert")).toHaveText("Your current password is incorrect.");
    await expect(dialog(page).getByLabel("Current password")).toHaveAttribute("aria-invalid", "true");
    await expect(dialog(page).getByLabel("Current password")).toHaveValue("");
    await expect(dialog(page).getByLabel("New email")).toHaveValue(newEmail);
    await expectNoEmails(newEmail);
  });

  test("the current address is refused on the new email field", async ({ page }, testInfo) => {
    const email = await createAccount(page, testInfo, "No Script Same");

    await requestChange(page, email);

    await expect(dialog(page)).toBeVisible();
    await expect(dialog(page).getByRole("alert")).toHaveText("That's already your email address.");
    await expect(dialog(page).getByLabel("New email")).toHaveAttribute("aria-invalid", "true");
    await expect(dialog(page).getByLabel("New email")).toHaveValue(email);
  });
});

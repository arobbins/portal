import { expect, type Page, type TestInfo } from "@playwright/test";
import { verificationLink, waitForEmails } from "./mail";
import { submitForm } from "./navigation";

export function uniqueEmail(testInfo: TestInfo, label: string): string {
  const suffix = `${Date.now()}-${testInfo.workerIndex}-${Math.random().toString(36).slice(2, 8)}`;
  return `${label}-${testInfo.project.name}-${suffix}@example.test`.toLowerCase();
}

export async function register(page: Page, name: string, email: string) {
  await page.goto("/register");
  await page.getByLabel("Name").fill(name);
  await page.getByLabel("Email").fill(email);
  await submitForm(page.getByLabel("Email"));
}

export async function setPassword(page: Page, password: string, confirmation = password) {
  await page.getByLabel("New password", { exact: true }).fill(password);
  await page.getByLabel("Confirm new password").fill(confirmation);
  await submitForm(page.getByLabel("Confirm new password"));
}

export async function logIn(page: Page, email: string, password: string) {
  await page.goto("/login");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill(password);
  await submitForm(page.getByLabel("Password"));
}

export const ACCOUNT_PASSWORD = "a-strong-test-password";
const MENU_OPEN_TIMEOUT_MS = 2_000;
const MENU_TIMEOUT_MS = 30_000;

export async function createAccountAtPasskeyPrompt(page: Page, testInfo: TestInfo, name: string) {
  const email = uniqueEmail(testInfo, name.replaceAll(" ", "-"));
  await register(page, name, email);
  await page.goto(verificationLink((await waitForEmails(email))[0]));
  await setPassword(page, ACCOUNT_PASSWORD);
  await expect(page).toHaveURL("/passkey-setup");
  return email;
}

export async function createAccount(page: Page, testInfo: TestInfo, name: string) {
  const email = await createAccountAtPasskeyPrompt(page, testInfo, name);
  await skipPasskeyPrompt(page);
  return email;
}

export async function skipPasskeyPrompt(page: Page) {
  await expect(page).toHaveURL("/passkey-setup");
  await page.getByRole("button", { name: "Not now" }).click();
  await expect(page).toHaveURL("/account");
}

export async function chooseFromMenu(page: Page, menu: string, item: string) {
  const opener = page.getByRole("button", { name: menu });
  const choice = page.getByRole("button", { name: item });
  await expect(async () => {
    if (!(await choice.isVisible())) await opener.click();
    await expect(choice).toBeVisible({ timeout: MENU_OPEN_TIMEOUT_MS });
  }).toPass({ timeout: MENU_TIMEOUT_MS });
  await choice.press("Enter");
}

export async function logOut(page: Page, name: string) {
  await chooseFromMenu(page, name, "Sign out");
  await expect(page).toHaveURL("/login");
}

import { expect, test, type Page } from "@playwright/test";
import { grantAdmin } from "./console";
import { ACCOUNT_PASSWORD, createAccount, logIn } from "./flows";

const ADMIN_NAME = "Admin Tester";
const SEARCH_LABEL = "Search by email or name";

export async function signInAsNewAdmin(page: Page): Promise<string> {
  const browser = page.context().browser();
  if (!browser) throw new Error("signInAsNewAdmin needs a page from a browser");
  const signUp = await browser.newContext();
  const email = await createAccount(await signUp.newPage(), test.info(), ADMIN_NAME);
  await signUp.close();
  grantAdmin(email);
  await logIn(page, email, ACCOUNT_PASSWORD);
  await expect(page).toHaveURL("/account");
  return email;
}

export async function openAdmin(page: Page): Promise<string> {
  const email = await signInAsNewAdmin(page);
  await page
    .getByRole("navigation", { name: "Account" })
    .getByRole("link", { name: "Admin", exact: true })
    .click();
  const dialog = page.getByRole("dialog", { name: "Confirm it's you" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");
  await expect(page).toHaveURL("/admin/users");
  return email;
}

export async function searchUsers(page: Page, text: string) {
  await page.getByLabel(SEARCH_LABEL).fill(text);
  await expect(page).toHaveURL((url) => url.searchParams.get("q") === text);
}

import { createAccount, logIn, logOut, register, uniqueEmail } from "../support/flows";
import { waitForEmails } from "../support/mail";
import { expect, test } from "../support/test";
import { verifiedUser } from "../support/users";

test("signed-out visitors are sent from the account page to login", async ({ page }) => {
  await page.goto("/account");

  await expect(page).toHaveURL("/login");
});

test("logging in with valid details opens the account page", async ({ page }) => {
  await logIn(page, verifiedUser.email, verifiedUser.password);

  await expect(page).toHaveURL("/account");
  await expect(page.locator("#your-details")).toContainText(verifiedUser.name);
});

test("a wrong password shows an error and keeps the email", async ({ page }, testInfo) => {
  const email = await createAccount(page, testInfo, "Wrong Password Tester");
  await logOut(page, "Wrong Password Tester");

  await logIn(page, email, "not-the-password");

  await expect(page).toHaveURL("/login");
  await expect(page.getByText("Invalid email or password.")).toBeVisible();
  await expect(page.getByLabel("Email")).toHaveValue(email);
});

test("an account that never set a password can't log in", async ({ page }, testInfo) => {
  const email = uniqueEmail(testInfo, "never-set");
  await register(page, "Never Set", email);
  await waitForEmails(email);

  await logIn(page, email, "any-password-at-all");

  await expect(page).toHaveURL("/login");
  await expect(page.getByText("Invalid email or password.")).toBeVisible();
});

test("signed-in users are sent from the login page to their account", async ({ page }) => {
  await logIn(page, verifiedUser.email, verifiedUser.password);
  await expect(page).toHaveURL("/account");

  await page.goto("/login");

  await expect(page).toHaveURL("/account");
});

test("logging out returns to login and protects the account page again", async ({ page }) => {
  await logIn(page, verifiedUser.email, verifiedUser.password);
  await expect(page).toHaveURL("/account");

  await page.getByRole("button", { name: verifiedUser.name }).click();
  await page.getByRole("button", { name: "Sign out" }).click();

  await expect(page).toHaveURL("/login");
  await page.goto("/account");
  await expect(page).toHaveURL("/login");
});

test("the sign-in page links to registration", async ({ page }) => {
  await page.goto("/login");

  await expect(page.getByText("Don't have an account yet?")).toBeVisible();
  await page.getByRole("main").getByRole("link", { name: "Register" }).click();

  await expect(page).toHaveURL("/register");
});

test("the forgot password link sits beside the password label", async ({ page }) => {
  await page.goto("/login");

  const label = page.getByText("Password", { exact: true });
  const link = page.getByRole("link", { name: "Forgot password?" });
  const labelBox = await label.boundingBox();
  const linkBox = await link.boundingBox();

  expect(linkBox!.y).toBeLessThan(labelBox!.y + labelBox!.height);
  expect(linkBox!.x).toBeGreaterThan(labelBox!.x + labelBox!.width);

  await link.click();
  await expect(page).toHaveURL("/reset-password");
});

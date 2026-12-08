import type { Page } from "@playwright/test";
import { ACCOUNT_PASSWORD, createAccount, setPassword, uniqueEmail } from "../support/flows";
import { verificationLink, waitForEmails } from "../support/mail";
import { submitForm } from "../support/navigation";
import { type Loopback, startLoopback } from "../support/loopback";
import { callMcp } from "../support/api";
import { connectApp } from "../support/connected-apps";
import {
  authorizePath,
  exchangeCode,
  expectTokens,
  pkce,
  randomState,
  registerClient,
} from "../support/oauth";
import {
  addPasskeyToAccount,
  addVirtualAuthenticator,
  withoutPasskeyAutofill,
} from "../support/passkeys";
import { ensurePro } from "../support/plan-entitlements";
import { expect, test } from "../support/test";

let loopback: Loopback;

test.beforeEach(async () => {
  loopback = await startLoopback();
});

test.afterEach(async () => {
  await loopback.close();
});

async function openApproval(page: Page, baseURL: string, scope: string) {
  await ensurePro(page);
  const clientId = await registerClient(page.request, "Approval Tester", [loopback.redirectUri]);
  const { verifier, challenge } = pkce();
  const resource = `${baseURL}/mcp`;
  await page.goto(
    authorizePath({
      clientId,
      redirectUri: loopback.redirectUri,
      scope,
      state: randomState(),
      challenge,
      resource,
    }),
  );
  await expect(page.getByRole("heading", { name: "Connect Approval Tester" })).toBeVisible();
  return async () => {
    const params = await loopback.nextCallback(page);
    const code = params.get("code");
    expect(code, `the client got a code, not ${params.get("error")}`).toBeTruthy();
    const response = await exchangeCode(page.request, {
      clientId,
      redirectUri: loopback.redirectUri,
      code: code ?? "",
      verifier,
      resource,
    });
    return (await expectTokens(response)).scope;
  };
}

function writeScope(page: Page) {
  return page.getByRole("checkbox", { name: /\(profile:write\)/ });
}

test.describe("a Free account", () => {
  test.use({ allowedConsoleErrors: [/status of 403/] });

  test("registering on the way to connecting an app leaves no welcome for later", async ({
    page,
    baseURL,
  }, testInfo) => {
    const clientId = await registerClient(page.request, "Approval Tester", [loopback.redirectUri]);
    const { challenge } = pkce();
    await page.goto(
      authorizePath({
        clientId,
        redirectUri: loopback.redirectUri,
        scope: "profile:read",
        state: randomState(),
        challenge,
        resource: `${baseURL}/mcp`,
      }),
    );
    await page.getByRole("main").getByRole("link", { name: "Register" }).click();
    const email = uniqueEmail(testInfo, "connect-joiner");
    await page.getByLabel("Name").fill("Connect Joiner");
    await page.getByLabel("Email").fill(email);
    await submitForm(page.getByLabel("Email"));
    await page.goto(verificationLink((await waitForEmails(email))[0]));
    await setPassword(page, ACCOUNT_PASSWORD);
    await expect(page.getByRole("heading", { name: "Connected apps need Pro" })).toBeVisible();

    await page.goto("/account");

    await expect(page.getByText("Your email is confirmed. Welcome!")).toBeHidden();
  });

  test("the upgrade page and the approval screen name the signed-in account", async ({
    page,
    baseURL,
  }, testInfo) => {
    const email = await createAccount(page, testInfo, "Account Namer");
    const clientId = await registerClient(page.request, "Approval Tester", [loopback.redirectUri]);
    const start = () =>
      authorizePath({
        clientId,
        redirectUri: loopback.redirectUri,
        scope: "profile:read",
        state: randomState(),
        challenge: pkce().challenge,
        resource: `${baseURL}/mcp`,
      });

    await page.goto(start());
    await expect(page.getByRole("heading", { name: "Connected apps need Pro" })).toBeVisible();
    await expect(page.getByText(`Signed in as ${email}`)).toBeVisible();

    await ensurePro(page);
    await page.goto(start());
    await expect(page.getByRole("heading", { name: "Connect Approval Tester" })).toBeVisible();
    await expect(page.getByText(`Signed in as ${email}`)).toBeVisible();
  });
});

test("the password is asked for only while a ticked scope can write", async ({
  page,
  baseURL,
}, testInfo) => {
  await createAccount(page, testInfo, "Live Toggle");
  const connected = await openApproval(page, baseURL ?? "", "profile:read profile:write");
  const password = page.getByLabel("Current password");

  await expect(password).toBeVisible();
  await writeScope(page).uncheck();
  await expect(password).toBeHidden();
  await writeScope(page).check();
  await expect(password).toBeVisible();
  await writeScope(page).uncheck();
  await page.getByRole("button", { name: "Allow access" }).click();

  expect(await connected()).toBe("profile:read");
});

test.describe("without JavaScript", () => {
  test.use({ javaScriptEnabled: false });

  test("the password field is shown and a read-only grant connects without it", async ({
    page,
    baseURL,
  }, testInfo) => {
    await createAccount(page, testInfo, "No Script Approver");
    const connected = await openApproval(page, baseURL ?? "", "profile:read profile:write");

    await expect(page.getByLabel("Current password")).toBeVisible();
    await page
      .locator('form[method="post"]:has(input[name="scope"])')
      .evaluate((form: HTMLFormElement) => {
        const write = form.querySelector<HTMLInputElement>('input[value="profile:write"]');
        if (write) write.checked = false;
        form.submit();
      });

    expect(await connected()).toBe("profile:read");
  });
});

test.describe("with a passkey", () => {
  test.skip(
    ({ browserName }) => browserName !== "chromium",
    "virtual authenticators are Chromium-only",
  );

  test("a passkey confirms a write grant on the approval screen", async ({
    page,
    baseURL,
  }, testInfo) => {
    await withoutPasskeyAutofill(page);
    await addVirtualAuthenticator(page);
    await createAccount(page, testInfo, "Passkey Approver");
    await addPasskeyToAccount(page);
    const connected = await openApproval(page, baseURL ?? "", "profile:write");

    await expect(page.getByText("We'll ask for your passkey when you continue.")).toBeVisible();
    await expect(page.getByLabel("Current password")).toBeHidden();
    await page.getByRole("button", { name: "Allow access" }).click();

    expect(await connected()).toBe("profile:write");
  });

  test("a read-only grant doesn't ask for the passkey", async ({ page, baseURL }, testInfo) => {
    await withoutPasskeyAutofill(page);
    await addVirtualAuthenticator(page);
    await createAccount(page, testInfo, "Passkey Reader");
    await addPasskeyToAccount(page);
    const connected = await openApproval(page, baseURL ?? "", "profile:read profile:write");
    const prompts: string[] = [];
    page.on("request", (request) => {
      if (request.url().includes("/passkeys/verify/")) prompts.push(request.url());
    });

    await expect(page.getByText("We'll ask for your passkey when you continue.")).toBeVisible();
    await writeScope(page).uncheck();
    await expect(page.getByText("We'll ask for your passkey when you continue.")).toBeHidden();
    await page.getByRole("button", { name: "Allow access" }).click();

    expect(await connected()).toBe("profile:read");
    expect(prompts).toEqual([]);
  });
});

test("View activity lists only what one connected app did", async ({ page }, testInfo) => {
  await createAccount(page, testInfo, "Activity Watcher");
  const app = await connectApp(page, page.request, {
    scope: "profile:write",
    password: ACCOUNT_PASSWORD,
  });
  const label = `${app.name} (${app.returnHost})`;
  const call = await callMcp(page.request, app.tokens.access_token, "tools/call", {
    name: "update_profile",
    arguments: { name: "Renamed By App" },
  });
  expect(call.ok()).toBe(true);

  await page.goto("/account/developer");
  const appRow = page.locator("#connected-apps li").filter({ hasText: app.name });
  await appRow.getByRole("link", { name: "View activity" }).click();

  await expect(page).toHaveURL(/\/account\/settings\/devices\?app=app_[A-Za-z0-9]+#activity$/);
  const activity = page.locator("#activity");
  await expect(
    activity.getByText(`What ${label} did with your account, newest first.`),
  ).toBeVisible();
  const entries = activity.locator("li");
  await expect(entries).toHaveCount(2);
  await expect(entries.nth(0)).toContainText("Name changed");
  await expect(entries.nth(0)).toContainText(`By ${label}`);
  await expect(entries.nth(1)).toContainText(`Connected ${label}`);

  await activity.getByRole("link", { name: "Show all activity" }).click();
  await expect(page).toHaveURL(/\/account\/settings\/devices#activity$/);
  await expect(
    page.locator("#activity").getByText("Sign-ins and changes to your account, newest first."),
  ).toBeVisible();
  await expect(
    page
      .locator("#activity")
      .getByText(/^Signed in/)
      .first(),
  ).toBeVisible();
});

test("an app link that isn't one of the account's connections shows all activity", async ({
  page,
}, testInfo) => {
  await createAccount(page, testInfo, "Stray Link Follower");

  await page.goto("/account/settings/devices?app=app_notmine#activity");

  await expect(
    page.locator("#activity").getByText("Sign-ins and changes to your account, newest first."),
  ).toBeVisible();
  await expect(
    page.locator("#activity").getByRole("link", { name: "Show all activity" }),
  ).toHaveCount(0);
});

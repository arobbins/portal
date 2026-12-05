import { randomBytes } from "node:crypto";
import type {
  APIRequestContext,
  APIResponse,
  Page,
  TestInfo,
} from "@playwright/test";
import {
  bearer,
  callMcp,
  createToken,
  createTokenDialog,
  getMe,
  type Access,
  type UsedBy,
} from "../support/api";
import { connectApp } from "../support/connected-apps";
import { grantAdmin } from "../support/console";
import { createAccount } from "../support/flows";
import { startLoopback, type Loopback } from "../support/loopback";
import {
  authorizePath,
  pkce,
  randomState,
  registerClient,
} from "../support/oauth";
import { endSubscription, subscribeToPro } from "../support/plan-entitlements";
import { expect, test } from "../support/test";

const DEVELOPER = "/account/developer";
const PLAN = "/account/billing/plan";
const NEEDS_PRO = "Connected apps need Pro";
const CARD_NEEDS_PRO = "Connected apps need the Pro plan.";
const INCLUDED = "What's included";
const CONNECTED_AI_APPS = "Connected AI apps";
const FREE_INCLUDED = "Everything you need to get started";

test.describe.configure({ timeout: 90_000 });
test.use({ allowedConsoleErrors: [/status of 403/] });

type Client = { name: string; clientId: string; loopback: Loopback };

let loopbacks: Loopback[] = [];

test.afterEach(async () => {
  await Promise.all(loopbacks.map((loopback) => loopback.close()));
  loopbacks = [];
});

function mcpUrl(testInfo: TestInfo): string {
  return `${String(testInfo.project.use.baseURL)}/mcp`;
}

function onPath(path: string): RegExp {
  return new RegExp(
    `^[^?#]*${path.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:[?#].*)?$`,
  );
}

function main(page: Page) {
  return page.locator("main");
}

async function newClient(request: APIRequestContext): Promise<Client> {
  const loopback = await startLoopback();
  loopbacks.push(loopback);
  const name = `Claude ${randomBytes(3).toString("hex")}`;
  const clientId = await registerClient(request, name, [loopback.redirectUri]);
  return { name, clientId, loopback };
}

async function openApproval(page: Page, client: Client, testInfo: TestInfo) {
  const state = randomState();
  const response = await page.goto(
    authorizePath({
      clientId: client.clientId,
      redirectUri: client.loopback.redirectUri,
      scope: "profile:read",
      state,
      challenge: pkce().challenge,
      resource: mcpUrl(testInfo),
    }),
  );
  return { state, status: response?.status() };
}

async function expectUpgradePage(page: Page, client: Client) {
  await expect(page.getByRole("heading", { name: NEEDS_PRO })).toBeVisible();
  await expect(
    page.getByText(
      `Upgrade to Pro to connect AI assistants such as ${client.name} to your account.`,
    ),
  ).toBeVisible();
  await expect(
    main(page).getByRole("link", { name: "See plans" }),
  ).toHaveAttribute("href", onPath("/pricing"));
  await expect(page.getByRole("button", { name: "Allow access" })).toHaveCount(
    0,
  );
  await expect(page.getByLabel("Current password")).toHaveCount(0);
}

async function expectApprovalScreen(page: Page, client: Client) {
  await expect(
    page.getByRole("heading", { name: `Connect ${client.name}` }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Allow access" }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: NEEDS_PRO })).toHaveCount(0);
}

function callTool(request: APIRequestContext, token: string, name: string) {
  return callMcp(request, token, "tools/call", { name, arguments: {} });
}

async function expectToolWorks(response: APIResponse) {
  expect(response.status(), "the tool call is accepted").toBe(200);
  const body = await response.json();
  expect(body.error, "no JSON-RPC error").toBeUndefined();
  expect(body.result.isError, "the tool succeeded").toBe(false);
  return body.result.structuredContent;
}

async function toolProblem(
  response: APIResponse,
): Promise<{ code?: string; detail?: string } | null> {
  expect(response.status()).toBe(200);
  const result = (await response.json()).result;
  if (result?.isError !== true) return null;
  return JSON.parse(result.content[0].text);
}

function planCard(page: Page, name: string) {
  return main(page)
    .getByRole("listitem")
    .filter({ has: page.getByRole("heading", { name, exact: true }) });
}

async function newToken(
  page: Page,
  name: string,
  access: Access,
  usedBy: UsedBy,
) {
  const token = await createToken(page, name, access, usedBy);
  await createTokenDialog(page).getByRole("button", { name: "Done" }).click();
  return token;
}

test("S1 a Free account sees Connected apps need Pro and Deny returns access_denied", async ({
  page,
  request,
}, testInfo) => {
  await createAccount(page, testInfo, "Entitlement Free");
  const client = await newClient(request);

  const { state, status } = await openApproval(page, client, testInfo);

  await expectUpgradePage(page, client);
  expect(status, "the upgrade page answers 403").toBe(403);
  await page.getByRole("button", { name: "Deny" }).click();
  const params = await client.loopback.nextCallback(page);
  expect(params.get("error")).toBe("access_denied");
  expect(params.get("state")).toBe(state);
  expect(params.get("code")).toBeNull();

  await page.goto(DEVELOPER);
  const card = page.locator("#connected-apps");
  await expect(card.getByText(CARD_NEEDS_PRO)).toBeVisible();
  await expect(card.getByText(client.name)).toHaveCount(0);
  await expect(card.getByText("No apps connected.")).toHaveCount(0);
});

test("S2 a Pro account sees the approval screen with Allow access", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Entitlement Pro");
  const client = await newClient(request);
  await openApproval(page, client, testInfo);
  await expectUpgradePage(page, client);

  await subscribeToPro(page, email);
  await openApproval(page, client, testInfo);

  await expectApprovalScreen(page, client);
});

test("S3 a Free account's existing connection is listed as Paused under an upgrade note", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Entitlement Paused");
  await subscribeToPro(page, email);
  const app = await connectApp(page, request, { scope: "profile:read" });
  await page.goto(DEVELOPER);
  const card = page.locator("#connected-apps");
  await expect(card).toContainText(app.name);
  await expect(card.getByText(CARD_NEEDS_PRO)).toHaveCount(0);
  await expect(card.getByText("Paused", { exact: true })).toHaveCount(0);

  await endSubscription(page, email);
  await page.goto(DEVELOPER);

  await expect(card.getByText(CARD_NEEDS_PRO)).toBeVisible();
  await expect(card.getByRole("link", { name: "See plans" })).toHaveAttribute(
    "href",
    onPath("/pricing"),
  );
  await expect(card).toContainText(app.name);
  await expect(card.getByText("Paused", { exact: true })).toBeVisible();
  await expect(
    card.getByRole("button", { name: "Disconnect app" }),
  ).toHaveCount(1);
  const text = await card.innerText();
  expect(
    text.indexOf(CARD_NEEDS_PRO),
    "the note is above the connection",
  ).toBeLessThan(text.indexOf(app.name));
});

test("S4 a connection pauses when Pro ends and works again after resubscribing", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Entitlement Lapsed");
  await subscribeToPro(page, email);
  const app = await connectApp(page, request, { scope: "profile:read" });
  const token = app.tokens.access_token;
  await expectToolWorks(await callTool(request, token, "get_profile"));

  await endSubscription(page, email);

  let problem: { code?: string; detail?: string } | null = null;
  await expect
    .poll(
      async () => {
        problem = await toolProblem(
          await callTool(request, token, "get_profile"),
        );
        return problem?.code ?? null;
      },
      { timeout: 15_000 },
    )
    .toBe("upgrade_required");
  expect(problem!.detail).toBe(
    `Connected apps need the Pro plan. Upgrade at ${String(testInfo.project.use.baseURL)}/pricing.`,
  );
  await expectToolWorks(await callTool(request, token, "list_plans"));

  await subscribeToPro(page, email);

  await expect(async () => {
    await expectToolWorks(await callTool(request, token, "get_profile"));
  }).toPass({ timeout: 15_000 });
});

test("S5 Pricing shows what each plan includes", async ({ page }) => {
  const response = await page.goto("/pricing");
  expect(response?.status()).toBe(200);

  const pro = planCard(page, "Pro");
  await expect(pro.getByText(INCLUDED).first()).toBeVisible();
  await expect(
    pro.getByRole("list").getByText(CONNECTED_AI_APPS, { exact: true }),
  ).toBeVisible();

  const free = planCard(page, "Free");
  await expect(free.getByText(FREE_INCLUDED).first()).toBeVisible();
  await expect(free.getByText(CONNECTED_AI_APPS)).toHaveCount(0);
  await expect(free.getByText(INCLUDED)).toHaveCount(0);
});

test("S6 Plan and payment lists what the current plan includes", async ({
  page,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Entitlement Included");
  await page.goto(PLAN);
  await expect(main(page).getByText(INCLUDED).first()).toBeVisible();
  await expect(main(page).getByText(FREE_INCLUDED).first()).toBeVisible();
  await expect(main(page).getByText(CONNECTED_AI_APPS)).toHaveCount(0);

  await subscribeToPro(page, email);

  await page.goto(PLAN);

  await expect(main(page).getByText(INCLUDED).first()).toBeVisible();
  await expect(
    main(page).getByRole("list").getByText(CONNECTED_AI_APPS, { exact: true }),
  ).toBeVisible();
});

test("S7 billing lists the account's features and hand-made tokens work on every plan", async ({
  browser,
  request,
}, testInfo) => {
  const plans: {
    name: string;
    pro: boolean;
    admin: boolean;
    features: string[];
  }[] = [
    { name: "Entitlement Token Free", pro: false, admin: false, features: [] },
    {
      name: "Entitlement Token Pro",
      pro: true,
      admin: false,
      features: ["connected_apps"],
    },
    {
      name: "Entitlement Token Admin",
      pro: false,
      admin: true,
      features: ["connected_apps"],
    },
  ];
  for (const plan of plans) {
    const page = await (await browser.newContext()).newPage();
    const email = await createAccount(page, testInfo, plan.name);
    if (plan.pro) await subscribeToPro(page, email);
    if (plan.admin) grantAdmin(email);
    const billingToken = await newToken(
      page,
      "Billing reader",
      "Read your billing (billing:read)",
      "Scripts and apps (JSON API)",
    );
    const profileToken = await newToken(
      page,
      "Profile reader",
      "Read your profile (profile:read)",
      "Scripts and apps (JSON API)",
    );
    const mcpToken = await newToken(
      page,
      "Assistant",
      "Read your profile (profile:read)",
      "AI assistants (MCP)",
    );
    await page.context().close();

    const billing = await request.get("/api/v1/billing", {
      headers: bearer(billingToken),
    });
    expect(billing.status(), `${plan.name} reads billing`).toBe(200);
    const body = await billing.json();
    expect(body.plan, `${plan.name} is on the expected plan`).toBe(
      plan.pro ? "pro" : "free",
    );
    expect(body.features, `${plan.name} features`).toEqual(plan.features);

    const me = await getMe(request, `Bearer ${profileToken}`);
    expect(me.status(), `${plan.name} JSON token works`).toBe(200);
    expect(await me.json()).toMatchObject({ email });
    const profile = await expectToolWorks(
      await callTool(request, mcpToken, "get_profile"),
    );
    expect(profile).toMatchObject({ email });
  }
});

test("S8 an admin on Free sees the approval screen with Allow access", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Entitlement Admin");
  const client = await newClient(request);
  await openApproval(page, client, testInfo);
  await expectUpgradePage(page, client);

  grantAdmin(email);
  await openApproval(page, client, testInfo);

  await expectApprovalScreen(page, client);
});

import { randomBytes } from "node:crypto";
import type { APIRequestContext, APIResponse, Locator, Page, TestInfo } from "@playwright/test";
import { callMcp } from "../support/api";
import { connectApp } from "../support/connected-apps";
import { ACCOUNT_PASSWORD, createAccount } from "../support/flows";
import { startLoopback, type Loopback } from "../support/loopback";
import {
  authorizePath,
  exchangeCode,
  expectTokens,
  pkce,
  randomState,
  registerClient,
  registerClientWithMetadata,
} from "../support/oauth";
import { subscribeToPro } from "../support/plan-entitlements";
import { expect, test } from "../support/test";

const DOCS = "/docs/ai-assistants";
const DEVELOPER = "/account/developer";
const DOCS_HEADING = "Connect an AI assistant";
const NEEDS_PRO = "Connecting by signing in needs the Pro plan.";
const SECTIONS = ["Claude", "ChatGPT", "Claude Code", "Codex", "Cursor", "VS Code", "Other assistants"];
const API_REFERENCE_LINK = "Connect an AI assistant";
const ASK_FIRST =
  "Ask the person before using a tool that changes something or starts a payment. Tools that only read need no confirmation.";
const SKILL_DESCRIPTION_END = "This file sets Webserver up.";
const PROFILE_READ = "Read your profile (profile:read)";
const ELSEWHERE = "https://elsewhere.test/mcp";
const HINTS = ["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"] as const;
const STATELESS = "2026-07-28";
const VERSION_META = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_META = "io.modelcontextprotocol/clientCapabilities";
const HOUR_MS = 60 * 60 * 1000;
const FIVE_MINUTES_MS = 5 * 60 * 1000;

const READS = {
  readOnlyHint: true,
  destructiveHint: false,
  idempotentHint: true,
  openWorldHint: false,
};
const SETS_VALUES = {
  readOnlyHint: false,
  destructiveHint: false,
  idempotentHint: true,
  openWorldHint: false,
};
const CHANGES_EACH_TIME = {
  readOnlyHint: false,
  destructiveHint: false,
  idempotentHint: false,
  openWorldHint: false,
};
const TOOL_HINTS: Record<string, Record<string, boolean>> = {
  get_profile: READS,
  get_newsletters: READS,
  get_billing: READS,
  list_plans: READS,
  update_profile: SETS_VALUES,
  update_newsletters: SETS_VALUES,
  send_feedback: CHANGES_EACH_TIME,
  start_checkout: CHANGES_EACH_TIME,
};

type Tool = {
  name: string;
  title?: unknown;
  annotations?: Record<string, unknown>;
};

let loopbacks: Loopback[] = [];

test.describe.configure({ timeout: 90_000 });

test.afterEach(async () => {
  await Promise.all(loopbacks.map((loopback) => loopback.close()));
  loopbacks = [];
});

function origin(testInfo: TestInfo): string {
  return String(testInfo.project.use.baseURL);
}

function mcpUrl(testInfo: TestInfo): string {
  return `${origin(testInfo)}/mcp`;
}

function onPath(path: string): RegExp {
  return new RegExp(`^[^?#]*${path.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:[?#].*)?$`);
}

function flat(text: string): string {
  return text.replace(/\s+/g, " ");
}

function wordIn(text: string, word: string): boolean {
  return new RegExp(`\\b${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\b`).test(text);
}

async function listen(path?: string): Promise<Loopback> {
  const loopback = await startLoopback(path);
  loopbacks.push(loopback);
  return loopback;
}

function anonymousMcp(
  request: APIRequestContext,
  method: string,
  params: Record<string, unknown> = {},
) {
  return request.post("/mcp", { data: { jsonrpc: "2.0", id: 1, method, params } });
}

type StatelessCall = {
  params?: Record<string, unknown>;
  version?: string;
  metaVersion?: string;
  headers?: Record<string, string>;
  omit?: string[];
  omitMeta?: string[];
  withoutMeta?: boolean;
};

function statelessMcp(request: APIRequestContext, method: string, call: StatelessCall = {}) {
  const version = call.version ?? STATELESS;
  const params = call.params ?? {};
  const headers: Record<string, string> = {
    Accept: "application/json, text/event-stream",
    "MCP-Protocol-Version": version,
    "Mcp-Method": method,
    ...(method === "tools/call" ? { "Mcp-Name": String(params.name) } : {}),
    ...call.headers,
  };
  for (const name of call.omit ?? []) delete headers[name];
  const meta: Record<string, unknown> = {
    [VERSION_META]: call.metaVersion ?? version,
    [CAPABILITIES_META]: {},
  };
  for (const key of call.omitMeta ?? []) delete meta[key];
  return request.post("/mcp", {
    headers,
    data: {
      jsonrpc: "2.0",
      id: 1,
      method,
      params: call.withoutMeta ? params : { ...params, _meta: meta },
    },
  });
}

async function expectComplete(response: APIResponse, what: string) {
  expect(response.status(), `${what} is answered`).toBe(200);
  const body = await response.json();
  expect(body.error, `${what} gets no JSON-RPC error`).toBeUndefined();
  expect(body.result?.resultType, `${what} has resultType`).toBe("complete");
  return body.result;
}

async function expectRpcError(response: APIResponse, status: number, code: number, what: string) {
  expect(response.status(), `${what} gets HTTP ${status}`).toBe(status);
  const body = await response.json();
  expect(body.error?.code, `${what} gets JSON-RPC ${code}`).toBe(code);
  return body.error;
}

async function expectToolWorks(response: APIResponse) {
  expect(response.status(), "the tool call is accepted").toBe(200);
  const body = await response.json();
  expect(body.error, "no JSON-RPC error").toBeUndefined();
  expect(body.result.isError, "the tool succeeded").toBe(false);
  return body.result.structuredContent;
}

async function expectCopies(page: Page, button: Locator, text: string, browserName: string) {
  await expect(button).toBeVisible();
  if (browserName !== "chromium") return;
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await button.click();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()), {
      message: "Copy address puts the address on the clipboard",
    })
    .toBe(text);
}

async function fullScope(request: APIRequestContext): Promise<string> {
  const metadata = await request.get("/.well-known/oauth-authorization-server");
  expect(metadata.status()).toBe(200);
  const scopes: string[] = (await metadata.json()).scopes_supported;
  return scopes.filter((scope) => scope !== "offline_access").join(" ");
}

async function fullScopeTools(page: Page, request: APIRequestContext, testInfo: TestInfo, name: string) {
  const email = await createAccount(page, testInfo, name);
  await subscribeToPro(page, email);
  const app = await connectApp(page, request, {
    scope: await fullScope(request),
    password: ACCOUNT_PASSWORD,
  });
  const response = await callMcp(request, app.tokens.access_token, "tools/list");
  expect(response.status()).toBe(200);
  return response.json();
}

function keysIn(value: unknown, found: Set<string> = new Set()): Set<string> {
  if (Array.isArray(value)) {
    value.forEach((item) => keysIn(item, found));
  } else if (value && typeof value === "object") {
    for (const [key, inner] of Object.entries(value)) {
      found.add(key);
      keysIn(inner, found);
    }
  }
  return found;
}

test("S1 the public docs page shows how to connect each assistant", async ({
  page,
  request,
  browserName,
}, testInfo) => {
  const response = await page.goto(DOCS);
  expect(response?.status(), `${DOCS} is a public page`).toBe(200);
  await expect(page.getByRole("heading", { name: DOCS_HEADING, level: 1 })).toBeVisible();

  await expect(page.getByText(mcpUrl(testInfo)).filter({ visible: true }).first()).toBeVisible();
  await expectCopies(
    page,
    page.getByRole("button", { name: "Copy address" }).first(),
    mcpUrl(testInfo),
    browserName,
  );
  await expect(page.getByText(NEEDS_PRO).first()).toBeVisible();
  for (const section of SECTIONS) {
    await expect(
      page.getByRole("heading", { name: section, exact: true, level: 2 }),
    ).toBeVisible();
  }
  await expect(
    page.getByText(`Read ${origin(testInfo)}/SKILL.md and set up Webserver`).first(),
  ).toBeVisible();
  await expect(page.getByRole("link", { name: "SKILL.md", exact: true }).first()).toHaveAttribute(
    "href",
    onPath("/SKILL.md"),
  );

  const llms = await request.get("/llms.txt");
  expect(llms.status()).toBe(200);
  expect(await llms.text(), "/llms.txt lists the page").toContain(DOCS);

  await page.goto("/docs/api");
  await expect(page.getByRole("heading", { name: "API reference", level: 1 })).toBeVisible();
  const toDocs = page.getByRole("link", { name: API_REFERENCE_LINK, exact: true }).first();
  await expect(toDocs).toHaveAttribute("href", onPath(DOCS));
  await toDocs.click();
  await expect(page).toHaveURL(onPath(DOCS));
  await expect(page.getByRole("heading", { name: DOCS_HEADING, level: 1 })).toBeVisible();
});

test("S2 the Connected apps card shows the MCP address and how to connect", async ({
  page,
  browserName,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Address Reader");
  await subscribeToPro(page, email);

  await page.goto(DEVELOPER);
  const card = page.locator("#connected-apps");
  await expect(card.getByRole("heading", { name: "Connected apps" })).toBeVisible();

  await expect(card.getByText("MCP address").first()).toBeVisible();
  await expect(card.getByText(mcpUrl(testInfo)).filter({ visible: true }).first()).toBeVisible();
  await expectCopies(
    page,
    card.getByRole("button", { name: "Copy address" }),
    mcpUrl(testInfo),
    browserName,
  );
  const howTo = card.getByRole("link", { name: "How do I connect an assistant?" });
  await expect(howTo).toHaveAttribute("href", onPath(DOCS));
  await howTo.click();
  await expect(page).toHaveURL(onPath(DOCS));
  await expect(page.getByRole("heading", { name: DOCS_HEADING, level: 1 })).toBeVisible();
});

test("S3 /SKILL.md tells any agent how to connect and names every tool", async ({
  page,
  request,
}, testInfo) => {
  const response = await request.get("/SKILL.md");
  expect(response.status(), "/SKILL.md is served to anyone").toBe(200);
  expect(response.headers()["content-type"]).toMatch(/^text\/markdown\b/);
  const skill = await response.text();

  const frontmatter = skill.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n/)?.[1];
  expect(frontmatter, "the file starts with frontmatter").toBeTruthy();
  expect(frontmatter).toMatch(/^name:\s*["']?webserver["']?\s*$/m);
  expect(flat(frontmatter!)).toContain(SKILL_DESCRIPTION_END);

  expect(skill).toContain(mcpUrl(testInfo));
  expect(skill).toContain(DOCS);
  expect(wordIn(skill, "Pro"), "it says connecting needs the Pro plan").toBe(true);
  expect(flat(skill)).toContain(ASK_FIRST);
  expect(wordIn(skill, "code") && wordIn(skill, "detail"), "it explains code and detail").toBe(true);
  expect(skill).not.toMatch(/token/i);

  const list = await fullScopeTools(page, request, testInfo, "Skill Reader");
  const names: string[] = list.result.tools.map((tool: Tool) => tool.name);
  expect(names.length).toBeGreaterThan(1);
  for (const name of names) {
    expect(wordIn(skill, name), `/SKILL.md names ${name}`).toBe(true);
  }
});

test("S4 a client offering none connects on any loopback port without resource", async ({
  page,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Any Client Owner");
  await subscribeToPro(page, email);
  const loopback = await listen();
  const registered = new URL(loopback.redirectUri);
  registered.port = "";
  expect(registered.href).toBe("http://127.0.0.1/callback");
  const name = `Assistant ${randomBytes(3).toString("hex")}`;

  const clientId = await registerClientWithMetadata(request, {
    client_name: name,
    redirect_uris: [registered.href],
    grant_types: ["authorization_code", "refresh_token", "client_credentials"],
    response_types: ["code"],
    token_endpoint_auth_methods_supported: ["none", "private_key_jwt"],
  });

  const { verifier, challenge } = pkce();
  const state = randomState();
  await page.goto(
    authorizePath({
      clientId,
      redirectUri: loopback.redirectUri,
      scope: "profile:read offline_access",
      state,
      challenge,
    }),
  );
  await expect(page.getByRole("heading", { name: `Connect ${name}` })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: PROFILE_READ, exact: true })).toBeChecked();
  await expect(page.getByRole("checkbox")).toHaveCount(1);
  await expect(page.getByText(/offline_access/)).toHaveCount(0);

  await page.getByRole("button", { name: "Allow access" }).click();
  const params = await loopback.nextCallback(page);
  expect(params.get("error")).toBeNull();
  expect(params.get("state"), "the state comes back unchanged").toBe(state);
  const code = params.get("code");
  expect(code, "the code arrives on the port the client asked for").toBeTruthy();

  const tokens = await expectTokens(
    await exchangeCode(request, {
      clientId,
      redirectUri: loopback.redirectUri,
      code: code!,
      verifier,
    }),
  );
  const profile = await expectToolWorks(
    await callMcp(request, tokens.access_token, "tools/call", { name: "get_profile", arguments: {} }),
  );
  expect(profile).toMatchObject({ name: "Any Client Owner", email });

  const metadata = await request.get("/.well-known/oauth-authorization-server");
  expect((await metadata.json()).scopes_supported).toContain("offline_access");

  const credentials = await request.post("/oauth/token", {
    form: { grant_type: "client_credentials", client_id: clientId, scope: "profile:read" },
  });
  expect(credentials.ok(), "the extra grant type is never issued").toBe(false);
  expect(await credentials.text()).not.toContain("access_token");
});

test("S5 a client naming another resource is refused", async ({ page, request }, testInfo) => {
  const email = await createAccount(page, testInfo, "Resource Guard");
  await subscribeToPro(page, email);
  const loopback = await listen();
  const name = `Claude ${randomBytes(3).toString("hex")}`;
  const clientId = await registerClient(request, name, [loopback.redirectUri]);

  const state = randomState();
  await page.goto(
    authorizePath({
      clientId,
      redirectUri: loopback.redirectUri,
      scope: "profile:read",
      state,
      challenge: pkce().challenge,
      resource: ELSEWHERE,
    }),
  );

  const params = await loopback.nextCallback(page);
  expect(params.get("error")).toBe("invalid_target");
  expect(params.get("code")).toBeNull();
  expect(params.get("state")).toBe(state);
  expect(loopback.received).toHaveLength(1);
});

test("S6 initialize answers the version asked for, or the newest one", async ({ request }) => {
  const cases: [asked: string, answered: string][] = [
    ["2025-11-25", "2025-11-25"],
    ["2030-01-01", "2025-11-25"],
    ["2025-06-18", "2025-06-18"],
    ["2025-03-26", "2025-03-26"],
  ];
  for (const [asked, answered] of cases) {
    const response = await anonymousMcp(request, "initialize", {
      protocolVersion: asked,
      capabilities: {},
      clientInfo: { name: "e2e", version: "1" },
    });
    expect(response.status()).toBe(200);
    expect((await response.json()).result.protocolVersion, `asking for ${asked}`).toBe(answered);
  }
});

test("S9 a 2026-07-28 client works without initialize and gets the new errors", async ({
  request,
}, testInfo) => {
  const discover = await expectComplete(await statelessMcp(request, "server/discover"), "server/discover");
  expect(discover.cacheScope).toBe("public");
  expect(discover.ttlMs).toBe(HOUR_MS);

  const list = await expectComplete(await statelessMcp(request, "tools/list"), "tools/list");
  expect(list.cacheScope).toBe("private");
  expect(list.ttlMs).toBe(FIVE_MINUTES_MS);
  expect(list.tools.map((tool: Tool) => tool.name)).toEqual(["list_plans"]);

  const plans = await expectComplete(
    await statelessMcp(request, "tools/call", { params: { name: "list_plans", arguments: {} } }),
    "tools/call list_plans",
  );
  expect(plans.isError).toBe(false);

  const profile = await statelessMcp(request, "tools/call", {
    params: { name: "get_profile", arguments: {} },
  });
  expect(profile.status(), "get_profile without a token asks for sign-in").toBe(401);
  const challenge = profile.headers()["www-authenticate"] ?? "";
  const metadataUrl = challenge.match(/^Bearer\b.*\bresource_metadata="([^"]+)"/)?.[1];
  expect(metadataUrl, `WWW-Authenticate names resource metadata: ${challenge}`).toBeTruthy();
  const metadata = await request.get(metadataUrl!);
  expect(metadata.status()).toBe(200);
  expect((await metadata.json()).resource).toBe(mcpUrl(testInfo));

  await expectRpcError(
    await statelessMcp(request, "tools/list", { headers: { "Mcp-Method": "server/discover" } }),
    400,
    -32020,
    "an Mcp-Method header that doesn't match the body",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { omit: ["Mcp-Method"] }),
    400,
    -32020,
    "a missing Mcp-Method header",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/call", {
      params: { name: "list_plans", arguments: {} },
      omit: ["Mcp-Name"],
    }),
    400,
    -32020,
    "a tools/call without Mcp-Name",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { omitMeta: [CAPABILITIES_META] }),
    400,
    -32602,
    "a request without clientCapabilities in its _meta",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { omitMeta: [VERSION_META] }),
    400,
    -32602,
    "a request without the _meta version",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { withoutMeta: true }),
    400,
    -32602,
    "a request without _meta",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", {
      omit: ["Mcp-Method"],
      omitMeta: [CAPABILITIES_META],
    }),
    400,
    -32020,
    "a missing Mcp-Method header, checked before clientCapabilities",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", {
      metaVersion: "2025-11-25",
      omitMeta: [CAPABILITIES_META],
    }),
    400,
    -32602,
    "a missing clientCapabilities, checked before the version comparison",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { metaVersion: "2025-11-25" }),
    400,
    -32020,
    "a header version that differs from the _meta one",
  );
  await expectRpcError(
    await statelessMcp(request, "tools/list", { version: "2030-01-01", metaVersion: STATELESS }),
    400,
    -32020,
    "a version mismatch, checked before version support",
  );
  const unsupported = await expectRpcError(
    await statelessMcp(request, "server/discover", { version: "2030-01-01" }),
    400,
    -32022,
    "MCP-Protocol-Version 2030-01-01",
  );
  expect(unsupported.data?.supported, "error.data.supported lists the supported versions").toContain(
    STATELESS,
  );
  await expectRpcError(
    await statelessMcp(request, "nothing/here"),
    404,
    -32601,
    "an unknown method",
  );

  const foreign = await statelessMcp(request, "server/discover", {
    headers: { Origin: "https://elsewhere.test" },
  });
  expect(foreign.status(), "a request from another site is refused").toBe(403);
  await expectComplete(
    await statelessMcp(request, "server/discover", { headers: { Origin: origin(testInfo) } }),
    "server/discover from this app's own origin",
  );

  const unversioned = await anonymousMcp(request, "tools/list");
  expect(unversioned.status(), "a request without MCP-Protocol-Version is served as today").toBe(200);
  expect((await unversioned.json()).result.tools.map((tool: Tool) => tool.name)).toEqual([
    "list_plans",
  ]);
});

test("S7 every tool has a title, annotations, a self-contained schema and a short name", async ({
  page,
  request,
}, testInfo) => {
  const list = await fullScopeTools(page, request, testInfo, "Tool Inspector");
  const tools: Tool[] = list.result.tools;
  expect(tools.map((tool) => tool.name)).toEqual(expect.arrayContaining(Object.keys(TOOL_HINTS)));

  for (const tool of tools) {
    expect(typeof tool.title, `${tool.name} has a title`).toBe("string");
    expect(String(tool.title).trim(), `${tool.name} has a title`).not.toBe("");
    for (const hint of HINTS) {
      expect(typeof tool.annotations?.[hint], `${tool.name} declares ${hint}`).toBe("boolean");
    }
    expect(tool.annotations?.openWorldHint, `${tool.name} openWorldHint`).toBe(false);
    const expected = TOOL_HINTS[tool.name];
    if (expected) expect(tool.annotations, `${tool.name} annotations`).toMatchObject(expected);
  }
  expect(tools.find((tool) => tool.name === "get_profile")?.title).toBe("Get your profile");

  const refs = [...keysIn(list)].filter((key) => key === "$ref" || key === "$defs");
  expect(refs, "no $ref or $defs anywhere in tools/list").toEqual([]);

  for (const tool of tools) {
    expect(tool.name).toMatch(/^[a-z0-9_]{1,64}$/);
  }
});

test.describe("with an unregistered redirect", () => {
  test.use({ allowedConsoleErrors: [/status of 400/] });

  test("S8 the Can't connect this app page links to the assistant docs", async ({
    page,
    request,
  }, testInfo) => {
    const loopback = await listen();
    const stranger = await listen("/elsewhere");
    const name = `Claude ${randomBytes(3).toString("hex")}`;
    const clientId = await registerClient(request, name, [loopback.redirectUri]);

    const response = await page.goto(
      authorizePath({
        clientId,
        redirectUri: stranger.redirectUri,
        scope: "profile:read",
        state: randomState(),
        challenge: pkce().challenge,
        resource: mcpUrl(testInfo),
      }),
    );
    expect(response?.status()).toBe(400);
    await expect(page.getByRole("heading", { name: "Can't connect this app" })).toBeVisible();
    expect(stranger.received).toEqual([]);
    expect(loopback.received).toEqual([]);

    const docs = page.getByRole("link", { name: "See which assistants work and how to connect them" });
    await expect(docs).toHaveAttribute("href", onPath(DOCS));
    await docs.click();
    await expect(page).toHaveURL(onPath(DOCS));
    await expect(page.getByRole("heading", { name: DOCS_HEADING, level: 1 })).toBeVisible();
  });
});

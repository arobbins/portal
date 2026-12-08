import { randomBytes } from "node:crypto";
import type { APIRequestContext, Browser, BrowserContext, Locator, Page } from "@playwright/test";
import { openAdmin } from "../support/admin";
import { bearer, callMcp, createToken, type Access } from "../support/api";
import { parseCsv } from "../support/csv";
import { ACCOUNT_PASSWORD, createAccount } from "../support/flows";
import { exclusively } from "../support/lock";
import { expect, test } from "../support/test";
import { expectShown } from "../support/toasts";
import { readZip } from "../support/zip";

const PROBLEMS = "/admin/problems";
const CAPTION = "Open API problems";
const EMPTY = "No API problems.";
const COLUMNS = ["Endpoint", "Code", "Field", "Errors", "Accounts", "First seen", "Last seen"];
const WRITE: Access = "Read and update your profile (profile:write)";
const MCP = "AI assistants (MCP)";
const DELETED = "Deleted account";
const MARKED = "Marked fixed.";
const LOGGED = "Marked API problem fixed";
const ISO_UTC = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/;
const NOT_COUNTED = ["insufficient_scope", "unauthorized", "invalid_token"];
const CSV_COLUMNS = ["endpoint", "code", "field", "client", "count", "first_seen", "last_seen"];

type Signal = { endpoint: string; code: string; field?: string };
type ListedRow = { row: Locator; text: string };
type Listed = {
  endpoint: string;
  code: string;
  field: string;
  errors: number;
  accounts: number;
  rows: ListedRow[];
};
type Channel = "api" | "mcp";

const NAME_TOO_LONG: Signal = { endpoint: "update-profile", code: "name_too_long", field: "name" };
const INVALID_JSON: Signal = { endpoint: "update-profile", code: "invalid_json", field: "" };
const UNKNOWN_TOOL: Signal = { endpoint: "unknown", code: "unknown_tool" };
const FIXABLE: Signal = {
  endpoint: "send-feedback",
  code: "unknown_problem_code",
  field: "problem_code",
};

const contexts: BrowserContext[] = [];

test.use({ allowedConsoleErrors: [/status of 40[34]/] });
test.describe.configure({ timeout: 120_000 });

test.afterEach(async () => {
  await Promise.all(contexts.splice(0).map((context) => context.close()));
});

function hex(): string {
  return randomBytes(4).toString("hex");
}

function named(signal: Signal): string {
  return [signal.endpoint, signal.code, signal.field].filter((part) => part !== undefined).join(" / ");
}

async function newPage(browser: Browser): Promise<Page> {
  const context = await browser.newContext();
  contexts.push(context);
  return context.newPage();
}

async function newAdmin(browser: Browser): Promise<{ admin: Page; adminEmail: string }> {
  const admin = await newPage(browser);
  const adminEmail = await openAdmin(admin);
  return { admin, adminEmail };
}

async function sendTooLongName(request: APIRequestContext, token: string) {
  const response = await request.patch("/api/v1/me", {
    headers: bearer(token),
    data: { name: "x".repeat(101) },
  });
  expect(response.status(), "a 101-character name is refused").toBe(422);
  expect((await response.json()).code).toBe("name_too_long");
}

async function sendUnknownProblemCode(request: APIRequestContext, token: string) {
  const response = await request.post("/api/v1/feedback", {
    headers: bearer(token),
    data: { category: "other", message: "Which code was that?", problem_code: "not_a_real_code" },
  });
  expect(response.status(), "feedback naming an unknown problem code is refused").toBe(422);
  expect((await response.json()).code).toBe(FIXABLE.code);
}

async function sendFeedback(request: APIRequestContext, token: string, channel: Channel) {
  const message = `Which token sent this? ${hex()}`;
  const data = { category: "other", message };
  if (channel === "api") {
    const response = await request.post("/api/v1/feedback", { headers: bearer(token), data });
    expect(response.status(), "the token sends feedback").toBe(200);
  } else {
    const response = await callMcp(request, token, "tools/call", {
      name: "send_feedback",
      arguments: data,
    });
    expect((await response.json()).result?.isError, "the token sends feedback").toBe(false);
  }
  return message;
}

async function feedbackTokenId(admin: Page, message: string): Promise<string> {
  await admin.goto("/admin/feedback");
  const row = admin.getByRole("row").filter({ hasText: message });
  await expect(row).toHaveCount(1);
  const id = (await row.innerText()).match(/\btok_[A-Za-z0-9]+/)?.[0];
  expect(id, "API feedback names the token's tok_ id").toBeTruthy();
  return id!;
}

async function tokenIdOf(admin: Page, request: APIRequestContext, token: string, channel: Channel) {
  return feedbackTokenId(admin, await sendFeedback(request, token, channel));
}

function problemsTable(page: Page): Locator {
  return page.getByRole("table", { name: CAPTION });
}

function firstLine(text = ""): string {
  return text.split("\n")[0].trim();
}

function numberIn(text = ""): number {
  const digits = firstLine(text).match(/\d[\d,]*/)?.[0];
  return digits ? Number(digits.replaceAll(",", "")) : Number.NaN;
}

async function listedSignals(page: Page): Promise<Listed[]> {
  const table = problemsTable(page);
  await expect(
    table.or(page.getByText(EMPTY, { exact: true })).first(),
    `${PROBLEMS} shows the "${CAPTION}" table or "${EMPTY}"`,
  ).toBeVisible();
  if (!(await table.isVisible())) return [];
  const rows = table.getByRole("row");
  const [header = [], ...shown] = await rows.evaluateAll((elements) =>
    elements.map((row) => [...(row as HTMLTableRowElement).cells].map((cell) => cell.innerText)),
  );
  const columns = header.map((name) => name.trim());
  const cell = (cells: string[], name: string) => cells[columns.indexOf(name)];
  const listed: Listed[] = [];
  shown.forEach((cells, index) => {
    const endpoint = firstLine(cell(cells, "Endpoint"));
    const code = firstLine(cell(cells, "Code"));
    const row = { row: rows.nth(index + 1), text: cells.join("\t") };
    if (/^[a-z][a-z0-9-]*$/.test(endpoint) && /^[a-z][a-z0-9_]*$/.test(code)) {
      listed.push({
        endpoint,
        code,
        field: firstLine(cell(cells, "Field")),
        errors: numberIn(cell(cells, "Errors")),
        accounts: numberIn(cell(cells, "Accounts")),
        rows: [row],
      });
    } else {
      listed.at(-1)?.rows.push(row);
    }
  });
  return listed;
}

function isSignal(listed: Listed, signal: Signal): boolean {
  if (listed.endpoint !== signal.endpoint || listed.code !== signal.code) return false;
  if (signal.field === undefined) return true;
  if (signal.field === "") return /^[—–-]?$/.test(listed.field);
  return listed.field === signal.field;
}

async function findSignal(page: Page, signal: Signal, key?: string): Promise<Listed | undefined> {
  return (await listedSignals(page)).find(
    (listed) => isSignal(listed, signal) && (!key || listed.rows.some(({ text }) => text.includes(key))),
  );
}

async function signalWith(admin: Page, signal: Signal, key: string): Promise<Listed> {
  let found: Listed | undefined;
  await expect(async () => {
    await admin.goto(PROBLEMS);
    found = await findSignal(admin, signal, key);
    expect(found, `${PROBLEMS} lists ${named(signal)} with ${key}`).toBeDefined();
  }).toPass({ timeout: 20_000 });
  return found!;
}

async function accountLine(listed: Listed, key: string): Promise<Locator> {
  const holder = listed.rows.find(({ text }) => text.includes(key));
  expect(holder, `${named(listed)} lists ${key}`).toBeDefined();
  const items = holder!.row.getByRole("listitem").filter({ hasText: key });
  return (await items.count()) > 0 ? items.last() : holder!.row;
}

async function countsIn(line: Locator, ...known: string[]): Promise<number[]> {
  let text = await line.innerText();
  for (const value of known) text = text.split(value).join(" ");
  text = text.replace(/\btok_[A-Za-z0-9]+/g, " ");
  return [...text.matchAll(/(?<![\w.:@-])\d[\d,]*(?![\w.:@-])/g)].map(([digits]) =>
    Number(digits.replaceAll(",", "")),
  );
}

async function markFixedButton(listed: Listed): Promise<Locator> {
  for (const { row } of listed.rows) {
    const button = row.getByRole("button", { name: /^Mark fixed/ });
    if ((await button.count()) > 0) return button.first();
  }
  throw new Error(`${named(listed)} has no Mark fixed button in its row or the rows under it`);
}

function markFixedDialog(page: Page): Locator {
  return page.getByRole("dialog", { name: "Mark fixed" });
}

async function clearLeftover(admin: Page, signal: Signal) {
  await admin.goto(PROBLEMS);
  const leftover = await findSignal(admin, signal);
  if (!leftover) return;
  await (await markFixedButton(leftover)).click();
  await expect(markFixedDialog(admin)).toBeVisible();
  await markFixedDialog(admin).getByRole("button", { name: "Mark fixed" }).click();
  await expectShown(admin.getByText(MARKED, { exact: true }), `toast "${MARKED}"`);
  await admin.goto(PROBLEMS);
  expect(await findSignal(admin, signal), `${named(signal)} starts cleared`).toBeUndefined();
}

async function deleteOwnAccount(page: Page) {
  await page.goto("/account");
  await page.getByRole("button", { name: "Delete account" }).click();
  const dialog = page.getByRole("dialog", { name: "Delete account" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Type DELETE to confirm").fill("DELETE");
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");
  await expect(page).toHaveURL("/login");
}

async function exportData(page: Page): Promise<Map<string, string>> {
  await page.goto("/account");
  await page.getByRole("button", { name: "Export data" }).click();
  const dialog = page.getByRole("dialog", { name: "Export data" });
  await expect(dialog).toBeVisible();
  const download = page.waitForEvent("download");
  await dialog.getByLabel("Current password").fill(ACCOUNT_PASSWORD);
  await dialog.getByLabel("Current password").press("Enter");
  return readZip(await (await download).path());
}

test("S1 an API token's errors show on API problems with the account and the token", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Problem Caller");
  const token = await createToken(page, "Problem script", WRITE);
  await sendTooLongName(request, token);
  await sendTooLongName(request, token);
  const { admin } = await newAdmin(browser);
  const client = await tokenIdOf(admin, request, token, "api");

  const signal = await signalWith(admin, NAME_TOO_LONG, email);

  const headers = await problemsTable(admin).getByRole("columnheader").allInnerTexts();
  expect(headers.map((name) => name.trim()).filter((name) => COLUMNS.includes(name))).toEqual(COLUMNS);
  expect(signal.errors, "the signal counts both errors").toBeGreaterThanOrEqual(2);
  expect(signal.accounts, "the signal counts the account").toBeGreaterThanOrEqual(1);
  const line = await accountLine(signal, email);
  await expect(line, "the token's id is the client").toContainText(client);
  expect(await countsIn(line, email, client), "the account's own count").toContain(2);
  await line.getByRole("link", { name: email }).click();
  await expect(admin).toHaveURL(/\/admin\/users\/usr_[A-Za-z0-9]+$/);
  await expect(admin.getByRole("main")).toContainText(email);
});

test("S2 a body that isn't JSON shows as invalid_json with an empty field", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Malformed Caller");
  const token = await createToken(page, "Malformed script", WRITE);
  const response = await request.patch("/api/v1/me", {
    headers: { ...bearer(token), "Content-Type": "application/json" },
    data: Buffer.from("{not json"),
  });
  expect(response.status()).toBe(400);
  expect((await response.json()).code).toBe("invalid_json");
  const { admin } = await newAdmin(browser);

  const signal = await signalWith(admin, INVALID_JSON, email);

  expect(signal.errors, "the signal counts the error").toBeGreaterThanOrEqual(1);
  expect(await countsIn(await accountLine(signal, email), email), "the account's own count").toContain(1);
});

test("S3 MCP errors count under the operation id, and unknown tools without their names", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Assistant Caller");
  const token = await createToken(page, "Problem assistant", WRITE, MCP);
  const nameMarker = `Leaked name ${hex()}`;
  const madeUp = `made_up_${hex()}`;
  const tooLong = await callMcp(request, token, "tools/call", {
    name: "update_profile",
    arguments: { name: `${nameMarker} `.padEnd(101, "z") },
  });
  const result = (await tooLong.json()).result;
  expect(result.isError).toBe(true);
  expect(JSON.parse(result.content[0].text).code).toBe("name_too_long");
  const unknown = await callMcp(request, token, "tools/call", { name: madeUp, arguments: {} });
  expect((await unknown.json()).error?.code, "an unknown tool is refused").toBe(-32602);
  const { admin } = await newAdmin(browser);
  const client = await tokenIdOf(admin, request, token, "mcp");

  const nameSignal = await signalWith(admin, NAME_TOO_LONG, client);
  await expect(await accountLine(nameSignal, client), "the MCP token's line names the account").toContainText(email);
  await signalWith(admin, UNKNOWN_TOOL, client);

  await expect(admin.getByText(madeUp), "the made-up tool name is never shown").toHaveCount(0);
  await expect(admin.getByText(nameMarker), "the name sent is never shown").toHaveCount(0);
});

test("S4 a missing scope and a missing token add no signal", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const email = await createAccount(page, testInfo, "Scopeless Caller");
  const token = await createToken(page, "Read-only script");
  const refused = await request.patch("/api/v1/me", {
    headers: bearer(token),
    data: { name: "Not allowed" },
  });
  expect(refused.status(), "a read-only token can't write the profile").toBe(403);
  const anonymous = await request.patch("/api/v1/me", { data: { name: "Nobody" } });
  expect(anonymous.status(), "no token is refused").toBe(401);
  const { admin } = await newAdmin(browser);

  await admin.goto(PROBLEMS);
  const signals = await listedSignals(admin);

  expect(
    signals.filter(({ code }) => NOT_COUNTED.includes(code)).map(named),
    "no signal for a 401 or 403",
  ).toEqual([]);
  await expect(admin.getByText(email), "the read-only account is under no signal").toHaveCount(0);
});

test("S5 Mark fixed asks first, clears the signal and logs it; the next error starts a fresh count", async ({
  page,
  browser,
  request,
}, testInfo) => {
  test.setTimeout(300_000);
  const email = await createAccount(page, testInfo, "Fixed Caller");
  const token = await createToken(page, "Fixed script");
  const { admin, adminEmail } = await newAdmin(browser);

  await exclusively("api-problems-mark-fixed", async () => {
    await clearLeftover(admin, FIXABLE);
    await sendUnknownProblemCode(request, token);
    await sendUnknownProblemCode(request, token);

    const open = await signalWith(admin, FIXABLE, email);
    expect([open.errors, open.accounts], "2 errors from 1 account").toEqual([2, 1]);
    await (await markFixedButton(open)).click();
    const dialog = markFixedDialog(admin);
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText(
      `Clear 2 errors from 1 account for ${FIXABLE.endpoint} ${FIXABLE.code}? New errors start a fresh count.`,
    );
    await expect(dialog.getByRole("button", { name: "Mark fixed" })).toBeVisible();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toBeHidden();
    const kept = await findSignal(admin, FIXABLE, email);
    expect(kept?.errors, "Cancel leaves the signal as it was").toBe(2);

    await (await markFixedButton(kept!)).click();
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Mark fixed" }).click();
    await expectShown(admin.getByText(MARKED, { exact: true }), `toast "${MARKED}"`);
    await expect(async () => {
      expect(await findSignal(admin, FIXABLE), `${named(FIXABLE)} is gone`).toBeUndefined();
    }).toPass({ timeout: 10_000 });
    await admin.goto("/admin/log");
    const entry = admin
      .getByRole("row")
      .filter({ hasText: LOGGED })
      .filter({ hasText: adminEmail })
      .first();
    await expect(entry, "the admin log names the signal").toContainText(FIXABLE.endpoint);
    await expect(entry, "the admin log names the signal").toContainText(FIXABLE.code);

    await sendUnknownProblemCode(request, token);
    const fresh = await signalWith(admin, FIXABLE, email);
    expect([fresh.errors, fresh.accounts], "a fresh count of 1 error from 1 account").toEqual([1, 1]);
    expect(await countsIn(await accountLine(fresh, email), email), "the account's own count").toContain(1);
  });
});

test("S6 a deleted account's counts stay in the signal as Deleted account", async ({
  page,
  browser,
  request,
}, testInfo) => {
  const leaving = await createAccount(page, testInfo, "Leaving Caller");
  const leavingToken = await createToken(page, "Leaving script", WRITE);
  const stayingPage = await newPage(browser);
  const staying = await createAccount(stayingPage, testInfo, "Staying Caller");
  const stayingToken = await createToken(stayingPage, "Staying script", WRITE);
  await sendTooLongName(request, leavingToken);
  await sendTooLongName(request, leavingToken);
  await sendTooLongName(request, stayingToken);
  const { admin } = await newAdmin(browser);
  const leavingClient = await tokenIdOf(admin, request, leavingToken, "api");
  const before = await signalWith(admin, NAME_TOO_LONG, leavingClient);
  await expect(await accountLine(before, leavingClient)).toContainText(leaving);
  expect(before.rows.some(({ text }) => text.includes(staying)), "both accounts are under the signal").toBe(true);

  await deleteOwnAccount(page);

  const after = await signalWith(admin, NAME_TOO_LONG, leavingClient);
  const gone = await accountLine(after, leavingClient);
  await expect(gone).toContainText(DELETED);
  expect(await countsIn(gone, leavingClient), "the deleted account's count stays").toContain(2);
  await expect(problemsTable(admin).getByRole("link", { name: DELETED })).toHaveCount(0);
  await expect(admin.getByText(leaving), "the deleted email is gone").toHaveCount(0);
  const kept = await accountLine(after, staying);
  await expect(kept.getByRole("link", { name: staying })).toBeVisible();
  expect(after.errors, "the signal keeps its full count").toBeGreaterThanOrEqual(Math.max(before.errors, 3));
});

test("S7 the data export lists the account's own API problems", async ({
  page,
  browser,
  request,
}, testInfo) => {
  await createAccount(page, testInfo, "Exporting Caller");
  const token = await createToken(page, "Exported script", WRITE);
  await sendTooLongName(request, token);
  await sendTooLongName(request, token);
  const { admin } = await newAdmin(browser);
  const client = await tokenIdOf(admin, request, token, "api");

  const files = await exportData(page);

  const file = files.get("api_problems.csv");
  expect(file, "api_problems.csv is in the export").toBeDefined();
  const csv = parseCsv(file!);
  expect(csv.header).toEqual(expect.arrayContaining(CSV_COLUMNS));
  expect(csv.rows, "one row per signal and client").toHaveLength(1);
  const [row] = csv.rows;
  expect(row).toMatchObject({
    endpoint: "update-profile",
    code: "name_too_long",
    field: "name",
    client,
    count: "2",
  });
  expect(row.first_seen).toMatch(ISO_UTC);
  expect(row.last_seen).toMatch(ISO_UTC);
  expect(row.first_seen <= row.last_seen, "first seen is no later than last seen").toBe(true);
});

test("S8 admins open API problems after API feedback; others get what any admin page gives them", async ({
  page,
  browser,
}, testInfo) => {
  const { admin } = await newAdmin(browser);
  const tabs = admin.getByRole("navigation", { name: "Admin" });
  const links = (await tabs.getByRole("link").allInnerTexts()).map((name) => name.trim());
  expect(links).toContain("API feedback");
  expect(links.indexOf("API problems"), "API problems comes right after API feedback").toBe(
    links.indexOf("API feedback") + 1,
  );
  await tabs.getByRole("link", { name: "API problems" }).click();
  await expect(admin).toHaveURL(PROBLEMS);
  await expect(problemsTable(admin).or(admin.getByText(EMPTY, { exact: true })).first()).toBeVisible();

  await createAccount(page, testInfo, "Curious Caller");
  const other = await page.goto("/admin/feedback");
  const otherHeadings = await page.getByRole("heading", { level: 1 }).allInnerTexts();
  const problems = await page.goto(PROBLEMS);

  expect(problems?.status(), "the same status as another admin page").toBe(other?.status());
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(otherHeadings);
});

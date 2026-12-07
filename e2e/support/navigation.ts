import type { Browser, BrowserContext, Locator, Page, Request } from "@playwright/test";

const ARRIVAL_TIMEOUT_MS = 15_000;
const SUBMIT_START_TIMEOUT_MS = 5_000;
const SUBMIT_TIMEOUT_MS = 60_000;
const NO_DOCUMENT = new Set([204, 205]);

type Departure = { request: Request; arrived: Promise<void>; arrive: () => void };

const departures = new WeakMap<Page, Departure>();
const guardedPages = new WeakSet<Page>();
const guardedContexts = new WeakSet<BrowserContext>();

function isMainFrameNavigation(page: Page, request: Request): boolean {
  try {
    return request.isNavigationRequest() && request.frame() === page.mainFrame();
  } catch {
    return false;
  }
}

function depart(page: Page, request: Request) {
  const departure = departures.get(page);
  if (departure) {
    departure.request = request;
    return;
  }
  let arrive = () => {};
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  departures.set(page, { request, arrived, arrive });
}

function land(page: Page) {
  departures.get(page)?.arrive();
  departures.delete(page);
}

export function isLeaving(page: Page): boolean {
  return departures.has(page);
}

export async function arrival(page: Page) {
  const departure = departures.get(page);
  if (!departure) return;
  const timeout = new Promise<void>((resolve) => setTimeout(resolve, ARRIVAL_TIMEOUT_MS));
  await Promise.race([departure.arrived, timeout]);
}

export function guardPage(page: Page) {
  if (guardedPages.has(page)) return;
  guardedPages.add(page);
  page.on("request", (request) => {
    if (isMainFrameNavigation(page, request)) depart(page, request);
  });
  page.on("framenavigated", (frame) => {
    if (frame === page.mainFrame()) land(page);
  });
  page.on("requestfailed", (request) => {
    if (departures.get(page)?.request === request) land(page);
  });
  page.on("requestfinished", async (request) => {
    if (departures.get(page)?.request !== request) return;
    const response = await request.response();
    const attachment = (await response?.headerValue("content-disposition"))?.startsWith("attachment");
    if (response && (NO_DOCUMENT.has(response.status()) || attachment)) land(page);
  });
  page.on("download", () => land(page));
  page.on("close", () => land(page));
  const goto = page.goto.bind(page);
  const reload = page.reload.bind(page);
  page.goto = async (url, options) => {
    await arrival(page);
    return goto(url, options);
  };
  page.reload = async (options) => {
    await arrival(page);
    return reload(options);
  };
}

export function guardContext(context: BrowserContext) {
  if (guardedContexts.has(context)) return;
  guardedContexts.add(context);
  context.pages().forEach(guardPage);
  context.on("page", guardPage);
}

const guardedBrowsers = new WeakSet<Browser>();

export function guardBrowser(browser: Browser) {
  if (guardedBrowsers.has(browser)) return;
  guardedBrowsers.add(browser);
  const newContext = browser.newContext.bind(browser);
  const newPage = browser.newPage.bind(browser);
  browser.newContext = async (options) => {
    const context = await newContext(options);
    guardContext(context);
    return context;
  };
  browser.newPage = async (options) => {
    const page = await newPage(options);
    guardContext(page.context());
    guardPage(page);
    return page;
  };
}

export async function submitForm(field: Locator) {
  const page = field.page();
  const landed = page.waitForEvent("framenavigated", {
    predicate: (frame) => frame === page.mainFrame(),
    timeout: SUBMIT_TIMEOUT_MS,
  });
  landed.catch(() => {});
  const sent = page
    .waitForRequest((request) => isMainFrameNavigation(page, request), { timeout: SUBMIT_START_TIMEOUT_MS })
    .then(
      () => true,
      () => false,
    );
  await field.press("Enter");
  if (!(await sent)) await field.press("Enter");
  await landed;
  await page.waitForLoadState("load");
}

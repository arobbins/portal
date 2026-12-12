import type { Page, Route } from "@playwright/test";
import {
  type Cell,
  type Machine,
  eachCell,
  holdsWithin,
  settledState,
  writeResults,
} from "../support/state-machines";
import { createAccount } from "../support/flows";
import { stripe, stripeStubUrl } from "../support/stripe";
import { addStyles } from "../support/styles";
import { letTimePass } from "../support/time";
import { isShown } from "../support/toasts";
import { expect, test } from "../support/test";

test.skip(({ browserName }) => browserName !== "chromium", "one browser writes the report");
test.describe.configure({ timeout: 180_000 });

const FORM = "/reset-password";
const SUBMIT = "Send reset link";

type SubmitState = "idle" | "busy";
type SubmitEvent =
  | "submit_valid"
  | "submit_invalid"
  | "submit_slow"
  | "press_again"
  | "response_arrives"
  | "back_after_submit";

const ONE_REQUEST = "A busy form sends one request, however often it's pressed.";
const BUSY_IS_SHOWN = "While busy, the button is disabled and shows its spinner.";
const NEVER_STUCK =
  "Once the answer arrives, or Back restores the page, the button is enabled and idle again.";

const formSubmit: Machine<SubmitState, SubmitEvent> = {
  name: "Form submit",
  summary:
    "A form's submit button while a request is on its way, using the reset-password request form: every page form shares the same busy state.",
  testedBy: "e2e/tests/state-machines.spec.ts (Chromium)",
  states: { idle: "Idle", busy: "Busy" },
  events: {
    submit_valid: "Submits a valid form",
    submit_invalid: "Submits a form the server sends back",
    submit_slow: "Submits while the server is slow",
    press_again: "Presses Enter again",
    response_arrives: "The answer arrives",
    back_after_submit: "Submits, then presses Back",
  },
  rules: [ONE_REQUEST, BUSY_IS_SHOWN, NEVER_STUCK],
  expect(from, event) {
    if (from === "idle") {
      if (event === "submit_slow") return { moves: "busy" };
      if (event === "press_again" || event === "response_arrives") {
        return { unreachable: "Only matters while a request is on its way." };
      }
      return { moves: "idle" };
    }
    if (event === "press_again") return { refused: true };
    if (event === "response_arrives") return { moves: "idle" };
    return { unreachable: "The form is busy: only pressing again or the answer can happen." };
  },
};

class SlowServer {
  held: Route[] = [];
  holding = false;
  posts = 0;

  async attach(page: Page) {
    page.on("request", (request) => {
      if (request.method() === "POST" && new URL(request.url()).pathname === FORM) this.posts++;
    });
    await page.route(`**${FORM}`, async (route) => {
      if (route.request().method() === "POST" && this.holding) {
        this.held.push(route);
        return;
      }
      await route.continue();
    });
  }

  async release() {
    this.holding = false;
    const held = this.held.splice(0);
    for (const route of held) await route.continue();
  }
}

class ButtonWatch {
  last = { busy: false, disabled: false };

  async attach(page: Page) {
    page.on("console", (message) => {
      const text = message.text();
      if (text.startsWith("BUTTON ")) this.last = JSON.parse(text.slice("BUTTON ".length));
    });
    await page.addInitScript((label) => {
      const report = () => {
        const button = [...document.querySelectorAll("button")].find((element) =>
          element.textContent?.includes(label),
        );
        const state = {
          busy: !!button?.classList.contains("a-button--is-busy"),
          disabled: !!button?.disabled,
        };
        console.log(`BUTTON ${JSON.stringify(state)}`);
      };
      document.addEventListener("submit", () => setInterval(report, 50), true);
      addEventListener("pageshow", report);
    }, SUBMIT);
  }

  state(): SubmitState {
    return this.last.busy ? "busy" : "idle";
  }
}

async function submit(page: Page, email: string, valid: boolean) {
  const loaded = page.waitForEvent("load");
  if (!valid) await page.locator("form").last().evaluate((form: HTMLFormElement) => (form.noValidate = true));
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Email").press("Enter");
  await loaded;
}

async function applySubmit(page: Page, server: SlowServer, event: SubmitEvent, email: string) {
  switch (event) {
    case "submit_valid":
      return submit(page, email, true);
    case "submit_invalid":
      return submit(page, "not-an-email", false);
    case "submit_slow":
      server.holding = true;
      await page.getByLabel("Email").fill(email);
      await page.getByLabel("Email").focus();
      await page.keyboard.press("Enter");
      await expect.poll(() => server.held.length).toBe(1);
      return;
    case "press_again":
      await page.keyboard.press("Enter");
      await letTimePass(300);
      return;
    case "response_arrives": {
      const loaded = page.waitForEvent("load");
      await server.release();
      await loaded;
      return;
    }
    case "back_after_submit":
      await submit(page, email, true);
      await page.goBack();
      await page.waitForLoadState("load");
      await expect(page.getByRole("button", { name: SUBMIT })).toBeVisible();
      return;
  }
}

test("the form submit state machine", async ({ page }) => {
  const server = new SlowServer();
  await server.attach(page);
  const watch = new ButtonWatch();
  await watch.attach(page);
  const cells: Cell<SubmitState, SubmitEvent>[] = [];
  let count = 0;
  for (const { from, event, expected } of eachCell(formSubmit)) {
    if ("unreachable" in expected) {
      cells.push({ from, event, actual: null, accepted: false, broken: [] });
      continue;
    }
    const email = `submit-${count++}@example.test`;
    await page.goto(FORM);
    if (from === "busy") await applySubmit(page, server, "submit_slow", email);
    await expect.poll(() => watch.state()).toBe(from);
    const postsBefore = server.posts;
    await applySubmit(page, server, event, email);
    const actual = await settledState(page, async () => watch.state(), expected);
    const button = watch.last;
    const broken: string[] = [];
    const sent = server.posts - postsBefore;
    if (sent > (event === "press_again" ? 0 : 1)) broken.push(ONE_REQUEST);
    const { disabled } = button;
    if (actual === "busy" && !disabled) broken.push(BUSY_IS_SHOWN);
    const settles = event === "response_arrives" || event === "back_after_submit";
    if (settles && (actual !== "idle" || disabled)) broken.push(NEVER_STUCK);
    cells.push({ from, event, actual, accepted: true, broken });
    if (server.held.length > 0) {
      const loaded = page.waitForEvent("load");
      await server.release();
      await loaded;
    }
  }
  expect(writeResults(formSubmit, cells)).toEqual([]);
});

type Theme = "dark" | "light" | "system";
type ThemeEvent =
  | "pick_light"
  | "pick_dark"
  | "pick_system"
  | "post_light"
  | "bad_cookie"
  | "clear_cookie"
  | "back_after_pick";

const SERVER_AGREES = "After a reload the server renders the same theme, so it never flashes.";
const ONE_PRESSED = "Exactly the shown theme's button is pressed in the switcher.";
const COLOR_SCHEME = "The page's color-scheme matches the theme.";
const SCHEMES: Record<Theme, string> = { dark: "dark", light: "light", system: "light dark" };

const theme: Machine<Theme, ThemeEvent> = {
  name: "Theme",
  summary:
    "The color theme a browser shows: picked in the switcher (with or without JavaScript) and kept in a cookie.",
  testedBy: "e2e/tests/state-machines.spec.ts (Chromium)",
  states: { dark: "Dark (default)", light: "Light", system: "System" },
  events: {
    pick_light: "Picks Light",
    pick_dark: "Picks Dark",
    pick_system: "Picks System",
    post_light: "Picks Light without JavaScript",
    bad_cookie: "Cookie holds an unknown theme",
    clear_cookie: "Cookies are cleared",
    back_after_pick: "Picks Light on another page, then presses Back",
  },
  rules: [SERVER_AGREES, ONE_PRESSED, COLOR_SCHEME],
  expect(_from, event) {
    switch (event) {
      case "pick_dark":
      case "bad_cookie":
      case "clear_cookie":
        return { moves: "dark" };
      case "pick_system":
        return { moves: "system" };
      default:
        return { moves: "light" };
    }
  },
};

async function shownTheme(page: Page): Promise<Theme> {
  return (await page.locator("html").getAttribute("data-theme")) as Theme;
}

function switcher(page: Page) {
  return page.getByRole("group", { name: "Color theme" }).first();
}

async function pick(page: Page, label: string) {
  await switcher(page).getByRole("button", { name: label }).click();
}

async function setThemeCookie(page: Page, value: string | null) {
  await page.context().clearCookies();
  if (value) {
    await page.context().addCookies([{ name: "theme", value, url: new URL(page.url()).origin }]);
  }
}

async function applyTheme(page: Page, event: ThemeEvent) {
  switch (event) {
    case "pick_light":
      return pick(page, "Light");
    case "pick_dark":
      return pick(page, "Dark");
    case "pick_system":
      return pick(page, "System");
    case "post_light": {
      const loaded = page.waitForEvent("load");
      await page.evaluate(() => {
        const form = document.createElement("form");
        form.method = "post";
        form.action = "/theme";
        for (const [name, value] of [["theme", "light"], ["return_to", "/"]]) {
          const input = document.createElement("input");
          input.type = "hidden";
          input.name = name;
          input.value = value;
          form.append(input);
        }
        document.body.append(form);
        form.submit();
      });
      await loaded;
      return;
    }
    case "bad_cookie":
      await setThemeCookie(page, "purple");
      await page.reload();
      return;
    case "clear_cookie":
      await setThemeCookie(page, null);
      await page.reload();
      return;
    case "back_after_pick":
      await page.goto("/about");
      await pick(page, "Light");
      await page.goBack();
      await page.waitForLoadState("load");
      return;
  }
}

async function themeRules(page: Page, shown: Theme): Promise<string[]> {
  const broken: string[] = [];
  const html = await (await page.request.get(new URL(page.url()).pathname)).text();
  if (!html.includes(`data-theme="${shown}"`)) broken.push(SERVER_AGREES);
  const pressed = await switcher(page).locator('button[aria-pressed="true"]').all();
  const values = await Promise.all(pressed.map((button) => button.getAttribute("value")));
  if (values.length !== 1 || values[0] !== shown) broken.push(ONE_PRESSED);
  const scheme = await page.locator('meta[name="color-scheme"]').getAttribute("content");
  if (scheme !== SCHEMES[shown]) broken.push(COLOR_SCHEME);
  return broken;
}

test("the theme state machine", async ({ page }) => {
  const cells: Cell<Theme, ThemeEvent>[] = [];
  for (const { from, event } of eachCell(theme)) {
    await page.goto("/");
    await setThemeCookie(page, from === "dark" ? null : from);
    await page.reload();
    expect(await shownTheme(page)).toBe(from);
    await applyTheme(page, event);
    const actual = await shownTheme(page);
    cells.push({ from, event, actual, accepted: true, broken: await themeRules(page, actual) });
  }
  expect(writeResults(theme, cells)).toEqual([]);
});

type ToastState = "hidden" | "open";
type ToastEvent = "flash_arrives" | "click" | "time_runs_out" | "reload";

const AT_MOST_ONE = "At most one toast is open on a page.";
const ANNOUNCED = "An open toast sits in a live region, so screen readers announce it.";
const HIDDEN_IS_GONE = "A closed toast can't be seen or read by screen readers.";

const toast: Machine<ToastState, ToastEvent> = {
  name: "Toast",
  summary:
    "The toast a page shows for a flash message (saving notification settings): open on arrival, closed by a click or after a few seconds.",
  testedBy: "e2e/tests/state-machines.spec.ts (Chromium)",
  states: { hidden: "Closed", open: "Open" },
  events: {
    flash_arrives: "A page arrives with a flash",
    click: "Clicks the toast",
    time_runs_out: "Waits for it to time out",
    reload: "Reloads the page",
  },
  rules: [AT_MOST_ONE, ANNOUNCED, HIDDEN_IS_GONE],
  expect(from, event) {
    if (event === "flash_arrives") return { moves: "open" };
    if (from === "hidden") {
      return event === "click" ? { unreachable: "There's no toast to click." } : { refused: true };
    }
    return { moves: "hidden" };
  },
};

const TOAST_PAGE = "/account/settings/notifications";

async function showSavedToast(page: Page) {
  await page.goto(TOAST_PAGE);
  const loaded = page.waitForEvent("load");
  await page
    .locator("form")
    .filter({ has: page.getByRole("switch", { name: "New sign-in alerts" }) })
    .evaluate((form: HTMLFormElement) => form.submit());
  await loaded;
}

async function toastState(page: Page): Promise<ToastState> {
  return (await page.locator(".a-toaster--is-open").count()) > 0 ? "open" : "hidden";
}

test.describe("toasts that time out", () => {
  test.use({ holdToasts: false });

  test("the toast state machine", async ({ page }, testInfo) => {
    await createAccount(page, testInfo, "Toast Tester");
    const cells: Cell<ToastState, ToastEvent>[] = [];
    for (const { from, event, expected } of eachCell(toast)) {
      if ("unreachable" in expected) {
        cells.push({ from, event, actual: null, accepted: false, broken: [] });
        continue;
      }
      if (from === "open") await showSavedToast(page);
      else await page.goto(TOAST_PAGE);
      expect(await toastState(page)).toBe(from);
      switch (event) {
        case "flash_arrives":
          await showSavedToast(page);
          break;
        case "click":
          await page.locator(".a-toaster--is-open").click();
          break;
        case "time_runs_out":
          await letTimePass(6_000);
          break;
        case "reload":
          await page.reload();
          break;
      }
      const actual = await settledState(page, () => toastState(page), expected);
      const broken: string[] = [];
      const open = page.locator(".a-toaster--is-open");
      if ((await open.count()) > 1) broken.push(AT_MOST_ONE);
      if (actual === "open") {
        const live = await open.first().evaluate(
          (element) => !!element.closest('[role="status"], [role="alert"], [aria-live]'),
        );
        if (!live) broken.push(ANNOUNCED);
      }
      const closed = page.locator(".a-toaster:not(.a-toaster--is-open) .a-notice");
      const closedAreGone = async () => {
        for (const element of await closed.all()) {
          if (await element.isVisible()) return false;
        }
        return true;
      };
      if (!(await holdsWithin(closedAreGone))) broken.push(HIDDEN_IS_GONE);
      cells.push({ from, event, actual, accepted: true, broken });
    }
    expect(writeResults(toast, cells)).toEqual([]);
  });
});

type NoticeState = "shown" | "dismissing" | "dismissed";
type NoticeEvent = "click" | "keyboard" | "fade_ends" | "reload";

const DISMISSIBLE = "Info: This is a dismissible notice.";
const PLAIN = "Info: This is a notice.";
const GONE_TAKES_NO_SPACE = "A dismissed notice takes no space and can't be reached.";
const PLAIN_NOTICES_STAY = "A plain notice never reacts to clicks.";
const SLOW_FADE = ".a-notice--is-dismissing { transition-duration: 2s !important; }";

const notice: Machine<NoticeState, NoticeEvent> = {
  name: "Notice",
  summary:
    "A dismissible notice: shown, fading out after it's dismissed, then gone. Dismissal isn't remembered.",
  testedBy: "e2e/tests/state-machines.spec.ts (Chromium)",
  states: { shown: "Shown", dismissing: "Fading out", dismissed: "Gone" },
  events: {
    click: "Clicks it",
    keyboard: "Dismisses it from the keyboard",
    fade_ends: "The fade-out finishes",
    reload: "Reloads the page",
  },
  rules: [GONE_TAKES_NO_SPACE, PLAIN_NOTICES_STAY],
  expect(from, event) {
    if (event === "reload") return from === "shown" ? { refused: true } : { moves: "shown" };
    if (from === "shown") return event === "fade_ends" ? { refused: true } : { moves: "dismissing" };
    if (from === "dismissing") return event === "fade_ends" ? { moves: "dismissed" } : { refused: true };
    return event === "fade_ends" ? { refused: true } : { unreachable: "The notice is gone." };
  },
};

function dismissible(page: Page) {
  return page.locator(".a-notice--is-dismissible");
}

async function noticeState(page: Page): Promise<NoticeState> {
  const classes = (await dismissible(page).getAttribute("class")) ?? "";
  if (classes.includes("a-notice--is-dismissed")) return "dismissed";
  if (classes.includes("a-notice--is-dismissing")) return "dismissing";
  return "shown";
}

async function waitForFadeToEnd(page: Page, from: NoticeState) {
  if (from !== "dismissing") return letTimePass(2_500);
  await expect
    .poll(() => noticeState(page), { timeout: 10_000 })
    .not.toBe("dismissing")
    .catch(() => undefined);
}

async function openStyleguide(page: Page) {
  await page.goto("/styleguide");
  await addStyles(page, SLOW_FADE);
  await expect(page.getByText(DISMISSIBLE)).toBeVisible();
}

async function dismissFromKeyboard(page: Page) {
  const target = page.getByText(DISMISSIBLE);
  for (let step = 0; step < 200; step++) {
    await page.keyboard.press("Tab");
    const inside = await target.evaluate((element) => element.contains(document.activeElement));
    if (inside) {
      await page.keyboard.press("Enter");
      return;
    }
  }
}

test("the notice state machine", async ({ page }) => {
  const cells: Cell<NoticeState, NoticeEvent>[] = [];
  for (const { from, event, expected } of eachCell(notice)) {
    if ("unreachable" in expected) {
      cells.push({ from, event, actual: null, accepted: false, broken: [] });
      continue;
    }
    await openStyleguide(page);
    if (from !== "shown") await page.getByText(DISMISSIBLE).click();
    await expect.poll(() => noticeState(page)).toBe(from);
    switch (event) {
      case "click":
        await page.getByText(DISMISSIBLE).click({ force: true });
        break;
      case "keyboard":
        await dismissFromKeyboard(page);
        break;
      case "fade_ends":
        await waitForFadeToEnd(page, from);
        break;
      case "reload":
        await page.reload();
        await addStyles(page, SLOW_FADE);
        break;
    }
    const actual = await settledState(page, () => noticeState(page), expected);
    const broken: string[] = [];
    if (actual === "dismissed" && (await page.getByText(DISMISSIBLE).isVisible())) {
      broken.push(GONE_TAKES_NO_SPACE);
    }
    const plain = page.getByText(PLAIN, { exact: true });
    await plain.click();
    if (!(await plain.isVisible())) broken.push(PLAIN_NOTICES_STAY);
    cells.push({ from, event, actual, accepted: true, broken });
  }
  expect(writeResults(notice, cells)).toEqual([]);
});

type Stage = "idle" | "confirming" | "confirmed" | "waiting" | "dismissed";
type StageEvent = "script_runs" | "stripe_confirms" | "thirty_seconds_pass" | "escape";

const CONFIRM_MODAL = "payment-confirmation";
const CONFIRM_HEADING = "payment-confirmation-heading";
const CONFIRMING = "Confirming your payment…";
const WAITING_TEXT = "Payment received";
const CONFIRMED_PREFIX = "You're on ";
const MINIMUM_MS = 2_000;
const MAXIMUM_MS = 30_000;
const ARRIVAL_SETTLES_MS = 500;
const PAGE_SCRIPT = /\/_topcoat\/assets\/topcoat-[^/]*\.js$/;

const OPEN_WHILE_CONFIRMING = "While confirming, the modal is open and says so.";
const TWO_SECOND_MINIMUM = "Confirmed never shows before Confirming has been up for 2 seconds.";
const LATE_ARRIVAL_TOASTS =
  'Stripe confirming after Still waiting or a close shows the "You\'re on Pro" toast instead.';
const ONCE_PER_RETURN = "A paid return opens the modal once: reloading the Plan page shows none.";

const paymentConfirmation: Machine<Stage, StageEvent> = {
  name: "Payment confirmation modal",
  summary:
    "The modal the Plan page opens after a paid return from Checkout, driven by the Stripe stub and Playwright's clock: Confirming until Stripe's confirmation arrives (2 s at least), Still waiting after 30 s, or closed early.",
  testedBy: "e2e/tests/state-machines.spec.ts (Chromium)",
  states: {
    idle: "Not open yet",
    confirming: "Confirming",
    confirmed: "Confirmed",
    waiting: "Still waiting",
    dismissed: "Closed while confirming",
  },
  terminal: ["confirmed", "waiting", "dismissed"],
  events: {
    script_runs: "The page's script starts",
    stripe_confirms: "Stripe confirms, then 2 s pass",
    thirty_seconds_pass: "30 seconds pass",
    escape: "Presses Escape",
  },
  rules: [OPEN_WHILE_CONFIRMING, TWO_SECOND_MINIMUM, LATE_ARRIVAL_TOASTS, ONCE_PER_RETURN],
  expect(from, event) {
    if (event === "script_runs") {
      return from === "idle" ? { moves: "confirming" } : { unreachable: "The page's script starts once." };
    }
    if (from === "idle") {
      return event === "escape" ? { unreachable: "The modal isn't open yet." } : { refused: true };
    }
    if (from === "confirming") {
      if (event === "stripe_confirms") return { moves: "confirmed" };
      return { moves: event === "escape" ? "dismissed" : "waiting" };
    }
    if (from === "confirmed" && event === "stripe_confirms") {
      return { unreachable: "Stripe has already confirmed." };
    }
    if (from === "dismissed" && event === "escape") return { unreachable: "The modal is closed." };
    return { refused: true };
  },
};

class HeldScript {
  held: Route[] = [];
  holding = false;

  async attach(page: Page) {
    await page.route(PAGE_SCRIPT, async (route) => {
      if (this.holding) {
        this.held.push(route);
        return;
      }
      await route.continue();
    });
  }

  async release() {
    this.holding = false;
    for (const route of this.held.splice(0)) await route.continue();
  }
}

async function shownStage(page: Page): Promise<Stage> {
  return page.evaluate(
    ([modalId, headingId, confirming, waiting, confirmed]) => {
      const dialog = document.getElementById(modalId);
      if (!dialog) throw new Error("The Plan page has no confirmation modal");
      const heading = document.getElementById(headingId)?.textContent?.trim() ?? "";
      if (heading === confirming) return "confirming";
      if (heading === waiting) return "waiting";
      if (heading.startsWith(confirmed)) return "confirmed";
      const opener = dialog.previousElementSibling as HTMLElement | null;
      if (!opener?.classList.contains("p-billing__signal")) {
        throw new Error("The modal's opener span isn't just before it");
      }
      return opener.hidden ? "dismissed" : "idle";
    },
    [CONFIRM_MODAL, CONFIRM_HEADING, CONFIRMING, WAITING_TEXT, CONFIRMED_PREFIX] as const,
  );
}

function proToast(page: Page) {
  return page.getByRole("status").filter({ hasText: /You're on Pro(?!!)/ });
}

async function arrivalShown(page: Page) {
  await expect(page.locator("#your-plan").getByText(/^Status:\s*Active$/)).toBeVisible({ timeout: 15_000 });
}

async function returnPaid(page: Page, script: HeldScript, from: Stage) {
  await page.goto("/pricing?billing=monthly");
  await page.locator("main").getByRole("button", { name: "Choose Pro" }).first().click();
  await expect(page).toHaveURL((url) => url.href.startsWith(stripeStubUrl()));
  const now = await page.evaluate(() => Date.now());
  await page.clock.pauseAt(now + 1_000);
  script.holding = from === "idle";
  await page.getByRole("button", { name: "Pay", exact: true }).click();
  await expect(page).toHaveURL(/\/account\/billing\/plan$/);
  await expect(page.locator(`#${CONFIRM_MODAL}`)).toBeAttached();
}

async function applyStage(page: Page, script: HeldScript, event: StageEvent, from: Stage, email: string) {
  const broken: string[] = [];
  switch (event) {
    case "script_runs":
      await script.release();
      break;
    case "stripe_confirms":
      await stripe.send(email, "checkout_completed");
      if (from === "idle") break;
      await arrivalShown(page);
      await letTimePass(ARRIVAL_SETTLES_MS);
      if (from === "confirming" && (await shownStage(page)) === "confirmed") broken.push(TWO_SECOND_MINIMUM);
      await page.clock.runFor(MINIMUM_MS);
      if (from === "waiting" || from === "dismissed") {
        if (!(await holdsWithin(() => isShown(proToast(page))))) broken.push(LATE_ARRIVAL_TOASTS);
      }
      break;
    case "thirty_seconds_pass":
      await page.clock.runFor(MINIMUM_MS);
      await page.clock.runFor(MAXIMUM_MS - MINIMUM_MS);
      break;
    case "escape":
      await page.keyboard.press("Escape");
      break;
  }
  return broken;
}

async function reachStage(page: Page, script: HeldScript, from: Stage, email: string) {
  if (from === "idle") return;
  await expect.poll(() => shownStage(page)).toBe("confirming");
  if (from === "confirmed") await applyStage(page, script, "stripe_confirms", "confirming", email);
  if (from === "waiting") await applyStage(page, script, "thirty_seconds_pass", "confirming", email);
  if (from === "dismissed") await applyStage(page, script, "escape", "confirming", email);
}

async function shownOnce(page: Page, script: HeldScript): Promise<boolean> {
  await script.release();
  await page.reload();
  await expect(page.locator("#your-plan")).toBeVisible();
  return (await page.locator(`#${CONFIRM_MODAL}`).count()) === 0;
}

test("the payment confirmation modal state machine", async ({ page }, testInfo) => {
  test.setTimeout(400_000);
  const script = new HeldScript();
  await script.attach(page);
  await page.clock.install();
  const cells: Cell<Stage, StageEvent>[] = [];
  for (const { from, event, expected } of eachCell(paymentConfirmation)) {
    if ("unreachable" in expected) {
      cells.push({ from, event, actual: null, accepted: false, broken: [] });
      continue;
    }
    await page.clock.resume();
    await page.context().clearCookies();
    const email = await createAccount(page, testInfo, `Modal ${from} ${event}`);
    await returnPaid(page, script, from);
    await reachStage(page, script, from, email);
    await expect.poll(() => shownStage(page)).toBe(from);
    const broken = await applyStage(page, script, event, from, email);
    const actual = await settledState(page, () => shownStage(page), expected);
    if (actual === "confirming" && !(await page.getByRole("dialog", { name: CONFIRMING }).isVisible())) {
      broken.push(OPEN_WHILE_CONFIRMING);
    }
    if (!(await shownOnce(page, script))) broken.push(ONCE_PER_RETURN);
    cells.push({ from, event, actual, accepted: true, broken });
  }
  expect(writeResults(paymentConfirmation, cells)).toEqual([]);
});

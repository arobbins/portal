---
paths:
  - "e2e/**"
  - "scripts/e2e_waits.py"
  - "scripts/e2e_waits_test.py"
---

# Waiting in Playwright tests (no flakes)

The nightly run (three browsers on slow CI runners, `failOnFlakyTests`)
fails on any test that passes only on a retry, so wait for an outcome,
never for time.

- After an action that changes the page (a form submit, Sign out, a dialog
  that redirects, approving an app), assert its result (`toHaveURL`, a
  heading or text) before the next step that depends on it.
  `scripts/e2e_waits.py` (in `check_conventions.py`) fails a `goto`,
  `reload` or a helper that starts with one right after a click, press,
  check or select with no `expect`/`waitFor` in between.
- Form helpers wait for their page to load: `register`, `setPassword` and
  `logIn` submit with `submitForm(field)` (`support/navigation.ts`; presses
  Enter again only if no request went out, so it never submits twice); use
  it for any other plain form. Popover menus: `chooseFromMenu(page, menu,
  item)` (reopens one that light-dismissed, then presses Enter on the item,
  so no pointer can miss and close it). `logOut`, `skipPasskeyPrompt`,
  `closeTokenDialog` and `loopback.nextCallback(page)` wait too.
- Every page's `goto`/`reload` first lets a main-frame navigation already in
  flight arrive (`guardBrowser`/`guardContext` in `support/test.ts`, so
  pages from `browser.newContext()` too). It can't see a navigation the page
  hasn't started yet (a script redirect after a procedure), so asserting
  results still matters.
- No `waitForTimeout` or awaited `setTimeout` promise (a timer raced
  against other work as a cap is fine): poll the outcome
  (`expect.poll`, `toHaveURL`, `waitForResponse`). To show nothing changes
  for a while (a toast stays open 10 s, no email is sent), call
  `letTimePass(ms)` (`support/time.ts`), the only allowed sleep.
- Browser state machines read their result with `settledState(page, read,
  expected)` (polls for the declared state; a refused event gets a moment to
  misbehave) and check invariants with `holdsWithin(check)`
  (`support/state-machines.ts`).
- A request the page started while it is being left fails, and the runtime
  logs `[topcoat]` plus the error (WebKit: `TypeError: Load failed`; Firefox
  shows `JSHandle@object` and the fixture reads the error, or counts it as
  one if the page left before it could);
  `support/test.ts` ignores only failed requests while the page is
  navigating away (`isLeaving`).
- Find flakes with `npm run stress` (`stress.config.ts`: WebKit, each test 3
  times, 3 workers per core, 180 s tests, 30 s expects, server log shown). It
  overloads the machine like a slow CI runner, so races fail instead of
  timing out; a plain `--repeat-each` on a fast Mac finds nothing. Chromium
  at 3 per core exhausts the debug server's pool (500s, "pool timed out"),
  which CI never does: stress it with `E2E_WORKERS=100%`. Many WebKit
  failures that all started in the first seconds, stuck at "visible, enabled
  and stable", are macOS WebKit freezing while 48 browsers launch: rerun. Read the failing test's
  `trace.zip`, fix the cause, and teach `e2e_waits.py` the pattern if a
  script can see it.

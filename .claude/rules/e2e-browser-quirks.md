---
paths:
  - "e2e/**"
---

# Browser quirks in Playwright tests

Work around these in the test, never by weakening what it checks.

- Submit forms with `press("Enter")` on the last field you typed in, never a
  click on the submit button: Firefox under Playwright sometimes drops the
  first click after typing (on any page, not just modals), so the form is
  never posted. Shared helpers in `flows.ts` already do this.
- A tab opened from a link (modifier-click) is slow in Firefox under load:
  it can take 15–60 s to come up (fresh content process per tab). Give that
  test `test.slow(browserName === "firefox")`; never retry the click, which
  opens more slow tabs and makes it worse.
- A new tab may start with JavaScript on even when the context turned it off
  (Chromium, rarely): assert either form of the control (the no-JS link or the
  JS switch), with `.or(…).first()`.
- Popovers and menus must not move while opening (fade, don't slide): a
  moving target makes Playwright press outside it, which light-dismisses it.
- WebKit swaps processes on a cross-site navigation (`localhost` →
  `127.0.0.1`, an OAuth redirect to a loopback client), and a `goto` that
  starts mid-swap fails with "Cannot find web frame for the frame id" (seen
  after a same-site form submit too). The `goto` guard waits for a navigation
  already in flight (`e2e-waits.md`); after a cross-site redirect also wait
  with `page.waitForURL`, as `loopback.nextCallback(page)` does.
- Layout checks measure `document.body`, never `innerWidth`/`clientWidth`:
  CI's scrollbars plus `scrollbar-gutter: stable` make those 15px wider.
- A WebKit screenshot (the failure screenshot too) adds `<style>body {}</style>`
  to the page, which our CSP refuses ("Refused to apply a stylesheet…").
  `support/test.ts` ignores that message only once the test has already
  failed; it is never the cause of the failure.

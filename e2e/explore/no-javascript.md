# No JavaScript

**Persona:** someone whose browser runs no JavaScript: a privacy extension,
a locked-down work laptop, or a page that loaded before its scripts did.
Patient, but gives up when a page dead-ends.

**Browser:** use only the `playwright-no-js` tools (JavaScript is off
there). The ordinary `playwright` tools have JavaScript on; use them only to
check how a page behaves with it, never as a way round a dead end.

**Goal:** every form and button on the site should still work without
JavaScript, ending on a normal page with a clear message: never a raw error,
a blank page, a button that does nothing or a lost entry. Find the ones that
don't.

**Budget:** about 20 minutes, then report.

**Ideas to try** (follow what looks promising):

- Register, confirm the email, set a password, answer the passkey prompt.
- Every card on the account pages: edit profile, change email, change
  password, newsletters and notifications, API tokens (create, revoke),
  devices (sign one out), connected apps, export my data, delete account.
- Each form once with a mistake (wrong password, empty field, too-long
  value): does it come back with the message and keep what you typed?
- Dialogs and menus: do they open, and does the page explain what to do
  when they can't?
- Sign in, sign out, password reset from the email, choosing a plan.

**Already known (don't file again):** Change email fails with a raw 400
(`fbk_WazUPenJzoJAX2bogUzQ`).

**Specs to read first:** `export-my-data.md`, `newsletters.md`,
`choose-a-plan.md`.

---
status: approved
capability: Terms and privacy
---

# Terms and privacy

## Goal
The app publishes its Terms and Privacy policy, records which version each account
agreed to when it signed up, and tells signed-in people when the terms change, without
ever locking them out. The text ships as clearly marked starter text that the app's
owner replaces before launch.

## Behaviour
- R1 Public pages `/terms` (heading "Terms") and `/privacy` (heading "Privacy policy")
  show their text from files in the repository and "Last updated November 29, 2026"
  (the current version's date, written out). The starter text begins "Replace before launch:". Both are linked as
  "Terms" and "Privacy" in the footer of every page, signed in or out, and work without
  JavaScript.
- R2 There is one current terms version, a date (today 2026-11-29), covering both pages.
  Changing it is a code change.
- R3 The Register page says, near the Register button: "By registering, you agree to
  the Terms and Privacy policy." with "Terms" linking to `/terms` and "Privacy policy" to
  `/privacy`. No checkbox.
- R4 When a registration creates an account, the account records **agreed** to the
  version that was current when the form was submitted, and when; recent activity shows
  "Agreed to the Terms (version 2026-11-29)". Registering again for an existing address
  changes nothing (server-tested).
- R5 A signed-in person whose account has no record for the current version (it agreed
  to or was shown an older one, or none, which includes every account created before
  this ships) sees a toast on every account page (every page under `/account`, inside
  the account shell; not Pricing, Home, the docs or the approval screen): "We've updated
  our Terms and Privacy policy." with a **Read the Terms** link (to `/terms`) and a **Dismiss** button.
  Unlike other toasts it stays open until one of its two buttons is used (no auto-hide,
  and clicking elsewhere on it doesn't close it). When the page already shows another
  toast (a confirmation after a redirect), that toast shows instead and the Terms toast
  waits for the next account page without one.
- R6 Opening `/terms` or `/privacy` while signed in, or pressing Dismiss, records
  **notified** of the current version and when, and the toast no longer shows; recent
  activity shows "Shown the updated Terms (version 2026-11-29)". Nothing is recorded
  when the account already has a record for the current version. Dismiss works without
  JavaScript (a POST that returns to the same page).
- R7 The toast never blocks anything: every page, form, API token and connected app
  works whether or not it was dismissed.
- R8 The admin user page shows "Terms: agreed to 2026-11-29 on <date>", "Terms:
  shown 2026-11-29 on <date>" or "Terms: no record", read-only.
- R9 The data export includes `terms.csv`, one row per record, with the columns
  `version`, `kind` (`agreed` or `shown`) and `recorded_at` (UTC).
- R10 Support command `webserver admin clear-terms <email>` deletes an account's terms
  records, so it sees the toast again (for support cases and tests; prints what it
  removed; an unknown email prints "No account for <email>").

## Placement
- `/terms`, `/privacy` and footer links (R1); Register page sentence (R3); persistent toast on
  every account page (R5, R6); admin user page (R8); data export (R9). Fixed text the
  scenarios rely on: the headings, "Last updated", "Replace before launch:", the footer
  link names, the R3 sentence, the toast text and buttons, the R4/R6 activity entries,
  the R8 lines.

## Security and abuse
- The records are evidence of what each person was shown, so only the app writes them
  (no API or form can set a version or "agreed"); "notified" is never presented as
  "agreed". Dismiss is a plain POST with the usual origin check. Nothing beyond the
  CLAUDE.md invariants otherwise.

## Not in this version
Separate Terms and Privacy versions, forcing acceptance, a cookie banner (only
essential cookies are set), translations, an API or MCP view of the records.

## Open questions
- The toast uses the info tone and the existing toaster's position. Unless changed.

## Scenarios
- S1 Given anyone, when they open `/terms` and `/privacy`, then they see the headings,
  "Last updated", "Replace before launch:", and the footer links reach both pages
  (covers R1, R2).
- S2 Given a visitor on Register, then the R3 sentence is shown with both links; after
  registering and setting a password, recent activity shows "Agreed to the Terms
  (version 2026-11-29)", no toast is shown, and the admin user page shows "Terms:
  agreed to 2026-11-29 on …" (covers R3, R4, R5, R8).
- S3 Given an account whose records were cleared with R10, when it signs in, then every account page shows the
  toast; pressing Dismiss removes it, it stays gone after a reload, and the newest
  activity entry is "Shown the updated Terms (version 2026-11-29)" (its earlier "Agreed"
  entry stays: R10 removes records, never activity) (covers R5, R6).
- S4 Given an account with no record, when it opens Read the Terms, then the toast is
  gone on the next page (covers R6).
- S5 Given an account with the toast showing, then its account pages, forms and an API
  token call all work without dismissing (covers R7).
- S6 Given JavaScript is off, when the person presses Dismiss on Devices
  (`/account/settings/devices`), then they're back on Devices without the toast
  (covers R6).
- S7 Given an account that agreed, when it downloads its data export, then `terms.csv`
  has a row `2026-11-29`, `agreed` and its time (covers R9).
- S8 Given an account with no record, when it opens `/pricing` and `/`, then no toast is
  shown; on `/account` the toast is still open after 10 seconds and after clicking its
  text (covers R5).
- S9 Given an account with no record, when it saves a change that shows a confirmation
  toast after a redirect (its time zone without JavaScript: "Time zone saved."), then that confirmation shows and the Terms
  toast doesn't; on the next account page the Terms toast shows (covers R5).
- Server-tested: `clear-terms` output (R10), re-registering an existing address (R4), nothing recorded twice (R6).

## Changes
- 2026-11-29: S5 finds the token in the API tokens card (its name also shows in the
  confirmation).
- 2026-11-29: approved the persistent toast.
- 2026-11-29: the update notice is a persistent toast on account pages only, and
  yields to other toasts (was a banner on every signed-in page).
- 2026-11-29: approved the scenario amendments.
- 2026-11-29: S3 checks the newest activity entry; S6 uses Devices (`/account/settings`
  redirects); export-my-data lists `terms.csv`.
- 2026-11-29: approved.
- 2026-11-29: drafted; R10 and the R9 file added after the scenario writer's report.

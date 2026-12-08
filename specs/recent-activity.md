---
status: approved
capability: Recent activity
---

# Recent activity

## Goal

A signed-in user sees what happened to their account lately (sign-ins and
changes, by whom and from where), so they can spot something they didn't do.
Admins see the same list for a user, and the data export includes all of it.

## Behaviour

- R1. Account › Settings › "Devices and activity" (`/account/settings/devices`)
  has a "Recent activity" card (`#activity`) listing the latest 20 account
  events, newest first.
- R2. Each entry has a short neutral summary (never "your", since admins read
  the same words), for example "Password changed", "Signed in with a passkey",
  "Passkey “iCloud Keychain” added", "Subscribed to General newsletter",
  "Name changed", "Sign-in alerts turned off", "Time zone changed to
  Europe/Paris". Every kind of event has a summary.
- R3. Under the summary: the time in the user's time zone, the device for
  sign-ins, and the IP address, joined with " · ". A change not made in the
  browser is tagged with who made it: "From an emailed link", "API token",
  "By <app>", "By an admin" or "By the server".
- R4. The admin user page has a "Recent activity" card with the same latest 20
  entries in the same wording.
- R5. The data export's `activity.csv` has every event, with the same summary
  in its "what" column.
- R6. A profile change names the fields that changed, never their values:
  "Name changed"; several are joined ("Name and photo changed"). An event
  that names no field, or a field without a label, says "Profile updated".
- R7. Turning sign-in alerts on or off says "Sign-in alerts turned on" or
  "Sign-in alerts turned off", whether it was done in Settings or from an
  emailed link. An event that doesn't record which says "Notification
  settings changed".
- R8. A time zone change names the new zone as stored: "Time zone changed to
  Europe/Paris". An event without it says "Time zone changed".
- R9. The summaries in R6–R8 are built only from what the event already
  records; nothing new is stored, and old or new values (like the name
  itself) never appear.
- R10. Each app on the Developer tab's Connected apps card has a **View
  activity** link to Devices and activity narrowed to that connection
  (`?app=app_…#activity`): the latest 20 events it made, plus connecting and
  disconnecting it, under "What <app> did with your account, newest first."
  and a **Show all activity** link. Events an app makes store its public id
  (`detail.connection`). An `app` value that isn't one of the account's live
  connections shows the whole list.

## Placement

Account › Settings › Devices and activity, "Recent activity" card; the admin
user page's "Recent activity" card; the data export; one app's activity at
`/account/settings/devices?app=app_…`. Viewing is browser only (`ViewActivity`), so no
API or MCP tool.

## Security and abuse

- Details hold public ids and names, never secrets.
- A user sees only their own events; admins see any user's.
- Otherwise nothing beyond the CLAUDE.md invariants.

## Not in this version

- Paging past the latest 20 on the page (the export has everything).
- Filtering by anything but one connected app (R10), or searching.

## Open questions

None.

## Scenarios

R1–R5 are covered by the activity and settings tests (`e2e/tests/`), the
email-deliverability scenarios and the Rust tests next to the activity
actions. Server-tested: the fallbacks in R6–R8 (events with no or unknown
details) and R9. R10 is covered by `e2e/tests/connected-apps.spec.ts` ("View
activity lists only what one connected app did", and an unknown `app`) and
`activity/actions/tests.rs` (other apps, other accounts, tokens denied).

- S1. Given a signed-in user, when they change their name on Profile, then
  Recent activity on Devices and activity shows "Name changed" and no "Profile
  updated" for it. (covers R6, R2)
- S2. Given a signed-in user, when they turn sign-in alerts off in Settings and
  then on again, then Recent activity shows "Sign-in alerts turned off" and
  "Sign-in alerts turned on". (covers R7)
- S3. Given a signed-in user, when they change their time zone to
  Europe/Paris, then Recent activity shows "Time zone changed to
  Europe/Paris". (covers R8)
- S4. Given a user who changed their name, when an admin opens that user's
  admin page, then its activity shows "Name changed". (covers R4, R6)
- S5. Given a user who changed their name, when they export their data, then
  `activity.csv` has a row whose "what" is "Name changed". (covers R5, R6)

## Changes

- 2026-12-02: captured from the code and tests as they are today.
- 2026-12-02: capture approved.
- 2026-12-02: summaries say what changed (R6–R9); email-deliverability S6 and S8
  amended to match.
- 2026-12-02: change approved (R6–R9, S1–S5).
- 2026-12-08: R10, one connected app's activity, linked from Connected apps
  (user's decision after reviewing "users want their agent with your stuff");
  a contained change made directly.

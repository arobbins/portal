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

- R1. Account › Security has a "Recent activity" card listing the latest 20
  account events, newest first.
- R2. Each entry has a short neutral summary (never "your", since admins read
  the same words), for example "Password changed", "Signed in with a passkey",
  "Passkey “iCloud Keychain” added", "Subscribed to General newsletter",
  "Profile updated", "Notification settings changed", "Time zone changed".
  Every kind of event has a summary.
- R3. Under the summary: the time in the user's time zone, the device for
  sign-ins, and the IP address, joined with " · ". A change not made in the
  browser is tagged with who made it: "From an emailed link", "API token",
  "By <app>", "By an admin" or "By the server".
- R4. The admin user page shows the same latest 20 entries with the same
  wording.
- R5. The data export's `activity.csv` has every event, with the same summary
  in its "what" column.

## Placement

Account › Security, "Recent activity" card; the admin user page; the data
export. Viewing is browser only (`ViewActivity`), so no API or MCP tool.

## Security and abuse

- Details hold public ids and names, never secrets.
- A user sees only their own events; admins see any user's.
- Otherwise nothing beyond the CLAUDE.md invariants.

## Not in this version

- Paging past the latest 20 on the page (the export has everything).
- Filtering or searching the list.

## Open questions

None.

## Scenarios

Covered today by the activity and settings tests (`e2e/tests/`), the
email-deliverability scenarios and the Rust tests next to the activity
actions; this capture adds no scenarios of its own.

## Changes

- 2026-12-02: captured from the code and tests as they are today.
- 2026-12-02: capture approved.

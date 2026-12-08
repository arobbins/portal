---
status: approved
capability: API problem signals
---

# API problem signals

## Goal

The people who run the app learn where API and MCP callers get stuck without anyone
sending feedback. The app counts the errors it returns to signed-in callers, by
endpoint, problem code and field, and keeps each count with the account and the client
it came from until an admin marks the problem fixed. Admins see them in the admin area,
and the `triage-feedback` skill puts them up for a decision next to written feedback.

## Behaviour

- R1. An error is counted when the app returns it to a caller of `/api/v1` or `/mcp`
  that presented a valid token (an API token or a connected app's sign-in token), and it
  is one of:
  - a problem the endpoint documents (an API `application/problem+json` response or an
    MCP tool result with `isError: true`), such as `name_too_long` from
    `update-profile`;
  - bad input: `invalid_json` (bad JSON, unknown fields, wrong types),
    `body_too_large`, `unsupported_media_type`, MCP arguments that don't match the
    tool's `inputSchema` (code `invalid_arguments`), or an MCP tool name that doesn't
    exist (endpoint `unknown`, code `unknown_tool`; the name sent is never stored);
  - a server error (`internal_error`, on the API and on MCP).
- R2. Nothing else is counted: requests without a valid token (401, anonymous MCP calls,
  public tools), missing scope, plan feature or permission (403), rate limits (429), MCP
  protocol errors (headers, versions, unknown methods), unknown `/api` paths (404), and
  everything the browser does.
- R3. A **signal** is one endpoint, one code and one field (empty when the problem names
  no field). The endpoint is the operation id (`update-profile`); an MCP tool counts
  under its operation id, so the same mistake over the API and over MCP adds up to one
  signal. For each signal the app keeps, per account and client, how many times it
  happened and when it was first and last seen. The client is the connected app's label
  (`Claude (claude.ai)`) or the API token's public id (`tok_…`), kept as text, so it
  survives the token being revoked or the app disconnected.
- R4. Counting never changes the response the caller gets. If recording a count fails,
  the response is still the one it would have been, and the failure is logged.
- R5. Counts never expire and cleanup never removes them. A signal stays open until an
  admin marks it fixed.
- R6. The admin area has an **API problems** page at `/admin/problems`, listed in the
  admin navigation after API feedback. It shows every open signal, the most recently
  seen first, as a table captioned "Open API problems" with the columns Endpoint, Code,
  Field, Errors, Accounts, First seen and Last seen (times in the admin's time zone,
  like the other admin pages; an empty field shows "—"). Under each signal, its
  accounts are a list with one item per account and client: the email, linking to that
  user's admin page, the client and that account's count. With no open signals the
  page says "No API problems."
- R7. Each signal's row has a **Mark fixed** button. It opens a dialog with the heading
  "Mark fixed", the text "Clear <n> errors from <n> accounts for <endpoint> <code>? New
  errors start a fresh count." (singular "error" and "account" for 1), and the buttons
  "Mark fixed" and "Cancel". Confirming deletes that signal's counts, adds an admin log
  entry "Marked API problem fixed" whose row names the endpoint, code and field, and
  shows the toast "Marked fixed."; the signal is gone from the page. The same error afterwards starts a new signal with a count of 1.
- R8. When an account is deleted, its counts stay in their signals but no longer name
  the account: the page shows them as "Deleted account", without a link. Nothing else
  about the account is kept.
- R9. The data export (Export my data) includes `api_problems.csv` with the account's
  own counts: `endpoint`, `code`, `field`, `client`, `count`, `first_seen`,
  `last_seen`, one row per signal and client (export-my-data R3).
- R10. The `triage-feedback` skill lists every open signal, whatever its count, next to
  the undecided feedback rows, and records one decision per signal in
  `docs/feedback-triage.md` as `- sig <endpoint> <code> <field> · <date decided> ·
  <outcome> · <summary>` (`-` for an empty field). A signal needs a decision when it
  has no decision dated on or after its first seen, so a signal that comes back after
  Mark fixed comes up again.
- R11. A count is not an account event, and counts are never shown to API or MCP
  callers or in the account's own pages.

## Placement

- Admin area: `/admin/problems` ("API problems"), admins only, behind the admin unlock
  like every admin page.
- Counting happens on `/api/v1` and `/mcp` only. No new API endpoint or MCP tool.
- Data export: one new file in the ZIP.
- Triage: `triage-feedback` skill and `docs/feedback-triage.md`.

## Security and abuse

- Only the endpoint, code, field, account, client, counts and times are stored: never a
  request body, tool arguments, the unknown tool name, a message or a token value.
- A token holder can inflate their own counts, but every count names its account and
  client, and the number of signals is bounded (endpoints, codes and fields all come
  from the catalog, unknown tool names share one bucket), so it can't fill the table
  with arbitrary rows.
- Disabled accounts' tokens are refused (401), so they add nothing.
- The page and Mark fixed are admin-only and behind the admin unlock; Mark fixed is
  recorded in the admin log. A non-admin gets the same response as for any other admin
  page.
- Nothing beyond the CLAUDE.md invariants otherwise.

## Not in this version

- Errors from the browser, 401s, 403s and 429s.
- A fact in the status report, spike detection, alerts or emails.
- Showing people their own error counts.
- Per-request records (each error is a count, not a row of its own).

## Open questions

- Page size: every open signal is shown, unpaged (they're bounded) unless changed.
- An account's clients under a signal are listed one line per client.

## Scenarios

- S1. Given a user with an API token that can write the profile, when it sends
  `update-profile` with a 101-character name twice, then an admin sees on API problems a
  signal `update-profile` / `name_too_long` / `name` with 2 errors and 1 account, the
  user's email linking to their admin page, with the token's `tok_…` id as the client
  and a count of 2. (Other tests add to the same signal on the shared test database, so
  the signal's own Errors and Accounts are checked as at least 2 and 1.) (covers R1,
  R3, R6)
- S2. Given a user with an API token, when it sends `update-profile` a body that isn't
  valid JSON, then API problems shows `update-profile` / `invalid_json` with an empty
  field, and the user's line under it shows 1. (covers R1, R3)
- S3. Given a user with an MCP token, when it calls the `update_profile` tool with a
  name that's too long and then calls a tool that doesn't exist, then API problems shows
  the `update-profile` / `name_too_long` / `name` signal with the MCP token's id as the
  client, and an `unknown` / `unknown_tool` signal; neither the made-up tool name nor
  the name sent appears anywhere on the page. (covers R1, R3)
- S4. Given a user whose API token lacks the profile write scope, when it calls
  `update-profile`, and a request with no token calls it too, then API problems shows no
  signal for either. (covers R2)
- S5. Given an open signal with 2 errors from 1 account (`send-feedback` /
  `unknown_problem_code` / `problem_code`, which no other test produces; the three
  browsers take turns), when an admin presses Mark fixed, the dialog "Mark fixed" says
  "Clear 2 errors from 1 account for send-feedback unknown_problem_code? New errors
  start a fresh count."; Cancel leaves it, and Mark fixed shows the toast "Marked
  fixed.", removes the signal, and the admin log shows "Marked API problem fixed" with
  the endpoint and code. When the same error happens again, the signal is back with 1
  error. (covers R5, R7)
- S6. Given a signal from two accounts, when one account is deleted, then the signal's
  Errors don't drop, and it lists "Deleted account" without a link, still with that
  account's count of 2, next to the remaining account's email. (covers R8)
- S7. Given a user whose token hit `name_too_long` twice, when they export their data,
  then the ZIP has `api_problems.csv` with one row: `update-profile`, `name_too_long`,
  `name`, the token's `tok_…` id, `2`, and first and last seen times. (covers R9)
- S8. An admin finds API problems in the admin navigation right after API feedback;
  a signed-in non-admin opening `/admin/problems` gets the same response as for other
  admin pages. (covers R6)
- Server-tested (the builder writes these; a browser can't check them): R4 (a failed
  count leaves the response unchanged), `internal_error` counting on both channels and
  `body_too_large` / `unsupported_media_type` (R1), counts surviving cleanup (R5), no
  account event and nothing visible to callers (R11), the empty state "No API problems.",
  the order (most recently seen first) and the admin's time zone (R6; other tests leave
  signals on the shared test database), and a test for the triage script's rule for
  which signals need a decision (R10).

## Changes

- 2026-12-08: built. Decided during the build: errors in the `/mcp` request itself (bad
  JSON, too large, wrong content type) aren't counted, having no operation id; Mark
  fixed sits in an eighth, Actions column; a deleted account's lines are counted per
  client in Accounts, since its identity is gone; 401, 403 and 429 are left out by
  status code.
- 2026-12-08: approved with the filled-in wording.
- 2026-12-08: filled in after the scenario writer's report: accounts as a list under
  each signal, an empty field shown as "—", the Mark fixed button in the signal's row,
  the admin log row naming the signal, S5 on a signal no other test produces, and the
  empty state, order and time zone server-tested.
- 2026-12-08: drafted. Decided by the user: API and MCP only; each count keeps its
  account and client; counts stay until an admin presses Mark fixed; shown on an admin
  page and in triage (not the status report); bad input and server errors count, 403
  and 429 don't; deleting an account keeps its counts without the account; the export
  includes them; triage asks about every signal; accounts shown by email.

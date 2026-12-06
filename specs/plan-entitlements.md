---
status: approved
capability: Plan entitlements
---

# Plan entitlements

## Goal
Each plan includes a set of features, so an app built on the starter can make a feature
paid-only with one check that holds in the browser, the JSON API and MCP alike. The
first paid-only feature is connecting an AI assistant (connected apps), which becomes a
Pro feature. People can see what each plan includes before and after they pay.

## Behaviour
- R1 What each plan includes is defined in the app, keyed by the plan's key (`free`,
  `pro`, …). Today: Free includes nothing paid; Pro includes **Connected AI apps**. A
  paid plan whose key the app doesn't know gets Free's features (server-tested).
- R2 An account's features come from its current plan (choose-a-plan R1). Active,
  cancelling (until it ends) and past due subscriptions keep the paid plan's features;
  when the subscription ends the account has Free's features. A change takes effect on
  the next request, with no sign-out (server-tested for each status).
- R3 Admin accounts have every feature whatever their plan; becoming or ceasing to be an
  admin takes effect on the next request (server-tested).
- R4 A Free account (not an admin) opening the approval screen (`/oauth/authorize`)
  sees a page headed "Connected apps need Pro" with the text "Upgrade to Pro to connect
  AI assistants such as <client name> to your account.", a **See plans** link to
  `/pricing` and a **Deny** button, which returns `access_denied` to the app. Nothing is
  connected and no password is asked for. The page answers 403. A signed-out visitor is first sent to Sign in
  as today (connect-an-ai-assistant R8) and then sees this page if their account is on Free.
- R5 A connection whose account doesn't have Connected AI apps (Free today, or a
  subscription that later ended) is **paused**: it stays listed and is never deleted
  for that reason; `tools/list` still lists the tools its scopes allow; calling any tool
  that needs the account returns an `isError` result with code `upgrade_required` and
  the message "Connected apps need the Pro plan. Upgrade at <origin>/pricing."; public
  tools (`list_plans`) still work. The code and message sit where `insufficient_scope`
  puts its code and message today. Refreshing its tokens keeps working, so when the
  account gets Pro again the same connection works with no reconnect (server-tested).
- R6 The Developer tab's **Connected apps** card, for an account without the feature,
  shows "Connected apps need the Pro plan." and a **See plans** link to `/pricing`,
  above any existing connections; each of those rows carries the tag "Paused" and keeps
  its **Disconnect app** button. With no connections it shows only that notice (no "No
  apps connected."). With the feature, the card is unchanged.
- R7 The Pricing page shows, under each plan's price, "What's included" with the
  plan's features as a list (Pro: "Connected AI apps"); Free shows "Everything you need
  to get started" and no "What's included". The Plan page
  (`/account/billing/plan`) shows "What's included" for the current plan: its list, or
  on Free "Everything you need to get started".
- R8 The billing read (`GET /api/v1/billing`, MCP `get_billing`) adds `features`: the
  features the account has as an array of strings (`["connected_apps"]` on Pro and for
  admins, `[]` on Free), documented in the API docs, OpenAPI document and `/llms.txt`.
- R9 Hand-made API and MCP tokens are unaffected: they work on every plan exactly as today.

## Placement
- Approval screen (R4), Developer tab Connected apps card (R6), Pricing page and Plan and
  payment page (R7), billing API/MCP (R8). Fixed text the scenarios rely on: "Connected apps
  need Pro", the R4 sentence, "See plans", "Connected apps need the Pro plan.", "Paused",
  "What's included", "Connected AI apps", "Everything you need to get started",
  `upgrade_required`, `features`, `connected_apps`.

## Security and abuse
- The check runs in the action layer for every channel, so no path skips it; the
  approval screen's POST re-checks it (a Free account posting Allow access directly
  connects nothing and gets the R4 page, server-tested).
- No new account events: plan changes are already recorded by billing. Nothing beyond the
  CLAUDE.md invariants otherwise.

## Not in this version
Numeric limits (quotas), per-account overrides or comped plans, Stripe Entitlements,
trials, resuming the approval flow after Checkout, gating API tokens.

## Open questions
- Feature labels and keys: "Connected AI apps" / `connected_apps` unless changed.

## Scenarios
- S1 Given a Free account signed in, when it opens an MCP client's approval screen, then
  it sees "Connected apps need Pro", "See plans" links to `/pricing`, there is no
  "Allow access" button, and Deny returns `access_denied` (covers R4).
- S2 Given a Pro account, when it opens the approval screen, then it sees "Connect
  <name>" with Allow access as today (covers R2, R4).
- S3 Given a Free account with an existing connection, when it opens the Developer tab,
  then the Connected apps card shows "Connected apps need the Pro plan.", a "See plans"
  link and the connection tagged "Paused" with "Disconnect app" (covers R5, R6).
- S4 Given a Pro account with a connection, when its MCP client calls `get_profile`,
  then it succeeds; when the subscription ends and the client calls it again, then it
  gets an `isError` result with code `upgrade_required`, `list_plans` still works, and
  after subscribing again the same connection's call succeeds (covers R2, R5).
- S5 Given anyone, when they open `/pricing`, then Pro shows "What's included" with
  "Connected AI apps" and Free shows "Everything you need to get started" (covers R7).
- S6 Given a Pro account, when it opens the Plan page, then "What's included" lists
  "Connected AI apps" (covers R7).
- S7 Given a Free and a Pro account each with an API token, when each calls
  `GET /api/v1/billing`, then `features` is `[]` and `["connected_apps"]`, and both
  tokens keep working on every other endpoint (covers R8, R9).
- S8 Given an admin on Free, when it opens the approval screen, then it sees "Connect
  <name>" with Allow access (covers R3).
- Server-tested: unknown plan keys (R1), each subscription status (R2), admins (R3),
  the POST re-check, paused refresh (R5).

## Changes
- 2026-12-04: the Plan and payment page is now called Plan (wording).
- 2026-11-29: approved.
- 2026-11-29: drafted; status, message placement, empty card, Free lists and admin
  features filled in after the scenario writer's report; connect-an-ai-assistant
  scenarios amended to run on Pro.

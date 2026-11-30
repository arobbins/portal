---
paths:
  - "src/entitlement.rs"
  - "src/billing/entitlements.rs"
  - "src/billing/entitlements/**"
  - "src/billing/pages/plan_includes.rs"
  - "src/oauth/pages/upgrade_needed.rs"
---

# Plan entitlements (paid-only features)

- Spec: `specs/plan-entitlements.md` (approved; change it first).
- `Feature` (`src/entitlement.rs`: `key()` = its JSON value, `label()`
  for pricing lists, `upgrade_notice()` for the paused card and the MCP
  `upgrade_required` detail) and `Features`, a small set. What each plan
  includes is `PLAN_FEATURES` in `billing/entitlements.rs`, keyed by the
  Stripe product's `plan_key`; an unknown key gets Free's (none).
- `billing::account_features(user, db)`: admins have every feature,
  everyone else their current subscription's plan (active, cancelling and
  past due keep it; ended = Free). It runs per request wherever a caller is
  built: `inject_globals` (into `GlobalState.features`, read by
  `browser_caller`), `oauth::access::app_caller` and `api/auth.rs`, so a
  plan or role change applies on the next request with no sign-out.
  `Caller::browser(user)` etc. start from `Features::baseline(role)`
  (admins all, else none: fail closed); `.with_features(f)` sets them.
- **Making a feature paid-only** is one line: `Permission::feature()`
  returns the `Feature` a permission needs (`ConnectApps` →
  `ConnectedApps`), and `Channel::feature()` the one a channel needs (a
  connected app needs `ConnectedApps` for every non-public permission).
  `Caller::require` checks it after role and scope, so a missing one is
  `Denied::UpgradeRequired(feature)`: the API/MCP answer 403
  `upgrade_required` with "<notice> Upgrade at <origin>/pricing."
  (`api/problem.rs::denied`); MCP `tools/list` still lists such tools.
  Pages match the denial: the approval screen shows `upgrade_needed` (403)
  and its POST redirects back to it.
- Hand-made API tokens carry their account's features but no permission
  they can use is gated today (R9).
- `get_billing` adds `features` (keys) from the same subscription.
  `plan_includes` renders "What's included" (Pricing under each price, Plan
  and payment for the current plan); a plan with none says "Everything you
  need to get started".
- Tests: `billing/entitlements/tests.rs` (plan keys, statuses, admins, the
  billing read), `oauth/access/tests.rs` (paused apps, refresh, resume),
  `oauth/actions/connect/tests.rs` (the POST re-check). Rust helpers
  `billing::testing::{subscribe, set_subscription_status}` and
  `oauth::testing::pro_caller`; e2e `support/plan-entitlements.ts`
  (`ensurePro`, `subscribeToPro`, `endSubscription`).

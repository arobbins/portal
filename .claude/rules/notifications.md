---
paths:
  - "src/preferences.rs"
  - "src/preferences/**"
  - "src/devices/known.rs"
  - "src/devices/known/**"
  - "src/auth/session.rs"
  - "src/*/emails.rs"
  - "e2e/tests/notifications.spec.ts"
---

# Notifications and sign-in alerts

- **Notifications** (`preferences/notifications.rs`): security emails
  (password changed or reset, email changed, passkey added, passkey
  removed, one by one or by a reset, API token created, two-factor on or
  off) are always sent. Optional emails have a
  `NotificationTopic` (today only `SignInAlerts`), are on until the user
  opts out (`notification_opt_outs`), check
  `preferences::sends(user_id, topic, db)` (opted in and the address
  isn't marked undeliverable;
  `email-deliverability.md`) before queueing, and end with a link to the
  Notifications card plus a signed one-click unsubscribe link. **New
  sign-in alerts**: `sign_in` sets an HttpOnly `known_device` cookie (only
  its hash is stored, per user, in `known_devices`); a password or passkey
  sign-in from a browser not known for that user queues "New sign-in to
  your account" (subject to the 20/hour security-email limit per address,
  not the 3/hour one anonymous requests share; `rate-limits.md`). Sign-ins from an
  emailed link (new account, password reset) mark the browser known
  without an alert. Response cookies are set through
  `web::set_response_cookie(cx, …)`, which `inject_globals` appends.
- **Newsletters** (`preferences/newsletters.rs`, spec `specs/newsletters.md`):
  `Newsletter` (General newsletter, Product updates) is on until the user
  opts out (`newsletter_opt_outs`); the migration that added it opted out
  every account that already existed. `update_newsletters` takes either
  choice (`Option<bool>`, API and MCP `update_newsletters`) and records
  `newsletter_subscribed` / `newsletter_unsubscribed` only when a row
  really changed. The no-JS Save posts `NewslettersForm` (an unticked box
  is off), which sets both. Read with `newsletters_of` (admin, export).

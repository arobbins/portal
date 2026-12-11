---
paths:
  - "src/rate_limit.rs"
  - "src/rate_limit/**"
  - "src/auth/actions/**"
  - "src/auth/password.rs"
  - "src/config.rs"
  - "e2e/tests/login-limits.spec.ts"
---

# Rate limits

- **Rate limits** (`src/rate_limit.rs`, sliding windows in the
  `rate_limit_hits` table, so they hold across instances and restarts; read
  with `env.limits()`, every check is `async` and returns
  `Result<bool, sqlx::Error>`): password submissions (login + both set-password forms)
  10/min per IP, email requests (sign-ups + password resets) 5 per 10 min per
  IP, and at most 3 emails per hour to any one address (`allow_email_to`:
  register, password reset, the new address of an email change, admin
  resend). Security notices the account owner caused (new sign-in, app
  connected, API token created, passkey removed) use their own 20/hour
  per-address bucket (`allow_security_email_to`), so anonymous requests
  can't use up the budget and silence them. Per-IP limits key IPv4 (and
  IPv4-mapped IPv6) by address and other IPv6 by its /64
  (`2001:db8:1:2::/64`), since one host usually holds a whole /64
  (`key.rs`). Failed logins are
  counted per account (only wrong email/password counts, a
  successful login clears it): 5 per 15 min per account+IP, 50 per hour per
  account from any IP — then even the right password gets "Too many
  attempts", except from a browser that signed in to that account before
  (`devices::known::browser_for` → `Browser::Known`, the `known_device`
  cookie): it skips the account-wide cap (its failures still count), so
  attackers can't lock the owner out of signing in. A password change or
  reset forgets every known browser (`forget_devices_of`). Re-entering the
  password while signed in counts like a known browser
  (`check_current_password` passes `Browser::Known`: only account+IP blocks
  it), and confirming with a passkey or adding one from the prompt never
  checks failed logins, so anonymous guesses can't lock the owner out of
  step-up. Per-IP blocks show a friendly message with status 429; the
  per-email limit silently skips the email (same response, so it reveals
  nothing). `RATE_LIMITS=relaxed` (used by the e2e server; `localhost`
  only, `config.md`) multiplies limits by 1000. Client IPs come from Topcoat's `client_ip(cx)` (the connection
  address via `attach_remote_addr`); **behind a proxy/load balancer set
  `TRUSTED_PROXY_HOPS`** to the number of proxies, or every visitor shares
  the proxy's IP.
- Taking a slot is atomic: `take_slot` holds `pg_advisory_xact_lock` on
  (bucket, key) while it counts and inserts, so concurrent requests can't
  all see the old count. Login and second-factor attempts are reserved
  before the check (`take_login_attempt`, `take_second_factor_attempt`);
  success gives it back (`clear_failed_logins`,
  `clear_failed_second_factors`). `login_blocked` (tests only) is read-only.
- OAuth: `/oauth/authorize` 30 starts per hour per IP, client registration
  20 per hour per IP, the token endpoint 60 per minute per client and IP
  (`client_and_ip_key`, so one noisy user of a shared client can't lock
  out the rest; `connected-apps.md`) under a ceiling of 300 per minute per
  IP, so made-up client ids can't fill the table.
- API feedback: 20 per hour per token or connected app and 100 per day per
  account, taken in one transaction so a refused account check gives the
  sender's slot back (`allow_feedback`; see `api-feedback.md`). Data exports: 5 per hour per
  account, counted after re-authentication (`allow_export`; `data-export.md`).
- Others (`limit.rs` is the full table; `Limit::ALL` lists every one):
  passkey challenges 30/min per IP, plan lists 60/min per IP, billing
  sessions 10/hour per account, email reactivations 3/hour per account, and
  600 calls per minute per connected app.

# Security

## Reporting a problem

Report a vulnerability privately through this repository's **Security →
Report a vulnerability** page on GitHub, not in a public issue. Say what
you did, what happened and what you expected. You will get an answer
within a week.

## What the app defends against

Who might attack, and what stops them. Each defence names the test or
check that fails if it is removed.

| Threat | Defence | Held by |
|---|---|---|
| Guessing passwords | Argon2id hashes; 10 submissions a minute per IP; 5 failures per 15 minutes per account and IP, 50 an hour per account | `src/rate_limit.rs` tests, `e2e/tests/login-limits.spec.ts` |
| Finding out who has an account | Sign-in, registration and reset answer the same way and do the same work for known and unknown emails | `auth/password.rs` (`checking_an_unknown_account_costs_as_much_as_a_real_one`), `register.spec.ts`, `reset-password.spec.ts` |
| A stolen or planted session | The session id changes on sign-in; a password change, reset or "sign out everywhere" raises `session_version` and ends every other session | `auth/session.rs` tests, `state_machines/signed_in` |
| Another site posting a form as the user (CSRF) | Topcoat refuses state-changing requests whose `Origin` is not the site's; cookies are `SameSite=Lax`, `HttpOnly` and `Secure` on https | `server/tests.rs` (`a_form_posted_from_another_site_is_refused`) |
| Injected script (XSS) | Views escape by default; the Content-Security-Policy allows only the site's own script and style files and no inline script | `server/security_headers.rs` tests, `e2e/tests/security.spec.ts` |
| Clickjacking | `X-Frame-Options: DENY` and `frame-ancestors 'none'` | `security.spec.ts` |
| Stolen emailed links | Only a hash is stored; one use; they expire; opening a link never spends it; link tokens are kept out of request logs | `state_machines/emailed_link`, `server/request_log.rs` tests |
| A leaked database | Passwords, API tokens, OAuth tokens, link tokens and recovery codes are stored only as hashes | `state_machines/api_token`, `oauth/lifecycle/tests.rs` |
| A stolen API token | Scoped; never accepted for password, email, passkey, token or deletion changes; rejected for disabled accounts | `permission.rs` and `action/caller.rs` tests |
| A request that skips the page's checks | Authorization lives in the action every path calls; each browser procedure checks the caller itself | `scripts/safety_checks.py` |
| A malicious OAuth client | Exact redirect match, PKCE `S256`, single-use codes, refresh rotation that ends the connection on reuse, metadata fetched only from public hosts | `oauth/*/tests.rs`, `server/oauth_tests.rs` |
| Forged Stripe webhooks | Signature checked in constant time with a 5-minute window; events are applied once; state is re-read from Stripe | `billing/actions/tests/webhooks.rs` |
| A compromised dependency | Versions pinned in `Cargo.lock`; nothing newer than 3 days is picked; `cargo deny` fails the check on advisories, licenses and unknown sources | `deny.toml`, `check.sh` |

## Known limits

- Two-factor secrets are stored as they are, because the server needs them
  to check codes. Encrypt the database at rest.
- The Topcoat runtime compiles event handlers in the browser, so the
  policy has to allow `'unsafe-eval'`. Inline scripts and other origins
  stay blocked.
- The policy allows inline `style` attributes, because Safari sets them on
  `<select>` itself. Inline `<style>` blocks stay blocked, and the
  convention check keeps `style` attributes out of the app's own markup.
- A password change keeps API tokens and connected apps. A password reset
  revokes both; "sign out other devices" disconnects the apps.
- Fifty wrong passwords an hour from many addresses lock password sign-in
  for that account for the hour. Passkeys still work.
- Advisories accepted for now are listed with reasons in `deny.toml`.

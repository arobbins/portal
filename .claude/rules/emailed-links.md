---
paths:
  - "src/auth/**"
  - "e2e/tests/register.spec.ts"
  - "e2e/tests/verify-email.spec.ts"
  - "e2e/tests/reset-password.spec.ts"
  - "e2e/tests/change-email.spec.ts"
---

# Registration and emailed links

- **Registration is email-first**: `/register` takes name + email (+ a hidden
  `website` honeypot) and always redirects to `/register` with the
  `RegistrationSent` flash, which the page shows as an inline "Check your
  inbox" notice naming the address (`auth/pages/link_sent.rs`; reset uses it
  too). The request is one `RegistrationJob` insert whatever the email; the
  worker branches (new → user with `password = NULL` + link; awaiting
  password → fresh link; active → "you already have an account" email;
  disabled → nothing), so it never reveals whether an account exists.
  Stale sign-ups are locked `SKIP LOCKED` and re-checked. The link
  (`GET /verify-email/{token}`, built by `TokenPurpose::path`) only *shows*
  the set-password form; `POST` to
  the same URL consumes the token, sets the password, verifies and signs in.
  GETs never consume tokens (email scanners prefetch links). Users without a
  password can't log in.
- **Emailed links** use the `user_tokens` table: one row per token with a
  `purpose`, only the SHA-256 hash stored, single use (consumed with
  `DELETE … RETURNING`), expiry per purpose. Send one with
  `auth::links::email_user_link(app, NewLink { user_id, purpose, email: &|url| … })`:
  it replaces the user's older links for that purpose and enqueues the
  `SendEmail` job in the same transaction (the worker sends it, so no DB
  connection is held across a network call). Postmark times out in 10 s. Add a
  `TokenPurpose` variant for new flows with its `path`,
  `lifetime` and `lifetime_text` (emails and pages quote it; a test checks
  each path is a real page). Link pages share `expired_link` (400) and the
  `link_is_valid` / `link_state` / `set_password_from_link` actions
  (failures: `link_password_failure`); new passwords share
  `new_password_form` + `password::check_new_password`.
- Lock order: a transaction that consumes, replaces or deletes a user's
  links locks the `users` row first (`query_lock_user`, `FOR NO KEY
  UPDATE`, so link inserts' foreign-key checks don't wait on it, or an
  `UPDATE users` before touching `user_tokens`), then the link rows.
  Look a link's user up without locking, then lock, then consume.
- Every `session_version` bump deletes pending email-change links in the
  same transaction (sign-outs call `cancel_email_change`); a password change
  or reset also deletes password-reset links. A verification
  link only sets a password on an account that has none (`password IS
  NULL`); otherwise it's expired.

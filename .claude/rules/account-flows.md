---
paths:
  - "src/auth/actions/**"
  - "e2e/tests/reset-password.spec.ts"
  - "e2e/tests/change-email.spec.ts"
  - "e2e/tests/change-password.spec.ts"
  - "e2e/tests/delete-account.spec.ts"
---

# Account flows

Each is one action under `auth/actions/`; read the action and its
`tests.rs` for the details (links and lock order: `emailed-links.md`).
The invariants:

- *Change password* (`change_password.rs`): current password required;
  bumps `session_version`, revokes tokens and apps, keeps this device.
- *Password reset* (`password_reset.rs`, `link_password.rs`): the request
  is one job insert whatever the email (same answer and timing); the POST
  checks the link before argon2, bumps `session_version`, deletes every
  device row and API token and records one `password_reset` event. With two-factor on, the
  same POST needs the code (`two-factor.md`). When the account has passkeys
  the form lists them with "Also remove my passkeys", ticked by default
  (passkey sign-in skips two-factor, so a stolen password could leave one
  behind); ticked, the same transaction removes them all
  (`passkeys::lifecycle::remove_every_passkey`: a `passkey_removed` event
  each, one email naming them).
- *Change email* (`change_email.rs`, `confirm_email.rs`): re-auth with
  `check_reauth`; the request only enqueues `EmailChangeJob`, so the answer
  never reveals whether the new address has an account. The new address
  lives in the link's `payload` and nothing changes until the link's POST,
  which bumps `session_version`, deletes every device row but the
  confirming browser's (if signed in as that user) and notifies the old
  address. The job skips a stale requester `session_version`.
- *Delete account* (`delete_account.rs`): `DELETE` typed plus
  `check_reauth`; immediate, one transaction (goodbye email + delete row,
  everything cascades, so it's logged with `tracing`, not an event).

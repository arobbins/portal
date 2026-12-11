---
paths:
  - "src/oauth/secrets.rs"
  - "src/oauth/grant.rs"
  - "src/oauth/grant/**"
  - "src/oauth/revoke.rs"
  - "src/oauth/routes.rs"
  - "src/oauth/response.rs"
  - "src/oauth/export.rs"
  - "src/oauth/access.rs"
  - "src/oauth/access/**"
  - "src/oauth/lifecycle.rs"
  - "src/oauth/lifecycle/**"
  - "src/oauth/queries/tokens.rs"
---

# Connected-app codes and tokens

- Secrets (`secrets.rs`): `wsc_` codes (10 min, single use: consumed with
  `DELETE … RETURNING` before any check; the exchange must repeat the
  stored `redirect_uri`), `wsa_` access tokens (1 hour),
  `wsr_` refresh tokens (30 idle days), all checksummed like `wsk_` and
  stored only as SHA-256 hashes in `oauth_tokens`. Each exchange or refresh
  is one transaction. Approving again deletes the connection's tokens and
  unused codes. A refresh replaces both (refused, unchanged, while the account is disabled;
  a code exchange for a disabled account spends the code, `invalid_grant`);
  a replaced refresh token used again `REFRESH_REUSE_GRACE` (10 s) or more
  after it was replaced ends the connection (`end_connection`,
  `app_disconnected` with channel `app`); sooner, or when the replace loses
  a race, it only gets `invalid_grant`, so a client's retry or two of its
  workers refreshing at once don't disconnect it. `/oauth/revoke`
  (either token, own client only) ends it too. The token endpoint allows 60
  requests per minute per client and IP; errors are `{error, error_description}`.
- A password reset, Sign out other devices and an admin's sign out
  everywhere and a password change delete every connection;
  deleting the account cascades. `oauth/export.rs` exports
  `oauth_connections` as `connected_apps.csv` (no tokens); `oauth_requests`
  stays in the data export's `LEFT_OUT`.

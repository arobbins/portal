---
paths:
  - "src/oauth.rs"
  - "src/oauth/**"
  - "src/auth/handoff.rs"
  - "src/mcp.rs"
  - "src/mcp/**"
---

# Connected apps (OAuth sign-in for `/mcp`)

- Spec: `specs/connect-an-ai-assistant.md` (approved; change it first).
- The app is its own OAuth 2.1 authorization server for `/mcp` only:
  metadata at `/.well-known/oauth-protected-resource` (also `/…/mcp`) and
  `/.well-known/oauth-authorization-server` (`oauth/routes.rs`), Dynamic
  Client Registration (`POST /oauth/register`, public clients only, `cli_…`
  ids; unknown metadata is ignored as RFC 7591 requires) or an `https`
  Client ID Metadata Document (`metadata_document.rs`: public hosts only
  (no NAT64, 6to4 or IPv4-compatible v6), no proxy,
  the checked address pinned for the fetch, 5 s, 5 KB, no redirects,
  cached an hour in `oauth_clients.fetched_at`). Unapproved clients are
  deleted by cleanup after 24 hours.
- `/oauth/authorize` (30 starts per hour per IP, else the 429 "Too many
  sign-in requests" page) checks the request (`any-ai-assistant.md`),
  stores an `oauth_requests` row (`oar_…`) and redirects to `?request=oar_…`.
  Signed out → `/login?authorize=oar_…`;
  the shared sign-in hand-off (`auth/handoff.rs`, also Checkout's `price`)
  carries it through sign-in, registration (the verification link's
  `payload`; registering again for an account still awaiting a password
  sends a fresh link without one, so a stranger can't attach theirs) and
  back, before the passkey prompt. A request lives 10
  minutes after it was last acted on (`keep_request_alive`).
- Approving (`connect_app`, `Permission::ConnectApps`, browser
  only) grants only requested, ticked, non-admin scopes
  (`offered_by_sign_in`), asks `check_reauth` when a granted scope
  `can_write` (the screen shows the field only while a ticked scope ends
  in `:write`, in a fieldset disabled otherwise), upserts one `oauth_connections` row per user and client
  (max 50), stores the code's hash on the request, records `app_connected`
  and emails the account. Deny (`deny_app`) deletes the request and
  returns `access_denied`; Deny is its own form so the passkey re-auth
  script never intercepts it.
- `/mcp` without a token answers `initialize`, `ping`, `tools/list` (only
  tools with `run_public`) and public tools; anything else is 401 with
  `WWW-Authenticate: Bearer resource_metadata="…"`. A `wsa_` token becomes
  `Caller::connected_app` (`Channel::App`): scopes like a token, never
  browser-only permissions, never on `/api/v1`, rejected for disabled
  accounts. Its events store channel `app` and the app's label in
  `detail.app`, shown as "By Claude (claude.ai)".
- Codes, tokens and how a connection ends: `oauth-tokens.md`.
- Tests: `oauth/*/tests.rs` (helpers in `oauth/testing.rs`),
  `server/oauth_tests.rs` (headers, metadata, anonymous MCP); e2e helpers
  `e2e/support/oauth.ts` and `loopback.ts`.

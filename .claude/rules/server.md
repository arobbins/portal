---
paths:
  - "src/main.rs"
  - "src/server.rs"
  - "src/server/**"
  - "src/env.rs"
  - "src/web.rs"
  - "src/web/**"
  - "src/health.rs"
  - "src/config.rs"
  - "src/config/**"
  - "src/app.rs"
  - "src/mail.rs"
  - "src/mail/**"
  - "src/*/emails.rs"
  - ".env.example"
  - "e2e/tests/security.spec.ts"
---

# Server, configuration and email

- **Configuration is parsed once** (`src/config.rs`): `Config::from_env()`
  turns env vars into typed values (`Mailer`, `RateLimitMode`, …) at startup
  and lists every problem at once; nothing else reads env vars (except
  `DATABASE_URL`, read by `config::database_url()` so `webserver seed` needs nothing else).
  Read it with `web::config(cx)` / `app.config`; build absolute URLs with `app.url(path)`.
  `APP_BASE_URL` must be a bare http(s) origin (no path but `/`, query,
  fragment or user info) and is stored as `Url::origin()` (lowercase, no
  default port). Cookies are `Secure` when its parsed scheme is `https`.
  `APP_SECRET` (required, at least 32 bytes) signs links in emails. Settings are listed in
  `.env.example`. Optional `SUPPORT_URL` / `STATUS_URL` (full http(s) URLs)
  add Support / System status links to the account sidebar.
- **Security headers** (`server/security_headers.rs`): every response gets
  `X-Frame-Options: DENY`, `nosniff`, a strict referrer policy and one
  Content-Security-Policy: only the site's own scripts, styles and
  connections, `data:` images (QR codes, CSS icons), `frame-ancestors
  'none'`, no inline script or `<style>`. `'unsafe-eval'` stays because the
  Topcoat runtime compiles `$(…)` handlers in the browser, and
  `style-src-attr 'unsafe-inline'` because Safari styles `<select>` with
  inline attributes of its own (our markup still has none). Under
  `topcoat dev` (`TOPCOAT_DEV_URL` → `config.dev_tools_origin`; refused at
  startup on an https site) its script and live-update socket are allowed too. HSTS is added when `APP_BASE_URL`
  is https. `inject_globals` adds `Cache-Control: no-store` to every
  response for a signed-in user; fonts and `/_topcoat/assets/` are routed
  around it (`server/router.rs`), so they keep their year-long cache.
- **One address**: GET/HEAD requests whose `Host` isn't `APP_BASE_URL`'s
  host get a 308 to the same path there (`redirect_to_canonical_host` in
  `web.rs`), so `127.0.0.1:3000` lands on `localhost:3000` (passkeys only
  work on the configured domain). Behind a reverse proxy, the proxy must
  forward the original `Host` header, or every page redirects.
- **Requests run to completion** (`run_to_completion` in `web.rs`, the
  outermost layer): each request runs in its own task, so a client
  disconnecting mid-request can't cancel it halfway. Without this, a dropped
  request could leave a pooled DB connection inside an open transaction
  (sqlx isn't cancellation-safe during `BEGIN`), breaking the next request
  that used it.
- **Connections** (`server/connections.rs`, `LIMITS`, not `axum::serve`):
  at most 4096 open; at the cap the server stops accepting. A connection
  gets 65 s to send its first request, then it's closed; on HTTP/1 each
  later request head gets 65 s too (also its keep-alive idle limit; above
  the usual 60 s proxy idle timeouts, so proxies close first).
  HTTP/2 has no later limit. Upgraded sockets (the runtime WebSocket)
  leave the count and are never timed out.
- **Logging** defaults to `info`; set `RUST_LOG` to change it. The request
  span logs emailed-link paths as `/reset-password/[link]`
  (`server/request_log.rs`, from `TokenPurpose::ALL`), so a token never
  reaches the logs.
- **Email**: `MAIL_TRANSPORT` = `postmark` (default; needs
  `POSTMARK_SERVER_TOKEN`, `POSTMARK_BASE_URL`, `POSTMARK_FROM_EMAIL`),
  `log` (prints emails, including links), or `file` (writes JSON, with
  extra `headers`, to `MAIL_DIR`). Unknown values stop the server at
  startup. Bounce settings (`POSTMARK_API_BASE`, `POSTMARK_WEBHOOK_*`):
  `email-deliverability.md`.

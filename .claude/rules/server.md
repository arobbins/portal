---
paths:
  - "src/main.rs"
  - "src/server.rs"
  - "src/server/**"
  - "src/env.rs"
  - "src/web.rs"
  - "src/web/**"
  - "src/health.rs"
  - "src/app.rs"
  - "src/mail.rs"
  - "src/mail/**"
  - "src/*/emails.rs"
  - "e2e/tests/security.spec.ts"
---

# Server and email

Configuration (`src/config.rs`, settings refused on a real site): `config.md`.

- **Security headers** (`server/security_headers.rs`): every response gets
  `X-Frame-Options: DENY`, `nosniff`, a strict referrer policy and one
  Content-Security-Policy: only the site's own scripts, styles and
  connections, `data:` images (QR codes, CSS icons), `frame-ancestors
  'none'`, no inline script or `<style>`. `'unsafe-eval'` stays because the
  Topcoat runtime compiles `$(…)` handlers in the browser, and
  `style-src-attr 'unsafe-inline'` because Safari styles `<select>` with
  inline attributes of its own (our markup still has none). Under
  `topcoat dev` (`TOPCOAT_DEV_URL` → `config.dev_tools_origin`; refused at
  startup on an https site unless `LOCAL_TUNNEL=1`, `config.md`) its script
  and live-update socket are allowed too. HSTS is added when
  `APP_BASE_URL` is https. `inject_globals` adds `Cache-Control: no-store` to every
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
  extra `headers`, to `MAIL_DIR`); `log` and `file` only on `localhost`
  (`config.md`). Unknown values stop the server at startup. Bounce settings (`POSTMARK_API_BASE`, `POSTMARK_WEBHOOK_*`):
  `email-deliverability.md`.

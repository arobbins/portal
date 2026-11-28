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
  `DATABASE_URL`, read by `server::database_url()` so `webserver seed` needs nothing else).
  Read it with `web::config(cx)` / `app.config`; build absolute URLs with `app.url(path)`.
  `APP_BASE_URL` must be a bare http(s) origin (no path but `/`, query,
  fragment or user info) and is stored as `Url::origin()` (lowercase, no
  default port). Cookies are `Secure` when its parsed scheme is `https`. Settings are listed in
  `.env.example`. Optional `SUPPORT_URL` / `STATUS_URL` (full http(s) URLs)
  add Support / System status links to the account sidebar.
- **Security headers** (`server/router.rs`): every response gets `X-Frame-Options:
  DENY`, `frame-ancestors 'none'`, `nosniff` and a strict referrer policy;
  HSTS is added when `APP_BASE_URL` is https. `inject_globals` adds
  `Cache-Control: no-store` to every response for a signed-in user. `/assets`
  (`ServeDir`) sends `Cache-Control: no-cache`, so browsers revalidate (cheap
  304s) and never run a stale script or stylesheet after a change.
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
- **Logging** defaults to `info` (debug logs every URL, including link
  tokens); set `RUST_LOG` to change it.
- **Email**: `MAIL_TRANSPORT` = `postmark` (default; needs
  `POSTMARK_SERVER_TOKEN`, `POSTMARK_BASE_URL`, `POSTMARK_FROM_EMAIL`),
  `log` (prints emails, including links), or `file` (writes JSON to
  `MAIL_DIR`). Unknown values stop the server at startup.
- **Health and tracing** (`src/health.rs`, `server/router.rs`; `init_tracing` in `main.rs`): `/healthz` (the
  process is up) and `/readyz` (the database answers) sit outside sessions
  and the canonical-host redirect, so load balancers can call them by IP.
  Every request gets an `x-request-id` (kept if the client sent one), echoed
  in the response and recorded on the request's log span.
- **Background jobs** (`src/jobs.rs`): `JOB_WORKERS` (default 2, `0` to run
  none) workers start with the web server; `webserver work` runs workers
  without HTTP for a separate worker process. Jobs are claimed with
  `FOR UPDATE SKIP LOCKED`, so any number of processes can share the queue.

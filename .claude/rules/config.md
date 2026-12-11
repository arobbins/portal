---
paths:
  - "src/config.rs"
  - "src/config/**"
  - ".env.example"
---

# Configuration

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
- **Local-only settings** (`config/local_only.rs`): unless `APP_BASE_URL`'s
  host is `localhost` (IP addresses are refused anyway), startup refuses an
  `http://` base URL (cookies wouldn't be `Secure`, no HSTS),
  `MAIL_TRANSPORT=log` or `file` (sign-in and reset links would land in
  logs or files) and `RATE_LIMITS=relaxed`, each with what to set instead.
  `.env.example`, the e2e and explore servers all use `localhost`, so
  they keep every option. `LOCAL_TUNNEL=1` (any other value is an error)
  lets an `https` base URL keep log or file mail, relaxed limits and
  `TOPCOAT_DEV_URL`, never plain `http`, and startup logs a warning: it
  exists only for the ngrok live check in `docs/mcp-clients.md`, so it is
  documented there and here, never in `.env.example` or `docs/deploy.md`.

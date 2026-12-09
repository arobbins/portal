---
paths:
  - "src/server/shutdown.rs"
  - "src/server/request_log.rs"
  - "src/server/migrations.rs"
  - "src/health.rs"
  - "src/assets.rs"
  - "src/jobs/worker.rs"
  - "Dockerfile"
  - "docs/deploy.md"
  - "e2e/tests/performance.spec.ts"
---

# Running the server: health, shutdown, assets, deploys

- **Health and tracing** (`src/health.rs`, `server/request_log.rs`;
  `init_tracing` in `main.rs`): `/healthz` (the process is up) and `/readyz`
  (the database answers) sit outside sessions and the canonical-host
  redirect, so load balancers can call them by IP. Every request gets an
  `x-request-id` (the client's own only if it is a UUID, which
  `send_feedback` requires, else a new one), echoed in the response,
  recorded on the request's log span and carried as `env.request_id`
  (`web::env(cx)`).
- **Background jobs** (`src/jobs.rs`): `JOB_WORKERS` (default 2, `0` to run
  none) workers start with the web server; `webserver work` runs workers
  without HTTP for a separate worker process. Jobs are claimed with
  `FOR UPDATE SKIP LOCKED`, so any number of processes can share the queue.
- **Shutdown** (`server/shutdown.rs`): on SIGTERM or Ctrl-C the server
  stops accepting connections, lets requests in progress finish, and each
  worker finishes its current job and takes no more
  (`Worker::spawn(count, stopping)` returns the tasks to wait for). After
  `shutdown::GRACE` (30 s) the process exits anyway. A server that stops
  by itself stops the workers too (`stop_workers_after`). Anything new that
  runs for the life of the process takes the `stopping` receiver.
- **Assets** (`src/assets.rs`): the stylesheet and every script are
  `asset!` constants, so Topcoat serves them from `/_topcoat/assets/` with
  a content hash in the name, compressed, `immutable` for a year. Reference
  them as `<script src=(THEME_SCRIPT)>`, never by path. Only fonts are
  served from disk (`/assets/fonts`, `immutable`: `build.rs` adds
  `?v=<content hash>` to each font URL in the CSS). `performance.spec.ts` holds the budgets: 20 KB of HTML
  and 60 KB of styles and scripts per page, as transferred, and a median
  answer time of 100 ms for the public pages.
- **Limits**: a request gets 30 s (`request_deadline` in
  `server/router.rs`), then a 503; its work still runs to completion, so
  a client that retries may run it twice (creating POSTs take an
  `Idempotency-Key`). The
  pool holds `DATABASE_MAX_CONNECTIONS` (default 10) and waits 5 s for one.
  `LOG_FORMAT=json` (set in the image) logs one JSON object per line.
- **Migrations in production**: `webserver migrate`
  (`server/migrations.rs`) applies them; a deploy runs it before starting
  the new version. Locally keep using `sqlx migrate run`.
- **Deploying**: `Dockerfile` builds the release binary and its asset
  bundle; `docs/deploy.md` is the release and rollback procedure. Keep it
  true when a setting, command or shutdown behaviour changes.

# Webserver

A Rust starter for SaaS apps. Pages render on the server with
[Topcoat](https://github.com/tokio-rs/topcoat) on axum; data lives in
Postgres through sqlx. It comes with accounts (password, passkeys,
two-factor), sessions and devices, API tokens, a JSON API and MCP endpoint
generated from the same actions as the pages, OAuth for connected apps,
Stripe billing, background jobs, data export and an admin area.

## Run it

You need Rust (rustup installs the pinned version from `rust-toolchain.toml`
on first use), Postgres 19 and Node 22 (for the browser tests only).

```sh
cargo install sqlx-cli --version 0.9.0 --locked
cargo install topcoat-cli --version 0.12.1 --locked
cargo install cargo-deny --version 0.22.2 --locked
cargo install cargo-machete --version 0.10.1 --locked
cargo install cargo-llvm-cov --version 0.9.2 --locked

cp .env.example .env
echo -n password | DATABASE_URL=postgres://postgres:YOUR_SUPERUSER_PASSWORD@localhost/postgres cargo run -- database-role webserver
sqlx database create
sqlx migrate run

topcoat dev
```

The app connects as its own `webserver` role, never as the Postgres
superuser: `webserver database-role` (run once as the superuser) creates or
updates that role, able to create its test databases but not a superuser,
and hands it the dev database and its `_test` and scratch copies (the
command above connects to the `postgres` maintenance database, which never
changes hands, so it names the role and only creates it). Run it
without piping a password to get a generated one and the `DATABASE_URL` to
use; an existing setup switches the same way (`cargo run -- database-role`
with the superuser URL still in `DATABASE_URL`). Running it again for a role
that exists keeps its password and hands over anything new, such as a
schema the app or the tests created while connected as the superuser.

Open <http://localhost:3000>. `.env.example` starts with `MAIL_TRANSPORT=log`,
so emails (including the link that finishes registration) are printed in
the server's output instead of being sent. Billing stays off until both
Stripe keys are set.

To make yourself an admin after registering:
`cargo run -- admin grant you@example.com`.

## Check it

```sh
cd e2e && npm ci && npx playwright install && cd ..
./check.sh
```

`./check.sh` runs formatting, the project's convention checks, the
dependency audit (`cargo deny`), clippy, the Rust tests (with a coverage minimum) and the Playwright
tests in three browsers. The browser tests start their own server on port
3100 with their own database (the one in `DATABASE_URL` with `_test` added,
or `TEST_DATABASE_URL`), so they never touch your development data. While iterating, `scripts/check-summary.sh --changed`
runs only what your change touches and prints only what failed.

## Commands

| Command | What it does |
|---|---|
| `topcoat dev` | The app on port 3000, rebuilt on every change |
| `cargo run -- migrate` | Applies the migrations (what a deploy runs) |
| `cargo run -- work` | Background job workers without the web server |
| `cargo run -- admin grant\|revoke <email>` | Gives or takes away the admin role |
| `scripts/sql.sh "SELECT …"` | A read-only query against the dev database; secret columns are refused (`.claude/rules/sql-console.md`) |
| `python3 scripts/status.py` | Project status facts as JSON (the `status` skill turns them into a report) |
| `python3 scripts/progress.py` | One line of progress for a running `./check.sh` and GitHub Actions run, for the status line (tests: `python3 scripts/progress_test.py`) |
| `scripts/recall.py search <words>` | Search this project's past Claude Code sessions and subagent runs (prompts, replies, commands, results), copied into the gitignored `.recall/sessions.sqlite` so they outlive transcript cleanup; `why <file>:<line>` shows the prompts behind a line's commit; `usage` shows how often agents looked things up and which searches found nothing; `read`, `sessions`, `sql`, `stats` (tests: `python3 scripts/recall_test.py`) |
| `python3 scripts/script_tests.py` | Every `scripts/*_test.py`, each test in its own process, in parallel (the script step of `./check.sh`) |
| `cd e2e && npm run ui` | The Playwright dashboard |
| `./check.sh --part mutants` | Mutation tests for the security-critical files (about three hours, local only, not in CI; needs `cargo install cargo-mutants --version 27.1.0 --locked`) |

## Where things are

- `src/<feature>/`: one folder per feature (`actions.rs`, `queries.rs`,
  `pages/`). Every feature is one action that the page, `/api/v1` and
  `/mcp` all call.
- `src/server.rs` and `src/server/`: how the app is put together (router,
  security headers, jobs, shutdown).
- `migrations/`: the schema. Always a new file, never an edit.
- `e2e/`: browser tests. `specs/`: what each capability must do.
- `CLAUDE.md` and `.claude/rules/`: the architecture, conventions and
  security rules, one topic per file. Read `CLAUDE.md` first.
- `/docs/api` in the running app: the API reference, generated from code.

## More

- [Deploying and rolling back](docs/deploy.md)
- [Security: reporting a problem and what the app defends against](SECURITY.md)

## License

Proprietary. All rights reserved; see [LICENSE](LICENSE).

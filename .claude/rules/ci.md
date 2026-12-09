---
paths:
  - ".github/**"
  - "check.sh"
---

# CI

- CI (`check.yml`) runs four jobs in parallel, one per `./check.sh --part`:
  `lint` (format, conventions, clippy; no database, `SQLX_OFFLINE`), `deps`
  (`cargo deny`, so a new advisory never hides a test result), `rust` (sqlx
  query data, Rust tests) and `e2e` (browser tests: Chromium on push and
  pull requests, all three browsers nightly at 07:00 UTC and on manual
  runs); `mutants` runs only locally (`quality-gates.md`). Job names say
  what they check; keep them that way. Shared setup
  lives in `.github/actions/setup` (`database: "false"` skips Postgres;
  otherwise it creates the `webserver` role, which isn't a superuser, and every
  job connects as it, so a migration that needs a superuser fails in CI). CI's
  Postgres uses `--locale=C`, like the local databases, so text sorts the
  same everywhere (Linux's `en_US` puts `_` after letters). CI's
  `postgres:N` image, the README and `docs/deploy.md` name the same major;
  test a new one first with `DATABASE_URL`/`TEST_DATABASE_URL` pointing at a
  container. Locally it's the EDB install in `/Library/PostgreSQL/N`, whose
  role and database names come from `.env`, not the README's `webserver`. A
  new `check.sh` step goes inside the `--part` it belongs to. CI installs
  the CLIs prebuilt (if a log shows one compiling, pin it with `cargo
  install --locked`) and builds without debug info. In CI a browser test
  that passes only on a retry fails the run (`failOnFlakyTests`); locally
  `check-summary.sh` still reruns once and reports it as flaky.
  Locally `check.sh` also reruns the Rust tests once when every failure is
  sqlx's "failed to connect to setup test database" with Postgres `55006`
  (another worktree's run holds the same `_sqlx_test_<hash of test path>`
  database); it can't happen in CI. A sqlx upgrade that changes that text
  quietly turns the rerun off.
- Actions are pinned to release commit SHAs (Nov 24: checkout v7.0.1,
  setup-node v7.1.0, upload-artifact v7.0.2, rust-cache v2.9.3,
  install-action v2.90.11). Dependabot (`.github/dependabot.yml`, 3-day
  cooldown) opens weekly PRs for actions, cargo and npm.

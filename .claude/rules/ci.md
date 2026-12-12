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
  new `check.sh` step goes inside the `--part` it belongs to; a Rust or
  browser test step goes in `rust_tests` or `browser_tests`. The full
  local run (no flag) runs those two side by side (Rust's heavy commands
  under `nice -n 10` via `behind_playwright`, so browser waits hold),
  every other run one after another. Side by side, the Rust log
  (`target/check-rust.log`) follows Playwright's live output in the check
  log, and `target/check-progress.tsv` names each step's side and marks a
  side that passed with `done` (`scripts/progress.py` reads both). CI installs
  the CLIs prebuilt (if a log shows one compiling, pin it with `cargo
  install --locked`) and builds without debug info. In CI a browser test
  that passes only on a retry fails the run (`failOnFlakyTests`); locally
  `check-summary.sh` still reruns once and reports it as flaky.
- Actions are pinned to release commit SHAs (Nov 24: checkout v7.0.1,
  setup-node v7.1.0, upload-artifact v7.0.2, rust-cache v2.9.3,
  install-action v2.90.11). Dependabot (`.github/dependabot.yml`, 3-day
  cooldown) opens weekly PRs for actions, cargo and npm.

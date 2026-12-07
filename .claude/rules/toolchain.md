---
paths:
  - "rust-toolchain.toml"
  - "Cargo.toml"
  - "Cargo.lock"
  - ".cargo/**"
  - ".github/**"
  - "check.sh"
  - "deny.toml"
---

# Toolchain and dependencies

- Rust is pinned in `rust-toolchain.toml` (rustup installs it
  automatically). To upgrade: change it there, restart `topcoat dev`, run
  `cargo clean` once (old build files aren't reused), then `./check.sh`.
- Node is pinned in `.node-version` (major only); CI's `setup-node` reads
  it, so local and CI match. `@types/node` in `e2e/` follows the same
  major. To upgrade, change both together.
- The Topcoat CLI is `cargo install topcoat-cli --version 0.12.1` (it uses
  the crate's own lockfile); after upgrading it, restart `topcoat dev`.
- `sqlx-cli` is 0.9.0 locally and in CI, or CI's `.sqlx` check fails on
  regenerated files. Bump either CLI locally and in the `tool:` line of
  `.github/actions/setup` together.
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
- `cargo deny check` (`deny.toml`, a `check.sh` step; `cargo-deny` 0.22.2
  locally and in CI) fails on a security advisory, a yanked crate, a
  license outside the allow list, a crate from an unknown source or a
  second version of a crate (`multiple-versions = "deny"`; `skip` lists
  the older versions in the tree today, so remove an entry when it
  goes). Fix an advisory by upgrading; ignore one only with a `reason` that says why it
  can't be reached and when the entry goes away. `cargo machete` (0.10.1,
  same step) fails on a dependency nothing uses.
- `.cargo/config.toml` sets `global-min-publish-age = "3 days"`: Cargo won't
  pick a crate version newer than that (a hijacked release is usually caught
  within days). `Cargo.lock` versions are unaffected; to take a fresh fix
  sooner, run that one update with
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`.
- Its `[env]` sets `RUST_MIN_STACK` to 8 MiB for whatever cargo runs
  (tests, coverage): unoptimized request handling is deep, and debug builds
  of the state-machine tests need about 3 MiB. Boxing their futures doesn't
  help (the depth is in the poll chain); binaries started directly, like
  the e2e server, keep the 2 MiB default.
- Actions are pinned to release commit SHAs (Nov 24: checkout v7.0.1,
  setup-node v7.1.0, upload-artifact v7.0.2, rust-cache v2.9.3,
  install-action v2.90.11). Dependabot (`.github/dependabot.yml`, 3-day
  cooldown) opens weekly PRs for actions, cargo and npm.

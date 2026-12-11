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
  major. To upgrade, change both together. `check.sh` and
  `check-summary.sh` put the newest nvm install of that major first on
  `PATH` (`scripts/pinned-node.sh`), because tool shells here find an older
  Node in `/usr/local/bin` first. Every Playwright config stops at once on
  another major (`requirePinnedNode`, `e2e/support/environment.ts`), naming
  the fix, rather than failing later on `stripe-stub.ts`.
- The Topcoat CLI is `cargo install topcoat-cli --version 0.12.1` (it uses
  the crate's own lockfile); after upgrading it, restart `topcoat dev`.
- `sqlx-cli` is 0.9.0 locally and in CI, or CI's `.sqlx` check fails on
  regenerated files. Bump either CLI locally and in the `tool:` line of
  `.github/actions/setup` together.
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
  help (the depth is in the poll chain). Binaries started directly keep
  the 2 MiB default, so the e2e server's entry in `e2e/playwright.config.ts`
  sets `RUST_MIN_STACK` too (the explore server reuses that entry);
  without it the debug server overflows its stack under load.
- Its `runner` (`scripts/test_runner.py`) runs a worktree's Rust tests on
  the worktree's own Postgres server: `worktrees.md`.
- CI jobs, its Postgres and pinned actions: `ci.md`.

---
paths:
  - "clippy.toml"
  - "scripts/coverage.py"
  - ".cargo/mutants.toml"
  - "check.sh"
---

# Quality gates: panics, coverage, mutation testing

- Panics are denied by clippy (`[lints.clippy]` in `Cargo.toml`:
  `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`;
  `clippy.toml` allows them in tests). Return an error instead; where a
  panic is right (startup, a command-line tool, a value `Config` already
  validated) add `#[expect(clippy::…, reason = "…")]` on the function.
- Rust tests run under `cargo llvm-cov` (0.9.2, locally and in CI; needs
  the `llvm-tools` component) and `scripts/coverage.py` fails the check
  below its minimums for all Rust code, actions and queries (pages are
  covered by Playwright). Raise a minimum when coverage rises; lower one
  only with a reason.
- Mutation testing (`cargo-mutants` 27.1.0, `.cargo/mutants.toml`):
  `./check.sh --part mutants` breaks the listed security-critical files one
  small change at a time, in place, and fails when the tests miss one. Don't
  edit `src/` or run other checks meanwhile; the Stop hook (`check-rust.sh`)
  skips itself while `cargo-mutants` is running. About three hours, so it is
  not in the default check: CI runs it nightly and on manual runs as
  parallel shards (the `shard` matrix in `check.yml`; `--shard 0/4` … `3/4`,
  roughly 50 minutes each against a 90-minute timeout); add a matrix entry
  when a shard nears it. Fix a miss with a test; add to `exclude_re` only a
  change that can't alter behaviour, and add a file to `examine_globs` once
  its mutants are caught. Excluded today: `WorkspaceRole::grants` returning
  `true`, the same as the real code while `Owner` is the only role (remove
  the entry when a second role arrives).

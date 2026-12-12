---
name: check
description: Run the full ./check.sh (format, conventions, clippy, sqlx data, Rust tests, Playwright in three browsers) and get back only what failed. Use before calling work done, instead of running ./check.sh directly, so a long passing log never fills the context.
---

# Check

```sh
scripts/check-summary.sh
```

- `--changed` limits Playwright to Chromium and the specs for the changed areas
  (`scripts/changed_specs.py`; infrastructure changes run every spec) and skips the steps
  nothing changed can affect: dependencies without a Cargo change, script tests without a
  script change, Rust tests when no Rust-side file changed, Playwright when no spec matches.
  In a worktree "changed" means the whole branch since `origin/main` plus uncommitted files.
  `--quick` is `--changed` with the Rust tests run without coverage. `--lint` is only
  format, conventions, clippy and (when scripts changed) script tests. Use the flag
  `scripts/task_score.py` names; CI runs the full set after every push.
- With no flag, after lint and dependencies, the Rust side (sqlx data, Rust tests with
  coverage, the coverage minimums) and Playwright (e2e build, all three browsers) run side
  by side, the Rust side at lower priority (`nice -n 10`) so the browser tests' waits hold
  under the load, then the state machine report with browser results. Both sides run to
  the end, so a failure on each is reported with its own errors; Playwright failing alone
  is still rerun once. The flags and `--part` run their steps one after another.
- A whole run that passes (no flag, `--changed`, `--quick` or `--lint`; not `--part` or Playwright
  arguments) is recorded for `land.py` against exactly the files it checked. Editing a file
  while it runs voids it, except the `.sqlx/` data it regenerates (`landing.md`).
- `scripts/sqlx-prepare.sh` skips when the `.rs`, migration, Cargo and `.sqlx/` files and the
  database URL match its last run; a migration applied by hand without its file isn't seen.
- Passing prints the skipped steps and each step's time; quote the slowest when the check
  felt slow.
- Start the run without the flag only once edits have stopped: it takes minutes, and a file
  changed while it runs means running it again.
- Failed Playwright tests are rerun once. "passed after one rerun" lists the first-run failures
  as flaky or environment; mention them, but they don't block. "ENVIRONMENT FAILURE" means the
  browser or server didn't start: rerun later instead of debugging the code.
- Passing: one line with the test counts. Report it and stop.
- Failing: the step that failed, then only its errors. For Playwright, each failing test's
  error details from `e2e/test-results/*/error-context.md` and its screenshot path (open the
  screenshot with Read when the error is visual).
- The full log is in `target/check.log`; read a slice of it only when the summary isn't
  enough (`grep -n` for the test name first).
- It takes a few minutes; run it in the background and wait for the notification.
- After fixing, re-run the narrowest thing first (one spec with the `verify` skill, or
  `cargo test <name>`), then this skill again.

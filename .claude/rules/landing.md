---
paths:
  - "scripts/land.py"
  - "scripts/land_test.py"
  - "scripts/check_passes.py"
  - "scripts/check_passes_test.py"
  - "scripts/check-summary.sh"
  - "scripts/changed_specs.py"
  - "scripts/task_score.py"
---

# Landing on main

- `scripts/land.py` (the `commit` skill) is the only way work reaches
  `main`. In order, and every refusal lands nothing and leaves the branch as
  it was:
  1. Nothing uncommitted.
  2. It takes `<git common dir>/land.lock` (a waiting session says who holds
     it and gives up after 30 minutes) and fetches.
  3. A recorded check pass must cover the branch's tree, at the level
     `task_score.check_for` names from the branch's files (not the declared
     score: 70 and up asks the user anyway): `--lint` under 40, unless
     paused (`landing-log.md`). `--skip-check` (docs only,
     refused otherwise) skips this and the recheck.
  4. If `origin/main` moved: rebase with `--rebase-merges` (a conflict
     aborts), then recheck with `CHANGED_SINCE=origin/main`: light
     (`--quick --part lint,rust`: no Playwright; Rust tests only if the
     branch changed Rust-side files; `--lint` for a lint-level landing)
     when the two sides share no file and
     neither touches `BUILD`, else `--changed`. A red recheck resets the
     branch to before the rebase. A rebase that lands nothing afterwards
     (a rejected push) leaves a rebased tree with no pass of its own, so
     the next landing asks for a fresh check.
  5. Push `HEAD:main` (a fast-forward, so nothing is overwritten), name what
     landed meanwhile, fast-forward the main checkout, and run any new
     migration there: `topcoat dev` checks every query against the dev
     database while compiling. It logs the landing (`landing-log.md`).
- Check passes (`check_passes.py`): a whole `check-summary.sh` run (no flag,
  `--changed`, `--quick` or `--lint`; no `--part`, no Playwright arguments,
  `CHANGED_SINCE` unset or `origin/main`) snapshots the working tree before
  it starts (a temporary index, so untracked files count, ignored ones
  don't, and the real index is untouched) and, when it passes, records the
  level under that tree's hash in `<git common dir>/check-passes/`. A file
  edited during the run voids it, except the `.sqlx/` data the check
  regenerates. A lower pass never replaces a higher one; passes older than
  30 days are dropped.
- Keyed by tree, a pass counts in every worktree. A pass also covers a tree
  that differs only in `specs/*.md` (the user's choice, 2026-12-09): a
  spec build's full check, run in the builder's worktree, covers the merge
  commit that deletes the spec's `unbuilt:` line. Such spec edits land
  unchecked, conventions included; CI checks them.
- The core and build lists live once, in `changed_specs.py`: `CORE` (the
  server, config and authorization core), `BUILD` (what every page builds
  or runs with) and `EVERY_STEP` (what decides the check). `task_score.py`
  always asks for `CORE` and `EVERY_STEP`; `land.py`'s `BUILD` is all three
  plus `deny.toml` and the state machine rules; `--changed` runs every spec
  for `CORE` and `BUILD`, except an area with its own specs in `AREAS`.

---
paths:
  - "scripts/landings.py"
  - "scripts/landings_test.py"
  - "scripts/follow_ci.py"
  - "scripts/follow_ci_test.py"
---

# Landing log and CI after landing

- `land.py` adds a row per landing to `<git common dir>/landings.jsonl`
  (local: never committed, never in the app's database): sha, base
  (`origin/main` before the push), worktree, subject, score from the files,
  check level, minutes from the worktree's creation to landed, minutes in
  check runs, seconds waiting for the land lock and the recheck, whether
  it's a revert, then CI's result. `check-summary.sh` logs every run's time
  to `check-runs.jsonl` beside it.
- Scores under 40 land on `check-summary.sh --lint` (format, conventions,
  clippy; script tests when scripts changed) plus the session's own test:
  the failing test first, `verify` for a page (the user's decision,
  2026-12-10). CI runs everything after landing.
- Tripwire: when 2 of the last 10 landings scored under 40 (reverts aside)
  turned CI red, `land.py` asks for `--changed` instead until they roll out
  of the window. A branch of reverts only (every subject "Revert …") is exempt.
- `scripts/follow_ci.py <sha>` (the `commit` skill, in the background) waits
  for that push's CI run, reruns failed jobs once (a pass is recorded as
  flaky) and records the result. A still-red landing is reverted when it
  landed on `--lint`, isn't a revert and its base's run was green: in its
  own worktree (`.claude/worktrees/revert-<sha>`), `--lint`, `land.py`,
  then the worktree goes. Anything else red is reported, to fix forward.
  `--all` (the nightly job) does the same for every row still without a
  result after 30 minutes.
- `scripts/landings.py summary [days]` (the `status` skill) reads it:
  landings per band, median minutes, waiting, CI after landing, and
  whether lint-only landing is paused. A workflow change names the number
  it should move.

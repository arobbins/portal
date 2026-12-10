---
paths:
  - "scripts/tail_worktrees.py"
  - "scripts/tail_worktrees_test.py"
---

# Worktree board

- `scripts/tail_worktrees.py` is a full-screen board (alternate screen,
  redrawn every second so the clock and a working row's time spent tick;
  optional argument: seconds between polls). One row per
  worktree, named by its session's title cut after 20 characters (the
  worktree's name when there is none): status, commits to land, uncommitted
  files, last change (newest uncommitted edit or commit to land) and time
  spent. Recent events (edits, commits, checks, landings on `main`), named
  the same way when they happen, fill the rest. Piped, it prints the table
  once. `NO_COLOR` turns colour off.
- Status, first match wins: missing (git can't read it; the row keeps its
  last state), then checking / landing / waiting to land (from `ps` and
  `land.lock`), then the session. A `claude` process whose cwd is the
  worktree is a session; none is "no session".
- The session's transcript is the newest `*.jsonl` in
  `~/.claude/projects/<worktree path, non-alphanumerics as ->/` (sessions that
  enter a worktree move theirs there). Its tail gives the title
  (`customTitle`, else `aiTitle`) and the turn: a `system` `turn_duration` or
  `stop_hook_summary`, an interrupt, a local command's output, or an
  `AskUserQuestion` / `ExitPlanMode` call is "needs input"; any other user or
  assistant entry is "working". A pending permission prompt still reads as
  working: the transcript doesn't record it.
- Time spent is Claude's working time: every `turn_duration` `durationMs` in
  all the worktree's transcripts, plus, while the status is working, the time
  since the latest transcript's running turn started (its first working entry
  after the last waiting one), shown to the second (`4m 07s`, `1h 02m 03s`).
  Each row keeps every transcript's offset (`reads`), so a poll parses only
  new, complete lines, and starts over when a file shrinks.
- Events come from comparing two snapshots (`events`); every git call passes
  `--no-optional-locks` so the board never takes another session's index lock.

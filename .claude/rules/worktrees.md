---
paths:
  - "scripts/land.py"
  - "scripts/land_test.py"
  - "scripts/worktree-setup.sh"
  - "scripts/worktree_fixture.py"
  - "scripts/worktree_guard_test.py"
  - ".claude/hooks/worktree-guard.sh"
  - ".claude/hooks/worktree-ready.sh"
  - ".claude/hooks/session-context.sh"
  - "scripts/test_runner.py"
  - "scripts/test_runner_test.py"
  - ".cargo/config.toml"
---

# Parallel sessions and worktrees

- Every change happens in a git worktree under `.claude/worktrees/`. The main
  checkout only receives landed work and runs `topcoat dev` on :3000.
  `worktree-guard.sh` (PreToolUse) blocks Claude's Write/Edit there (ignored
  files excepted), any git write aimed at it (`-C` included), formatters and
  `sqlx-prepare`. In a worktree it blocks `topcoat dev` and sqlx against
  `.env`'s dev database; anywhere, pushing to `main` by hand. It is a guard
  against accidents, not a sandbox: other shell writes (`sed -i`, `>`, `cp`)
  pass, so never use them on the main checkout, and it lets everything
  through when `git` or `jq` fails. `CLAUDE_ALLOW_MAIN_EDITS=1 claude` turns it off for a
  session (the user's call, never Claude's).
- A session starts anywhere (`claude` in a new tab) and calls `EnterWorktree`
  before its first change. `worktree-ready.sh` (PostToolUse) then runs
  `scripts/worktree-setup.sh`: it clones the main checkout's build cache
  (APFS, about 40 s), relinks `e2e/node_modules`, creates the compile
  database and prints the worktree's database and e2e port. `claude -w
  <name>` sessions get the same from `session-context.sh`.
- Hooks find the session's checkout from their input's `cwd`:
  `CLAUDE_PROJECT_DIR` stays the main checkout after `EnterWorktree`.
- `scripts/land.py` (the `commit` skill) lands one session at a time: it
  takes `<git common dir>/land.lock` (a waiting session says who holds it
  and gives up after 30 minutes), fetches, and if `origin/main` moved, rebases with `--rebase-merges` (a
  conflict aborts and lands nothing) and rechecks with
  `CHANGED_SINCE=origin/main`: `--quick --part lint,rust` (no Playwright;
  Rust tests only if the branch changed Rust-side files) when the branch and
  the new commits share no file and neither touches the
  build or core (`BUILD`), else `--changed`; a red recheck resets the branch to before the rebase, so the
  next landing checks again. It names what landed meanwhile. Then it pushes `HEAD:main` and fast-forwards the main
  checkout, or says why it couldn't. When the landed commits add a migration it
  runs it there too: `topcoat dev` checks every query against the dev database
  while compiling, so it can't build until the database has the new schema.
  `--skip-check` is for docs only (refused otherwise).
- After landing, the `commit` skill removes the worktree (`ExitWorktree` with
  `remove`) unless the user keeps it for a next task (land rebases again).
  Its scratch databases are dropped automatically (`e2e-server.md`).
- `scripts/tail_worktrees.py` shows every worktree live (`worktree-board.md`).
- Claude Code refuses git commands aimed outside the session's worktree,
  subagents included. Review uncommitted main-checkout changes from a
  session that hasn't entered a worktree.
- Rust tests share one Postgres: `#[sqlx::test]` names each test's database
  after the test alone, so two checkouts running the same test drop each
  other's. `scripts/test_runner.py` (cargo's `runner`) holds
  `<git common dir>/sqlx-test.lock` while a test binary runs; another
  checkout's tests wait and say so. Other binaries pass straight through.
- CPU: each worktree compiles in its own `target/`, and its e2e run uses 25%
  of the cores. Two or three worktrees building at once is comfortable;
  spec builders stay at two.

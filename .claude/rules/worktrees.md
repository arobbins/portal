---
paths:
  - "scripts/worktree-setup.sh"
  - "scripts/worktree_setup_test.py"
  - "scripts/worktree_fixture.py"
  - "scripts/worktree_guard_test.py"
  - ".claude/hooks/worktree-guard.sh"
  - ".claude/hooks/heredoc-text.awk"
  - ".claude/hooks/worktree-ready.sh"
  - ".claude/hooks/session-context.sh"
  - "scripts/test_runner.py"
  - "scripts/test_runner_test.py"
  - "scripts/worktree_postgres.py"
  - "scripts/worktree_postgres_test.py"
  - ".cargo/config.toml"
---

# Parallel sessions and worktrees

- Every change happens in a git worktree under `.claude/worktrees/`. The main
  checkout only receives landed work and runs `topcoat dev` on :3000.
  `worktree-guard.sh` (PreToolUse) blocks Claude's Write/Edit there (ignored
  files excepted), any git write aimed at it (`-C` included), formatters
  (except one plain `cargo fmt` naming an absolute `--manifest-path` in
  another repository), and `sqlx-prepare`. In a worktree it blocks `topcoat dev` and sqlx against
  `.env`'s dev database; anywhere, pushing to `main` by hand. It skips a
  quoted heredoc's text only when it goes straight to `git [-C path]
  commit` (also `-m "$(cat <<'EOF'…)"`), `gh pr|issue|api|release` or
  `python3 scripts/<name>.py`, with no pipe or file output
  (`heredoc-text.awk`; unsure means checked). It is a guard
  against accidents, not a sandbox: other shell writes (`sed -i`, `>`, `cp`)
  pass, so never use them on the main checkout, and it lets everything
  through when `git` or `jq` fails. `CLAUDE_ALLOW_MAIN_EDITS=1 claude` turns it off for a
  session (the user's call, never Claude's).
- A session starts anywhere (`claude` in a new tab) and calls `EnterWorktree`
  before its first change. `worktree-ready.sh` (PostToolUse) then runs
  `scripts/worktree-setup.sh`: it copies `.worktreeinclude` paths the
  worktree lacks from the main checkout (for a plain `git worktree add`),
  clones the build cache (APFS, about 40 s), relinks `e2e/node_modules`,
  creates the compile database and prints the worktree's database and e2e
  port. `claude -w <name>` sessions get the same from `session-context.sh`.
- Hooks find the session's checkout from their input's `cwd`:
  `CLAUDE_PROJECT_DIR` stays the main checkout after `EnterWorktree`.
- `scripts/land.py` (the `commit` skill) lands one session at a time, only
  with a check pass covering exactly what it lands (`landing.md`).
- After landing, the `commit` skill removes the worktree (`ExitWorktree` with
  `remove`) unless the user keeps it for a next task (land rebases again).
  Its scratch databases are dropped automatically (`e2e-server.md`).
- `tui worktrees` shows every worktree live (its source is in
  `~/_www/webserver/tuis/worktrees`, its own repository).
- Claude Code refuses git commands aimed outside the session's worktree,
  subagents included. Review uncommitted main-checkout changes from a
  session that hasn't entered a worktree.
- Rust tests in a worktree run on its own Postgres server: `#[sqlx::test]`
  names each test's database after the test alone, so checkouts sharing a
  server drop each other's. `scripts/test_runner.py` (cargo's `runner`)
  points every test binary at `scripts/worktree_postgres.py`'s server,
  made on first use in `target/postgres` (about 1 s: the newest
  `/Library/PostgreSQL/N`, `--locale=C`, fsync off, a free port from 15433)
  with `.env`'s role and password as a non-superuser that can create
  databases, like CI's. Every login needs a password (`postgres`'s is random
  and thrown away). A server that won't start fails the tests rather than
  share. The
  main checkout's tests, compile databases and e2e databases stay on the
  shared server. `worktree-removed.sh` stops it; a worktree removed any
  other way stops its own within a minute (Postgres shuts down when its
  data folder goes).
- CPU: each worktree compiles in its own `target/`, and its e2e run uses 25%
  of the cores. Two or three worktrees building at once is comfortable;
  spec builders stay at two.

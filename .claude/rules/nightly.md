---
paths:
  - "scripts/nightly.sh"
  - "scripts/nightly-install.sh"
  - "scripts/nightly_test.py"
  - ".claude/skills/nightly/SKILL.md"
---

# The nightly job

- `scripts/nightly-install.sh` (run once, from the main checkout) installs a
  launchd job, `~/Library/LaunchAgents/dev.webserver.nightly.plist`, that
  runs `scripts/nightly.sh` at 03:00 through a login shell (at the next
  wake if the Mac slept). Run it again after moving the checkout;
  `launchctl bootout gui/$(id -u)/dev.webserver.nightly` stops it.
- `nightly.sh` works in the main checkout's git directory, `<git common
  dir>/nightly/` (log `<date>.log`, report `<date>.md`), one run at a time
  (a `running` folder older than 12 hours is a crash and is cleared):
  1. `scripts/follow_ci.py --all`: CI results for landings without one, and
     reverts of red lint-only landings (`landing-log.md`).
  2. Mutation testing (`./check.sh --part mutants`, about three hours) in a
     detached worktree, only when `src/` or `.cargo/mutants.toml` changed
     since the last clean run (`mutants.sha`); setup's output and misses go to
     `<date>-mutants.log`.
  3. `claude -p --permission-mode auto --worktree nightly-<date>` runs the
     `nightly` skill: fixes scoring under 40 land on evidence, at most five;
     the rest is reported (the user's decision, 2026-12-10). `land.py`
     refuses anything scored 40 or more from a `nightly-*` worktree.
     It signs in with a `claude setup-token` token kept in the login
     keychain (generic password, account `$USER`, service
     `claude-nightly`), read inside this step and exported as
     `CLAUDE_CODE_OAUTH_TOKEN` in a subshell for `claude` alone; without
     the item the log says so and the normal sign-in is used. The login
     keychain must be unlocked at 03:00 (the default while signed in; a
     keychain set to lock on sleep can stall the read on an unlock prompt).
     Renew the token when it expires: `claude setup-token`, then `security
     add-generic-password -U -a "$USER" -s claude-nightly -w` (it prompts
     for the token). Never put it in `.env`, the repo, a shell profile or
     the plist, and never print it.
- The main checkout's session start prints the newest report from the last
  two days (its `Summary:` line) so the session can offer to go through it.

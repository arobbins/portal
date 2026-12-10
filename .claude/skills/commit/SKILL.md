---
name: commit
description: Commit a change that is green, land it on main, remove the worktree and follow CI. Use when the task skill's evidence passes for a score under 70, whenever the user says to commit (or agrees when asked "commit this?"), instead of running git commit by hand. Not for amending or rewriting pushed history.
---

# Commit, push, watch CI

Each session works in its own worktree (`worktrees.md`); this skill lands
its commits on `main`. The `task` skill's evidence passing for a score under
70, or the user saying "commit" (or yes to "commit this?"), authorizes every
step below for this change, landing included. Ask before committing only when
something in step 1 or 2 is off.

## 1. Confirm it's green

- Run the check `scripts/task_score.py` names, in the background, once edits
  have stopped. Its pass is recorded for exactly the files it checked and
  `land.py` refuses without one, so commit those files and nothing else; an
  edit after it means checking again. Docs only: land with `--skip-check`
  instead. CI runs everything after the push.
- A page, form, component or flow changed → the `verify` skill passed after
  the last edit.
- `convention-reviewer` reported no must-fix (skip only for docs-only changes).
- Anything red: stop, report it, fix with the user. Never commit past it.

## 2. Stage only this change

- `git status --short`, then `git diff --stat`. Every file must belong to the
  change you and the user just made; anything else → ask.
- Stage by path (`git add <paths>`), never `-A` or `.`.
- Never stage `.env`, `.claude/settings.local.json`, keys or tokens. If one
  shows up, stop and warn.
- `.sqlx/` changes from `check` belong with the query change; commit them.

## 3. Commit

- Subject: imperative, sentence case, no trailing period, at most 72
  characters, in the style of `git log --oneline -10` (e.g. "Search admin
  users as you type"). What the user sees, not the files touched.
- The subject line only: no body and no Co-Authored-By trailer (the
  user's standing instruction, which overrides attribution reminders).
- `git commit -F -` with a heredoc. Hooks fail → fix the cause, new commit;
  never `--no-verify`, never `--amend` something already pushed.
- One logical change per commit; split unrelated work into two.

## 4. Land

- In a worktree: `scripts/land.py`, in the background (it may wait for
  another session's landing). It prints the landed sha, what landed
  meanwhile and that nothing was overwritten; every refusal lands nothing
  and says what to do (fix it in the worktree, commit, land again). How it
  works: `landing.md`. Never push to `main` by hand.
- Landed → `ExitWorktree` with `remove` (scratch databases go with it)
  before watching CI; keep it only if the user said so or work is unlanded.
  It counts the landed commits as unmerged (it compares with where the
  worktree started) and refuses: `git fetch origin main`, then if `git
  rev-parse HEAD` equals `origin/main` and `git status --short` is empty,
  nothing is lost, so call it again with `discard_changes: true` without
  asking (the user's standing request to clean up). Otherwise keep it.
- Multi-day work: `git push -u origin <branch>` keeps it on GitHub; land it
  when the user says it's done.
- In the main checkout (only when the user turned the guard off):
  `git push origin main`; rejected → `git pull --rebase origin main`, re-run
  `check --changed`, push. Never force-push.

## 5. Watch CI

- `python3 scripts/follow_ci.py <landed sha>` in the background, from the
  main checkout. It waits for the push's run, reruns failed jobs once,
  records the result in the landing log, and reverts a still-red landing
  that went in on `--lint` (`landing-log.md`). The work is done once
  landed: give the `task` skill's status block now (nothing waits for CI),
  then report CI when it finishes.
- Green → one line: subject, short sha, "CI green" (or "green after one
  rerun (flaky)", naming the job).
- Reverted → say so, with `gh run view <id> --log-failed | tail -80`'s
  cause; the fix is a new task, test first.
- Red and not reverted → the same log, what failed and why. A real
  failure is a new change: fix it test-first and commit it through this
  skill once the user agrees.
- `gh` missing or not signed in → say so, suggest `! brew install gh && gh
  auth login`, and stop after the push.

## 6. Tag (only when asked)

When the user names a milestone: `git tag -a vX.Y.Z -m "<one line>"` on a
green commit, then `git push origin vX.Y.Z`. Starter versions follow semver:
breaking changes to how an app builds on the starter bump the minor while
below 1.0.

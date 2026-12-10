---
name: nightly
description: The unattended nightly cleanup that scripts/nightly.sh starts at 03:00 in its own worktree. Finds drift (stale rules, clean-code findings, flaky tests, missed mutants, red landings), fixes what scores under 40 and lands it on evidence, and writes a report for the next session. Use only when scripts/nightly.sh runs it or the user asks to run the nightly pass now.
---

# Nightly cleanup

You run alone: nobody answers questions. Fix what is small and certain, report
everything else. The user decided (2026-12-10): fixes scoring under 40 land
through the usual evidence; anything 40 or more, or needing a decision, goes in
the report only.

## 1. Gather (read-only)

Let `N` be `$(git rev-parse --path-format=absolute --git-common-dir)/nightly`.

- `N/<today>.log`: what `nightly.sh` did before you (CI after landing, mutants).
- `N/<today>-mutants.log` if present: missed mutants.
- `python3 scripts/landings.py summary`: red landings not reverted, a paused
  lint-only landing.
- `python3 scripts/status.py`: flaky tests in the last CI runs, conventions debt.
- Rule files: every `paths` glob in `.claude/rules/*.md` that matches no file,
  and every script, skill or file a rule names that no longer exists.
- The `clean-code-audit` skill's measure step only (no score, no ratchet).
- The newest earlier `N/*.md`: skip what it already reported unchanged.

## 2. Fix what scores under 40

For each finding, score it with the `task` skill's table and
`scripts/task_score.py`. Under 40 and contained (a stale path in a rule's text,
a test for a missed mutant, a flaky wait, a small clean-code fix): fix it
through the `task` skill in this worktree, one finding per commit, and land
each with the `commit` skill before the next (keep the worktree between them).
At most five landings a night. Anything that touches `.claude/`, `scripts/`,
`CLAUDE.md`, specs or scenarios scores 70 or more: report it, never land it.
Never weaken a check, skip a test or edit a scenario to make something pass.

## 3. Report

Write `N/<today>.md`. Its first line is the one the next session shows:

```
Summary: <n> fixed and landed; <m> need you.
```

Then: each landed fix (short sha, subject, why); each finding that needs the
user (score, evidence with file:line, the fix you'd make, as a question with
options); what ran and how long. No secrets, emails or tokens.

Finally `ExitWorktree` with `remove` once everything is landed (keep it, and
say so in the report, if anything is unlanded).

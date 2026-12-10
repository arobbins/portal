---
name: task
description: The entry point for every change the user asks for (bug fix, wording, styling, feature, refactor, workflow): score it 1-100, ask the questions that change what gets built, run the checks the score calls for, and land it without asking when the evidence passes. Use before any other skill when work will change files; not for questions that change nothing.
---

# Task: score, build, prove, land

The score decides how much process a change gets, so a button label lands in
minutes and a token change gets the full check and the user's go-ahead.

## 1. Score it before the first edit

Say the score and one line of why in your first reply ("Score 6: one label on
the sign-in page"), then `EnterWorktree`.

| Score | Anchors in this app |
| --- | --- |
| 1-9 | a label, a colour, spacing, a typo, docs, a browser test alone |
| 10-39 | a contained bug fix, a validation message, page logic, a flaky test |
| 40-69 | a new capability, a change other features feel, a refactor, anything a spec's rules cover |
| 70-100 | auth, sessions, tokens, passkeys, two-factor, OAuth or billing logic; migrations, dependencies, CI, hooks; skills, rules or CLAUDE.md |

Within a band, go higher for more files or areas, more users affected, and
anything harder to undo. A change that contradicts a project rule (CLAUDE.md
wording, a spec) gets one question before you start, whatever its score.

`python3 scripts/task_score.py <score>` turns the score into the band's process
and raises it, never lowers it, from the files actually changed: logic in a
security-sensitive feature (on its pages too, when the changed lines touch a
procedure, session, token or action), migrations, CI, scripts or workflow
files make it at least 70; specs or scenarios 40; any code 10. Run it whenever the change grows, and
always before landing. A raised score means the higher band's checks, not a
question. A final 70 that comes only from workflow files (skills, rules,
hooks, scripts) still asks before landing, but its check is `--changed`: the
full check's extra steps can't see those files. Declaring above 70, or
changing `check.sh`, `check-summary.sh` or `changed_specs.py` (they decide
what `--changed` runs), keeps the full check.

## 2. Ask what changes the result, when it comes up

- Questions whose answer changes what gets built: ask at once with
  `AskUserQuestion`, 2-4 options, the recommended one first with "(Recommended)".
  1-9 usually needs none; 10-39 a few; 40 and up is the `new-spec` interview.
- Never ask what the code, a spec, a rule or `recall` already answers.
- Mid-session, a fact that changes the result is asked then; doubts about
  whether the result is good enough wait for the end, with the evidence.

## 3. Build and check the band's way

Follow CLAUDE.md's steps and the matching skills; the band from
`task_score.py` names the check (`check-summary.sh --quick`, `--changed`, or no
flag) and whether `convention-reviewer`, `verify` and `security-review` run.

## 4. The evidence for landing without asking

Land without asking only when every line holds:

- `task_score.py`'s final score is under 70.
- The band's check passed after the last edit (a test that passed only on a
  rerun is named, not hidden).
- A behaviour change has a test that failed before the fix and passes now.
- A page, form or component change passed `verify`; show the screenshots.
- `convention-reviewer` reported no must-fix (skip it only for docs-only changes).
- No spec or scenario changed outside a `new-spec` the user approved, and it
  isn't a spec-builder build: those always ask (`spec-builds.md`).
- Every changed file belongs to this task, and no question is open.

If a line fails, don't land: name it, show the evidence, and ask with
multiple choice (fix it first, land anyway, keep the worktree for later).

## 5. Land and clean up

The `commit` skill commits and runs `scripts/land.py`. Once it prints "Landed",
remove the worktree (`ExitWorktree` with `remove`; the user's standing
request; the `commit` skill says how to answer its "unmerged commit"
refusal once the work is on `origin/main`), then follow CI from the main checkout in the background. Keep the
worktree only when work is unlanded, landing failed, or the user said so.

## 6. Status, every time

At each milestone (checks started and finished, landing, landed) and in the
last message, end with this block, filled from `land.py`'s output:

```
Landed: yes, <sha> on main | no: <why>
Waiting on: nothing | <what, about how long>
Other sessions: <n> commits landed meanwhile; files in common: none | <files> | n/a (main hadn't moved); nothing overwritten
Worktree: removed | kept (<why>)
Needs you: nothing | <the question>
```

CI runs once per push to `main` (never per rebase) and nothing waits for it,
so "Waiting on" leaves it out; when it finishes, one line if green, the
failure if red.

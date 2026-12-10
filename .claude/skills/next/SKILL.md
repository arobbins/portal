---
name: next
description: The worker loop for the work queue. Claims the next ready item (scripts/work_queue.py), builds it in its own worktree through the task skill, lands it when its evidence allows, parks anything that needs the user, and repeats; with nothing ready it waits in the background. Use when a worker tab starts (scripts/workers.sh runs /next) or the user says "next" or "work the queue".
---

# Next: the worker loop

Nobody is watching this tab. What the user decided is in the item: the
brief, its answers and its spec. A question they don't answer is parked
(step 4), never guessed and never asked here. Each item starts fresh: carry
nothing over from the previous one.

The tab's name tells the user what this worker is doing; Rex shows it over
Claude's own title. Set it with `[ -z "$REX_BLOCK" ] || rex window rename
"<name>"`: `Waiting` while idle, `#<id> <two or three words>` while building.

## 1. Claim

From the main checkout (`ExitWorktree` with `keep` first if you are in one):
`python3 scripts/work_queue.py claim`.

- It prints the item as JSON: go to step 2.
- "Nothing ready: …" (exit 1): name the tab `Waiting`, run `python3
  scripts/work_queue.py wait` in the background and end the turn with
  "Waiting for work (<its counts>)". When it exits 0, claim again; when it
  gives up (exit 1), stop and say so.

## 2. Enter its worktree

- `worktree` is set (the item was parked or its worker died): `EnterWorktree`
  with that `path`, then read `git log --oneline origin/main..HEAD` and
  `git status --short` to see where it stood; `answers` holds what the user
  decided since.
- Otherwise `EnterWorktree` with name `q<id>-<two or three words>`, then
  `python3 scripts/work_queue.py worktree <id> <its path>`.

Then name the tab `#<id> <words>`: the words after `q<id>-` in the
worktree's directory name, in sentence case (`q3-shrink-components` is
`#3 Shrink components`), or the title in two or three words if it has none.

## 3. Build it

Follow the `task` skill with the item as the user's request. Its `score` is
the starting score (`task_score.py` raises it, never lowers it); the brief
and answers are the user's decisions, so the questions step is done.

- `spec` set: the `new-spec` skill's "Full build", starting from spawning the
  `spec-builder` (the approval commit already landed). The queue lets at
  most two spec builds run at once.
- A check fails: fix the cause. If the fix needs a decision, park it.

## 4. Park what needs the user

Park when a decision the item doesn't hold would change the result, when the
`task` skill's evidence (§4) says to ask (a final score of 70 or more, a spec
build, a red check that needs a call), or when `land.py` refuses with
something only the user can settle.

1. Leave the work in the worktree, uncommitted or committed; don't land it.
2. `python3 scripts/work_queue.py park <id>` with, on stdin,
   `{"question": "...", "options": ["... (Recommended)", "..."], "why": "..."}`:
   one self-contained question naming the item, 2-4 options with the
   recommended one first, and in `why` what you found (file:line, the
   evidence, the check's result). To ask for landing: "Land #<id> <title>?"
   with "Land it (Recommended)", "Keep it for a look", "Drop it (discards
   <n> commits and <m> files in <worktree>)".
3. `ExitWorktree` with `keep`, then step 1.

## 5. Land

When every line of the `task` skill's evidence (§4) holds, land with the
`commit` skill (commit, `scripts/land.py`). A "Land it" answer settles only
the score-70 and spec-build question: the check, `verify` and
`convention-reviewer` lines still hold, and one that fails is parked again.
Then:

1. `python3 scripts/work_queue.py done <id> <landed sha>`. If it refuses (the
   user released the item meanwhile), say so in the tab with its message and
   go on: the work is landed either way.
2. Remove the worktree. Made in step 2 by name: `ExitWorktree` with `remove`
   (the `commit` skill's answer to its "unmerged commits" refusal applies).
   Entered by `path` (`ExitWorktree` won't remove those): note its branch
   (`git -C <path> branch --show-current`), `ExitWorktree` with `keep`, then
   from the main checkout `git fetch origin main`, and only if `git -C <path>
   merge-base --is-ancestor HEAD origin/main` succeeds and `git -C <path>
   status --short` is empty: `python3 scripts/worktree_postgres.py stop
   <path>`, `git worktree remove <path>`, `git branch -d <branch>` (never
   `-D`). Otherwise keep it and say why in the tab.
3. Follow CI in the background (`commit` skill, step 5) and go to step 1
   without waiting for it. A revert it reports is a new item for intake, not
   for you.

Between items, one line in the tab: "#3 <title>: landed abc1234" or "#3
<title>: parked: <question>".

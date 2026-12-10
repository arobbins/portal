---
name: intake
description: Take a batch of changes (usually 5-10) in one sitting and queue them for worker sessions. Answers the queue's parked questions first, scores each item, asks every question that changes what gets built, runs the new-spec interview for items scoring 40 or more, then adds each to the work queue (scripts/work_queue.py) and tops up the workers. Use when the user lists several things to build, says "queue this", "intake" or "add to the queue", or asks to answer the queue's parked questions.
---

# Intake

Every decision gets made here, while the user is present, so the workers
(`next` skill) build without asking. A worker sees only what you queue: the
brief, the answers and the spec, never this conversation.

## 1. Parked questions first

`python3 scripts/work_queue.py questions` lists the items waiting on the user.
Ask each one's `question` with its `options` (`AskUserQuestion`, up to four
per call), naming the item and saying in one line what the worker found
(`question.why`). Record each answer:

- `python3 scripts/work_queue.py answer <id> "<the option, or the user's words>"`:
  the item is ready again and its worker carries on from its kept worktree.
  "Land it" lets the worker land a 70+ item.
- "Drop it": `python3 scripts/work_queue.py drop <id> "<why>"`. Its option
  named what the worktree holds, so choosing it discards that: from the main
  checkout, `python3 scripts/worktree_postgres.py stop <path>`, `git worktree
  remove --force <path>` and `git branch -D <its branch>` (read it first with
  `git -C <path> branch --show-current`). A parked question whose drop option
  didn't name the work: show `git -C <path> log --oneline origin/main..HEAD`
  and `status --short` and ask once before removing.

## 2. Take the list

Ask for the list if the user hasn't given it. One item per change the `task`
skill would score on its own: split an item that mixes concerns, merge
duplicates, and check `python3 scripts/work_queue.py list` for overlap with
open items (overlap → `after`, or fold it into the open item's answers only
if it hasn't been claimed).

## 3. Score and ask, item by item

- Score with the `task` skill's table and say it ("#2, score 12: one label on
  the sign-in page"). A change that contradicts a project rule gets its
  question now.
- Read before asking (code, specs, rules, `recall`); never ask what they answer.
- Questions that change what gets built: rounds of up to four, across items,
  recommended option first. The rubber-stamp check from `new-spec` applies to
  the whole sitting.
- An item that builds on another gets `after: [<id>]`; order matters only
  there, otherwise the queue runs first in, first out.

## 4. Score 40 or more: the spec now

Run the `new-spec` skill for the item (its interview, scenario writer and
final question) in its own worktree. On approval, land the approval commit as
its "After approval" step 1 says, `ExitWorktree` with `remove`, and stop
there: queue the item with `"spec": "specs/<capability>.md"`; a worker spawns
the builder. The UI-only path and small changes to an approved spec are built
by a worker too: queue them without a spec, with the decisions in the brief.

## 5. Queue it

The brief says what to build and where (pages, files if known), the test that
proves it, every decision made, and what not to touch. Title: imperative,
sentence case, at most 72 characters (it becomes the commit subject).

```
python3 scripts/work_queue.py add <<'EOF'
{"title": "Rename Save to Save changes on the profile card", "score": 12,
 "brief": "...", "answers": [{"question": "...", "answer": "..."}],
 "after": [], "spec": null}
EOF
```

Nothing secret in a brief (tokens, passwords, personal data): the queue is a
plain file in the git directory.

## 6. Start the workers

Show `python3 scripts/work_queue.py list`, then run `scripts/workers.sh`
(2 by default, 3 at most; it tops up, so running workers count). Each is a
Rex tab running `/next`; waiting workers pick up new items by themselves.
End with the list and what needs the user later (70+ items and spec builds
ask before landing; their questions come back here).

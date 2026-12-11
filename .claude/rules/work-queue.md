---
paths:
  - "scripts/work_queue.py"
  - "scripts/work_queue_test.py"
  - "scripts/workers.sh"
  - "scripts/workers_test.py"
  - ".claude/skills/intake/SKILL.md"
  - ".claude/skills/next/SKILL.md"
---

# The work queue

The user's decisions (2026-12-10): a local queue, worker sessions in visible
Rex tabs, a question a worker can't settle is parked (the worker takes the
next item), items scoring 40 or more get their spec interview during
intake, and each worker's tab is named for its item (`#3 Shrink
components`) or `Waiting`.

- `scripts/work_queue.py` keeps `<git common dir>/queue.jsonl` (local, never
  committed; nothing secret goes in it), rewritten whole under
  `queue.lock`. An item: id, title, score, brief, answers, optional spec and
  `after` (ids that must be done or dropped first), status, and the worker's
  worktree once it has one. It is named `work_queue` because a `queue.py`
  in `scripts/` would shadow Python's own `queue` module.
- Statuses: ready → claimed → done; claimed → needs you (parked, with one
  question and its options) → ready once answered (`answer` adds it to the
  item's answers); anything open → dropped; `release` puts a claimed item
  back. Transitions live only in `work_queue.py`.
- `claim` takes the oldest ready item not waiting on another, at most two
  spec builds at once (`new-spec`: builders stay at two). The worker is the
  `claude` process above the script, named by pid and start time
  (`ps -o lstart`), so a reused pid isn't it; a claim whose worker is gone is
  ready again, its worktree kept, so the next worker carries on there. A
  claimed item can't be dropped (park or release it first). A refused change
  leaves the file as it was.
- `wait` polls every 30 seconds (12 hours at most) until something can be
  claimed; a worker runs it in the background, so waiting costs no turns.
- The `intake` skill (one sitting with the user) answers parked questions,
  then scores, asks and queues the new items; `scripts/workers.sh [1-3]`
  (default 2) tops the Rex tabs up to that many, each an interactive
  `claude --permission-mode auto /next` in the main checkout (counted from
  `ps` by that exact command line, so shell wrappers don't count), started
  by `rex run --interactive` so it reads `~/.zshrc` like the user's terminal
  (nvm's pinned Node before `/usr/local/bin`). The `next` skill claims,
  builds through the `task` skill, lands under 70 on evidence, parks the
  rest (70+ and spec builds ask "Land it?"), and loops. It renames its tab (`rex window rename`) at each claim, using
  the worktree's words, and before each wait.
- Session start in the main checkout shows the open counts;
  `scripts/status.py` lists open items under Delivery.

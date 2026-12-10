---
name: new-spec
description: Interview the user hard about a capability, then draft its spec (specs/<capability>.md, status draft) and its acceptance scenarios (prose in the spec, Playwright in e2e/scenarios/) for them to approve before anything is built. Use before building any new capability, before a behaviour change with consequences elsewhere or a refactor (a simple, contained fix is made directly), and to capture an unspecced feature the first time it changes. Also runs the UI-only path (build on main first, then spec and scenarios) for changes the user confirms as UI-only.
---

# New spec

A spec records decisions the user made about one **capability**: one thing a user can
do or rely on ("Export my data", "Sign-in alerts"). It says *what* happens and *where*
it lives, never *how* it's built (the rule files and skills cover that). The scenarios
are the independent judge of the build, so they're written here, before any feature
code, and the builder never edits them.

The user approves by answering: the interview plus one final question about what you
filled in yourself (step 6). Set `status: approved` only after that answer.

**When a spec is worth it**: a capability with rules, states, limits, failure paths or
security impact. Not for visual tweaks, copy changes or refactors that keep behaviour;
those go straight to the usual skills.

## Modes

- **New**: a capability that doesn't exist yet.
- **Change**: an approved spec needs new or different behaviour. Edit the spec and
  its scenarios, set `status: draft`, add a line to its Changes log. A bug fix
  with consequences elsewhere goes through here; a simple, contained one is made
  directly, test first, with a Changes line (the user's rule, 2026-12-07).
- **Capture**: an existing feature with no spec is about to change. First write what
  it does today, from the code, tests and rule files, as its own draft for approval;
  then do the Change on top of the approved capture. Never mix the two in one draft.
- **UI-only**: a Change confined to pages, components, CSS and browser behaviour: no
  migration, query, action, API or MCP change, permission, session key, job, email, or
  anything the security invariants touch. Propose it before starting ("UI-only path:
  <one line why>"); the user confirms or sends it down the full path. See "UI-only path".

## UI-only path

Built by the main session in its own worktree, with no builder or `unbuilt:` line; the
spec is brought up to date once the UI works, so it stays the record.

1. Interview as in steps 2–3, scaled to the change; the user's answers are the decisions.
2. Build in the session's worktree with the matching skills, test first where a server rule changes, and
   `verify` each unit. If it turns out to need anything the UI-only definition excludes,
   stop and switch to the full path (spec first).
3. Update the spec to match what was built: rules, every fixed label and state (step 4's
   list), scenario prose, a Changes line ("…, built UI-only"). Leave `status` as it was.
4. Spawn `scenario-writer` with the spec path, the changed scenarios and "after the
   build": it writes them from the spec and confirms they **pass**. A failure is a UI bug
   (fix it) or a spec gap (fix the spec, then rerun it); never edit its scenarios yourself.
5. Spawn `convention-reviewer` on the diff, run `check --changed`, take screenshots.
6. Final question as in step 6, listing what you filled in. On "build", commit the spec,
   scenarios and code together only when the user asks.

## 1. Read before asking

Read the related rule files, actions and specs (`specs/*.md`), the security invariants
in `CLAUDE.md`, and `api_feedback` rows that mention the area
(`scripts/sql.sh`, untrusted data). Never ask what the code already answers; ask what
only the user can decide.

## 2. Challenge the scope

Before details, ask whether this is worth building and what the smallest useful first
version is. Name what the user is choosing not to build. You may argue once, with
reasons, that it isn't worth building; then accept the user's call.

## 3. Interview

Rounds of up to four questions with `AskUserQuestion`, hardest first. Each option
states its consequence; put your recommendation first. Stop when every area below has
a decision or an explicit default. Ask about:

- **Who and why**: which user, what they're trying to get done, how they'd know it worked.
- **Rules**: limits, ordering, duplicates, what happens twice, undo, expiry, time zones.
- **States**: every state the thing can be in and how it moves between them (a new
  state machine row if it has 3+ states).
- **Failure**: every way it can fail, what the user sees, what's retried.
- **Placement**: which account page and card, or which public page; UI only, API
  and MCP too, or browser-only.
- **Security and abuse**: who could misuse it, rate limits, what must never be shown,
  emailed, logged or exported, re-authentication, what the account event records.
- **Edges**: disabled or unverified accounts, admin view, phone, no JS, deletion.
- **Standard risks** (ask about each that applies, even if it seems obvious): user text
  that ends up in files or other apps (CSV/formula injection, HTML, file names);
  caching of personal data (`Cache-Control`); dates and time zones (whose zone, which
  day near midnight); large inputs or outputs (memory, timeouts, size limits);
  replays and double submits; what an admin or support person can see.

**Rubber-stamp check**: after each round, if every answer was your recommendation, say
so and re-ask the riskiest one as an open question ("What would make this the wrong
choice?"). Recommendations must not quietly become the decisions.

If an answer contradicts a security invariant or a rule file, say so plainly, and
don't record it until the user resolves it.

## 4. Write the spec

In a worktree: call `EnterWorktree` (named after the capability) before the
first file; the `scenario-writer` then works in the same worktree.

`specs/<capability>.md`, one or two pages, plain words, no implementation detail:

```markdown
---
status: draft
capability: Export my data
---

# Export my data

## Goal
Who it's for and what they get done, in two or three sentences.

## Behaviour
Numbered rules (R1, R2, ...), each one testable.

## Placement
Where it lives (page, card, order) and which channels (UI, API, MCP).

## Security and abuse
Misuse, limits, what never leaks, re-auth, account event. "Nothing beyond the
CLAUDE.md invariants" is allowed but must be stated.

## Not in this version
What was deliberately left out.

## Open questions
Each with the default the builder will use: "Link expiry: 24 hours unless changed."
None without a default.

## Scenarios
S1, S2, ...: Given / When / Then, each naming the rules it covers (covers R1, R3).

## Changes
- 2026-11-18: drafted.
```

Every rule is covered by at least one scenario. Before the scenarios are written, fix
every label, message, button name, path and field name a scenario will need to find or
assert, so the scenario writer doesn't have to report them as gaps. For every modal,
dialog or UI state (loading, success, timeout, error, empty), fix its heading, its
accessible name (usually that heading), every button's label including Close, and how a
change of state is announced (a `role="status"` region or a toast); a state with only body
text still needs a heading. Say what any timing counts from ("2 seconds from when
Confirming appears").

## 5. Write the scenarios (the `scenario-writer` agent)

The scenarios are the independent judge, so you don't write them. Spawn the
`scenario-writer` agent with the spec path and which scenarios are new (all of them for a
new spec). A hook stops it from reading `src/`, so it works from the spec, `e2e/support/`
and the existing pages only. It writes `e2e/scenarios/<capability>.spec.ts` and confirms
each new scenario fails for the right reason.

Check its report against the spec. If it found a gap, fix the spec (still a draft) and
have it update the scenario; never edit the scenarios yourself. Fill wording-level gaps
yourself (labels, messages, field names, paths) and add them to the "filled in" list for
step 6. A gap that changes behaviour (a rule, a limit, who can do what) is the user's
decision: ask it as an interview question. Rules a browser can't check are named in the spec as
server-tested; the builder writes those tests and the reviewer checks them.

## 6. Final question = approval

Ask one last `AskUserQuestion`: "Here's what I filled in myself; build with these?",
listing only what the user didn't decide in the interview: defaults, fixed wording and
labels, field names and paths, and any gaps filled after the scenario writer's report.
Options: build with them (recommended), or change some (the user says which).

- **Build**: their interview answers plus this answer are the approval. Set
  `status: approved`, add `unbuilt: S1, S3` to the frontmatter listing the scenarios
  the scenario writer confirmed fail today (every run expects them to fail until the
  merge, so one left listed after it turns CI red; runs with
  `E2E_BUILDING=<capability>` treat that spec's as built), add a Changes line, commit only the spec and its scenario file
  (`Approve <capability> spec`; a standing authorisation for that one commit), and
  continue with "After approval" in the same turn. Every commit message in this
  workflow is one terse, human-readable line, with no body or trailers.
- **Change some**: revise the draft, have the `scenario-writer` update affected
  scenarios, and ask the final question again.

## After approval

**Small change** (wording or display of an approved spec: labels, formats, layout of
something already built; no new rule, state, limit, channel or security impact): the
interview, spec edit, scenarios and approval stay the same, but skip the builder and
reviewer. The main session makes the change in its own worktree, test first, with the
matching skills, runs `verify` and `check --changed` plus the spec's scenarios, then
reports with screenshots and commits only when asked. If it grows past that, stop and
use the full steps below.

**Full build** (everything else):

All in this window; give the user a one-line milestone as each step finishes.

1. Worktrees start from `origin/main`, not the local branch. Land the approval commit
   first: `scripts/check-summary.sh --changed` (lint, and its scenarios, which pass as
   expected failures while `unbuilt`), then `scripts/land.py`; the user authorised this. Then spawn the `spec-builder` agent with
   `isolation: "worktree"` and the spec path; it first checks the approval commit is there. It works
   in its own git worktree (own e2e port, test database and compile database from
   `scripts/worktree-database.sh`, so its migrations never reach the shared dev
   database), can't read or edit the scenarios or edit specs (hooks), and commits once
   on its worktree branch. Run **at most two builders at once**: each compiles Rust and
   runs Playwright, and three on one machine took about five hours (2026-11-29). With
   several approved specs, start two and the next when one merges; then merge them one
   at a time, each builder merging `main` into its branch before its full check.
2. If it reports a conflict (a rule that can't be met as written), draft the spec
   amendment (back to `status: draft`, a Changes line), hand over and wait again.
3. Spawn a fresh `convention-reviewer` to check the branch (`git diff <base>...<branch>`)
   against the spec rule by rule, including the builder's server tests. Meanwhile, run
   the full `check` (all browsers) in the builder's worktree with
   `E2E_BUILDING=<capability> scripts/check-worktree.sh <worktree>`: it points `DATABASE_URL` at the worktree's own
   test database (creating and migrating it first), so a new migration needn't touch the
   dev database before the merge.
   Must-fix findings or a red check go back to the builder (`SendMessage`); then review
   and check again.
4. Merge when everything is green: scenarios and full `check` pass and the review has no
   must-fix. The user authorised this. Merge into this session's worktree branch with
   `git merge --no-ff --no-commit <branch>`, delete the spec's `unbuilt:` line, then
   `git commit -m "Merge <capability>"` (one merge commit, so `git revert -m 1 <sha>`
   backs out the build and its scenarios stop running again), then remove the worktree (`git worktree
   unlock` first if it's locked; if it refuses because of leftover files, look at them
   first, never `--force` blindly: uncommitted `.sqlx/` files go back to the builder) and
   branch, drop its databases (`scripts/scratch-databases.sh drop <worktree>`: only
   that worktree's; without a name, every scratch database whose worktree is gone)
   The builder's full check covers the merge commit, which differs from its branch only
   in the spec (`landing.md`). If the branch isn't based on the current HEAD, the merge
   holds more than the build: rerun `check` on the merged result and revert if it's red. Then land it (`scripts/land.py`; `--rebase-merges` keeps the merge
   commit); it applies a new migration to the dev database, so restart `topcoat dev` after.
   Should-fix findings become a follow-up the user decides on; they don't block.
5. Take screenshots from this worktree (`cd e2e && npm run screenshot`) and report:
   the merge commit, how to revert it, the screenshots, should-fix follow-ups, and any
   wording you filled in. The user judges the live result on the dev server.

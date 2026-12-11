# Webserver

Rust SaaS starter: axum (server, sessions, `/assets`) hands every other
request to a [Topcoat](https://github.com/tokio-rs/topcoat) 0.12.1 router.
Pages render on the server; interactivity is `$(...)` compiled to JS.
Postgres via sqlx, tower-sessions, argon2, Lightning CSS (`build.rs`).
Area rules in `.claude/rules/` load with matching files; use existing
components (`components.md`) before new markup. Rule files are one topic,
under 4 KB, with `paths` naming only the files they govern (no `src/**`,
`migrations/**` or `e2e/tests/**` outside `layout.md`/`topcoat.md`); split
rather than grow one (`check_conventions.py` enforces it).

## How to work

Claude never changes the main checkout (a hook blocks edits and git writes
there), so parallel sessions can't collide: read and answer anywhere, but call `EnterWorktree`
with a short task name before the first change. Setup is automatic
(`worktrees.md`); `:3000` serves only landed work. Every change starts with
the `task` skill: its 1-100 score sets the questions, the check and whether
it lands without asking. Several changes at once, or "queue this": the
`intake` skill queues them for worker tabs (`next` skill, `work-queue.md`).

1. **Test first.** Write the failing test (Rust next to the action, or a
   Playwright spec) and watch it fail for the right reason. Skip only for
   pure styling, and say so. A behaviour change with consequences elsewhere,
   or that needs a refactor, starts with the `new-spec` skill instead; a
   simple, contained fix is made directly (Changes line in its spec, if any).
2. **Use the matching skill** (`new-action`, `new-form-flow`, `new-query`,
   `new-component`, `new-flash`); smallest change that passes.
3. **`verify` each unit** before the next. Fix causes, not symptoms.
4. **Record lasting decisions.** When the user states a rule, preference or
   decision meant to outlast the task, offer to put it in its spec, a rule
   file or memory; everything else stays searchable with `recall.py`.
5. **Done** = the check `scripts/task_score.py` names passes on the files
   you commit (`land.py` refuses otherwise; CI runs the full set after
   push) and `convention-reviewer` has no must-fix. Under 70 with the
   `task` skill's evidence, commit and land without asking (the user's
   decision, 2026-12-09); otherwise ask.
   Landing is the `commit` skill: stage, commit, `scripts/land.py`, remove
   the worktree, follow CI.

## Architecture

- Every feature is one action (`<feature>/actions.rs`) shared by the page,
  `/api/v1` and `/mcp`. It checks `authorize!(caller.require(Permission::X))`
  and logs an account event for every write. Contract: `api.md`.
- Features own their `queries.rs`; others call what the feature exposes.
  Each sqlx query is its own `query_<verb>_<thing>`.
- Errors are `ActionProblem` enums (code, message, field, status); wrap
  shared ones, never copy.
- No hard-coded paths: `href!`, `AccountTab.path()`, `src/routes.rs`.
  Account POSTs are `/account/<thing>/<verb>`.
- Slow or fallible work is a job; shared state lives in Postgres.
- Public ids (`tok_…`, `pk_…`) for anything a browser or API can name.
- Variants and 3+-value state are enums (names from `strum::IntoStaticStr`,
  never a hand-written match); new state gets a row in
  `.claude/state-machines.md`.
- Config is parsed once in `src/config.rs`; nothing else reads env vars.
- Actions take `env: &Env` (never `cx`/session; passkey ceremony actions
  may take `&Session`, for ceremony state only); time only from `env.now()`.
  Infrastructure never imports a feature. Sizes and boundaries are enforced
  by `scripts/clean_code.py` and `check_conventions.py`.
- Wording: sentence case, buttons "Verb noun" (a modal's heading repeats
  the button that opens it), "Sign in" / "Register"; passkeys are
  *removed*, tokens *revoked*.
- No code comments; explanations go in chat or the rule files.

## Security invariants (never break)

- Password change or sign-out-everywhere bumps `session_version`.
- Account state only from `user.status()`; new users have no password.
- Passwords only via `password_matches`; emails via `email::parse_email`
  first. Never reveal whether an account exists.
- Emailed-link GETs never consume tokens; tokens are hashed, single use.
- Signals and procedure/shard args are user input and bypass page guards:
  re-check auth.
- Never hold a DB connection across a network call.
- API tokens: hash only, `Authorization: Bearer` only, own audience only,
  never in a flash/session/URL/log, never change security settings.

## Commands

- Run: `topcoat dev` (:3000, main checkout only; `tui topcoat-tail` runs
  it with a live view of builds, requests, routes and logs). E2E:
  `cd e2e && npm test` (:3100, own DB).
- rtk leaves `cargo test`, Playwright and `git diff` unfiltered (its
  `exclude_commands`), so run them plainly; never add `rtk proxy`.
- Dev database (read-only, secret columns hidden): `scripts/sql.sh "SELECT …"`.
  Writes go through the app or a migration, never this. Follow it live:
  `scripts/tail-events.sh` (account events), `scripts/tail-jobs.sh` (jobs
  queued, attempted, done, failed), `scripts/tail_worktrees.py` (a live
  board: each worktree's status, work to land and task, recent events);
  optional argument: seconds between polls.
- Past sessions: the `recall` skill (`scripts/recall.py`; local, synced after
  every response). The current prompt always decides; what was said before
  only adds context, a question or a suggestion.
- Checks: `scripts/check-summary.sh` with the flag `task_score.py` names;
  `--changed` while iterating (Chromium, only the specs and steps the change
  can affect). Failed Playwright tests are rerun once and reported as flaky
  or environment.
- Nightly at 03:00 (`scripts/nightly.sh`, `nightly.md`): CI follow-up, mutation
  testing and the `nightly` skill; its report shows at session start.
- State machine report: `./check.sh` writes `target/state-machines/index.html`
  (how to model one: `.claude/state-machines.md`).
- Format: `topcoat fmt --rustfmt $(find src -name "*.rs")`, never `leptosfmt`.
- Migrations: always a new file; e2e DB first, then `sqlx migrate run`.

If the setup itself cost time, make the workflow fix yourself (the user's
standing decision: no need to ask) and end with one "Workflow change" line
saying what changed.

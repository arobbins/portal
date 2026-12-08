---
paths:
  - "src/api_problems.rs"
  - "src/api_problems/**"
  - "src/api/problem_count.rs"
  - "src/api/problem_count/**"
  - "src/admin/pages/problems_page.rs"
  - "src/admin/pages/problems_page/**"
  - "src/server/api_problem_tests.rs"
---

# API problem signals

- Every error `/api/v1` or `/mcp` returns to a caller with a valid token is
  counted in `api_problem_counts`: one row per endpoint (operation id), code,
  field (`""` when none), account and client (a connected app's label, or the
  token's `tok_…` as text), with a count and first/last seen. Spec:
  `specs/api-problem-signals.md`.
- Infrastructure only builds the signal: `api/problem_count.rs`
  (`ProblemSignal::of_response` for the API, `of_tool_problem`,
  `invalid_arguments`, `unknown_tool` and `internal_error` for MCP) and calls
  `count_problem` after the answer is built, so a count never changes it and
  a failed count is only logged. The feature's writer
  (`api_problems::count::count_api_problem`) is registered from
  `server/tools.rs` (`register_problem_counter`), so `api` and `mcp` never
  import the feature.
- Never counted: no or bad token (401), 403s (missing scope, browser-only,
  admin-only), 429s, anonymous MCP calls and public tools, MCP protocol
  errors, unknown `/api` paths, and the browser. An unknown MCP tool counts as
  endpoint `unknown`, code `unknown_tool`; its name is never stored.
- Counts never expire and cleanup never touches them; deleting an account
  sets `user_id` to NULL, so its counts stay as "Deleted account". They are
  not account events and are never shown to callers or the account's own
  pages; the account's own rows are in its data export (`api_problems.csv`).
- `/admin/problems` ("API problems") lists open signals, most recently seen
  first, each with a `table_detail_row` of its accounts and clients. "Mark
  fixed" (`mark_api_problem_fixed`, `POST /admin/problems/mark-fixed`)
  deletes the signal's rows and writes an `admin_log` row with a `subject`
  (`log_admin_action_about`) instead of a target account.
- Triage: `scripts/feedback_triage.py` lists every open signal; decisions
  are `- sig <endpoint> <code> <field or -> · …` lines in
  `docs/feedback-triage.md`.

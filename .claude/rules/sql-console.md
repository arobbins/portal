---
paths:
  - "src/sql_console.rs"
  - "src/sql_console/**"
  - "scripts/sql.sh"
---

# The SQL console (`scripts/sql.sh`)

- Postgres hides the secrets, not the output's column names (an alias or
  `row_to_json` got past name masking). Each run opens one transaction that
  revokes the app role's own privileges on every table and view
  (`REVOKE ALL … FROM PUBLIC, CURRENT_USER`), grants back `SELECT` on the
  columns the deny-list allows, switches to `READ ONLY`, runs the query and
  rolls back, so nothing persists and the running app never sees the change.
  Then it lists the columns still readable (`has_column_privilege`) and
  stops if a hidden one is among them: a superuser or `pg_read_all_data`
  role bypasses grants, so the console fails closed rather than leak.
- Every run rewrites the ACL of every table, then rolls back: two console
  runs, or a run and a migration, wait on each other (10 s statement and
  idle timeouts). Fine for a person or an agent; don't script it in a loop.
- It covers the app's tables and views, not `pg_catalog`: statistics
  (`pg_stats`) already follow column privileges, but `pg_stat_activity`
  shows other sessions' SQL text (the app binds its values).
- The deny-list lives in `sql_console.rs`: column names containing
  `password`, `hash`, `secret` or `public_key`, the whole `tower_sessions`
  schema (raw session ids), `jobs.payload` and `user_passkeys.passkey`. A
  new secret-bearing column whose name says none of those goes in
  `HIDDEN_COLUMNS`. An expression index or `CREATE STATISTICS` on a hidden
  column would show its values in `pg_stats` to the owner;
  `no_statistics_expose_a_hidden_column` fails on one.
- Not a separate reader role: the app role is `NOCREATEROLE` everywhere
  (dev, worktrees, CI), so neither the console nor a migration can create
  one, and a `SET ROLE` reader can switch back with
  `set_config('role', session_user, …)` and read through `query_to_xml`.
  Revoking the owner's own privileges leaves no role to switch to, and the
  read-only transaction can't grant them back.
- A refused query (SQLSTATE 42501) says it's hidden by the console and to
  name columns: `SELECT *` and whole-row values include hidden ones.

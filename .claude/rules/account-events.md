---
paths:
  - "src/*/actions.rs"
  - "src/*/actions/**"
  - "src/user/events.rs"
  - "src/user/event_groups.rs"
  - "src/user/event_source.rs"
  - "src/user/event_history.rs"
---

# Account events

- Every account change (including sign-up, email verification and
  answering the passkey prompt) records an `account_events` row with `record_event(env,
  &EventSource::of(caller) /* or ::browser(user_id) */, kind, json!({…}), &mut
  *tx)` in the same transaction. `detail` is a JSON object of public ids and
  names (never secrets). The caller's channel and token id are stored; a
  connected app's events also get its public id in `detail.connection`
  (as do `app_connected` / `app_disconnected`), which Recent activity
  filters by (`?app=app_…`, linked from each app on Connected apps). Add an
  `AccountEventKind` (+ `ALL`) and list it in `account_event_kinds`, which
  `account_events.kind` references (a new migration with one `INSERT INTO
  account_event_kinds (kind) VALUES ('…');`; `jobs.kind` references
  `job_kinds` the same way). Not events: usage stamps (`last_used_at` on passkeys and
  tokens) and system cleanup (expired links, abandoned sign-ups).

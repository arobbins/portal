---
paths:
  - "scripts/safety_checks.py"
  - "src/*/actions.rs"
  - "src/*/actions/**"
  - "src/*/pages/*_routes.rs"
---

# Safety checks

`scripts/safety_checks.py` runs inside the convention check and fails when:

- **A problem has no test.** Every unit variant of an enum that implements
  `ActionProblem` must be named (`Problem::Variant`) in a Rust test that
  makes the action return it. Wrapping variants (`Name(NameProblem)`) are
  covered by the problem they wrap. A problem nothing can return is dead:
  delete it instead of testing its `spec()`.
- **A browser entry point skips the caller check.** Every `#[procedure]`
  and `#[shard]` outside the styleguide must reach `browser_caller(cx)`,
  `admin_caller(cx)` or `require_browser_caller(cx)`, itself or through a
  function in the same file, because its arguments are user input and page
  guards don't run for it.

Tests that wait for background work (a worker, shutdown) wait for an event
(`Notify`, a channel, `start_paused` time), never a fixed sleep.

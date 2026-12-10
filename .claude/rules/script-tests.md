---
paths:
  - "scripts/*_test.py"
  - "scripts/script_tests.py"
  - "scripts/worktree_fixture.py"
  - "scripts/file_text.py"
---

# Script tests and checkers

- `scripts/script_tests.py` (the `check.sh` script step) finds every
  `scripts/*_test.py` and runs each test method in its own process, as many
  at once as there are cores, slowest first (times from the last run in
  `target/script-test-times.json`). A new test file needs no registration.
- So a test never depends on another test or on their order, and keeps all
  it writes in its own temporary folder: no fixed ports, and no files or
  locks in the real checkout or its git directory. Waiting on a thread or
  process allows plenty of time (`join(timeout=60)` returns as soon as it
  finishes): every test runs at once, so a tight deadline becomes a flake.
- `worktree_fixture.Repos()` copies a template (a bare `remote.git` and a
  clone, `project`, with one pushed commit) instead of building it with git.
  The runner builds it once and passes it in `WORKTREE_FIXTURE_TEMPLATE`; a
  test file run alone builds its own. Every copy starts at the same commit.
  A git call costs about 10 ms, so set up with plain files wherever git
  itself isn't under test.
- The convention checkers read files through `file_text.read`, cached for
  the process, so each file is read once per run. Code that writes a file
  and reads it back in the same process reads it directly.

---
name: verify
description: Fast check that a change works while iterating — run only the relevant Playwright spec on Chromium, then check the sizes of what you touched. Use after a change to a page, form, component or flow, before the full ./check.sh.
---

# Verify a change quickly

The `check` skill (`--changed`) is what calls work done. While iterating, do
this instead.

## 1. Run the relevant spec on Chromium

Find the spec for the feature (`ls e2e/tests`; one spec per feature, e.g. profile →
`profile.spec.ts`, theme → `theme.spec.ts`, layout → `mobile.spec.ts`). Then:

```sh
cd e2e && npx playwright test tests/<spec-name>.spec.ts --project=chromium --reporter=line
```

- Give the spec's path, not a bare name: the filter matches the whole path, so `pricing`
  in a worktree named `pricing-…` runs every spec.
- Add `-g "<test title>"` to run one test.
- The first run builds into `target/e2e` and starts its own server on :3100 with the test
  database, so it's slow once and fast afterwards. It never touches the dev server or data.
- On failure, read the error output first; Playwright also writes
  `e2e/test-results/<test>/error-context.md` (page snapshot at the failure). Fix and rerun
  the same command.
- If the change touched Firefox-sensitive behavior (modals, clicks after typing) or WebKit
  (passkeys skip there), also run `--project=firefox` / `--project=webkit` for that spec.

## 2. Check sizes and boundaries of what you touched

```sh
python3 scripts/clean_code.py --changed
```

It lists, for the `.rs` files changed since `HEAD`, any clean-code violation and every
function, component or file past 75% of its limit (40 / 80 / 300 lines). Split a unit that's
near its limit now, while the change is small (extract a helper, a child component or a
`*_routes.rs` / `*_fields.rs` file), rather than when `./check.sh` fails on it later.

## 3. Finish

When the targeted checks pass, run `./check.sh` once before calling the work done, and run the
`convention-reviewer` agent on non-trivial diffs.

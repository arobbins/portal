---
paths:
  - "specs/*.md"
  - "e2e/scenarios/*.spec.ts"
  - "e2e/scenarios.config.ts"
  - "e2e/support/specs.ts"
  - "e2e/support/zip.ts"
---

# Feature specs and acceptance scenarios

- **A spec** (`specs/<capability>.md`) is one capability the user decided on:
  goal, numbered rules (R1…), placement, security and abuse, what's left
  out, open questions with defaults, and scenarios (S1…) naming the rules
  they cover. It's written with the `new-spec` skill and starts as
  `status: draft`; it becomes `status: approved` once the user has answered
  the interview and the skill's final question about what the main session
  filled in itself (then it commits just the spec and scenarios and builds). A behaviour
  change with consequences elsewhere, or that needs a refactor, starts as a
  spec edit the user approves; a simple, contained fix is made directly, test
  first, with a Changes line in its spec if it has one (user, 2026-12-07). Exception:
  a UI-only change the user confirms for `new-spec`'s UI-only path is built on
  `main` first, then the spec and scenarios (written after, and passing) catch up.
- **Scenarios** (`e2e/scenarios/<capability>.spec.ts`, same name as the
  spec, tests titled `S1 …`) are written with the spec, before any feature
  code, by the `scenario-writer` agent (a hook blocks it from `src/`), and
  are the independent judge of the build. The main Playwright
  config, `check` and `check-summary.sh --changed` run only scenarios whose
  spec is approved (`support/specs.ts`, `changed_specs.py`). The ones its
  `unbuilt:` frontmatter lists are expected to fail until the merge commit
  removes the line (one that passes turns CI red), except for the spec named
  in `E2E_BUILDING=<capability>` (the builder's runs and its worktree check);
  `-c scenarios.config.ts` runs drafts and unbuilt ones normally.
- **Roles**: the main session interviews, drafts specs and amendments, and
  orchestrates, all in one window; `scenario-writer` writes scenarios;
  `spec-builder` builds an approved spec as a subagent in its own git
  worktree and can't read or edit scenarios or edit specs
  (`.claude/hooks/agent-boundary.sh`, which also keeps the builder,
  scenario writer and explorer out of past sessions); `convention-reviewer` checks its
  branch against the spec. The main session doesn't build specs, except
  small display or wording changes to an approved spec (`new-spec`, After
  approval), which it makes on `main` and checks with `check --changed`. When the
  scenarios, the full `check` and the review are green, it merges the branch
  locally with `--no-ff` (revert with `git revert -m 1`). It pushes only
  `main`, and only as a fast-forward, so builder worktrees start current.
  Commit messages are one terse line.
- **The builder never edits scenarios.** `check_conventions.py` fails when
  a scenario changes alongside `src/`, `assets/` or `migrations/` while its
  spec didn't. Commit an approved spec and its scenarios before building,
  so the guard sees the build on its own.
- **When a scenario can't pass as written** (it conflicts with an
  invariant or a rule file, or the spec missed something): stop that part,
  draft an amendment to the spec explaining the conflict (back to
  `status: draft`, a line in its Changes log), keep building what isn't
  affected, and tell the user.
- **Rules a browser can't check** (rate limits, which the e2e server
  relaxes; build-time completeness) are covered by server tests the spec
  names; everything else needs a scenario. The builder writes those tests,
  so the reviewer checks them against the spec rule by rule.
- Specs are for capabilities with rules, states, limits or security impact,
  not visual tweaks, copy changes or behaviour-preserving refactors.
- **Done** = scenarios and the full `check` pass, a fresh `convention-reviewer`
  finds no must-fix, the branch is merged, and the user has seen screenshots
  and the live result. The user judges the result, not the diff.
- `e2e/support/zip.ts` (`readZip`) reads a downloaded ZIP's files as text.

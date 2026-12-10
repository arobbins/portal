---
paths:
  - "specs/*.md"
  - ".claude/agents/spec-builder.md"
  - ".claude/agents/scenario-writer.md"
  - ".claude/hooks/agent-boundary.sh"
---

# Building a spec

- **Roles**: the main session interviews, drafts specs and amendments, and
  orchestrates, all in one window; `scenario-writer` writes scenarios;
  `spec-builder` builds an approved spec as a subagent in its own git
  worktree and can't read or edit scenarios or edit specs
  (`.claude/hooks/agent-boundary.sh`, which also keeps the builder,
  scenario writer and explorer out of past sessions); `convention-reviewer` checks its
  branch against the spec. The main session doesn't build specs, except
  small display or wording changes to an approved spec (`new-spec`, After
  approval), which it makes in its own worktree and checks with `check --changed`.
  When the scenarios, the full `check` and the review are green, it merges the
  branch into its worktree branch with `--no-ff` (revert with `git revert -m
  1`) and lands it with `scripts/land.py`, which accepts the builder's full
  check for the merge (`landing.md`) and pushes `main` only as a
  fast-forward, so builder worktrees start current.
  Commit messages are one terse line.
- **Done** = scenarios and the full `check` pass, a fresh `convention-reviewer`
  finds no must-fix, the branch is merged, and the user has seen screenshots
  and the live result. The user judges the result, not the diff.

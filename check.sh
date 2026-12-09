#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if [[ -z "${DATABASE_URL:-}" ]]; then
  worktree_database=$(scripts/worktree-database.sh)
  [[ -z "$worktree_database" ]] || export DATABASE_URL="$worktree_database"
fi

part=all
changed=0
e2e_args=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --changed) changed=1 ;;
    --part) [[ $# -ge 2 ]] || { echo "--part needs lint, deps, rust, e2e or mutants" >&2; exit 2; }; part="$2"; shift ;;
    --) shift; e2e_args+=("$@"); break ;;
    *) echo "Unknown argument: $1 (use --changed, --part lint|deps|rust|e2e|mutants (not --part=), -- <playwright args>)" >&2; exit 2 ;;
  esac
  shift
done

case "$part" in
  all | lint | deps | rust | e2e | mutants) ;;
  *) echo "--part must be lint, deps, rust, e2e or mutants" >&2; exit 2 ;;
esac

runs() {
  [[ "$part" == all || "$part" == "$1" ]]
}

if [[ $changed == 1 ]] && runs e2e; then
  specs=$(python3 scripts/changed_specs.py)
  if [[ "$specs" == "ALL" ]]; then
    e2e_args+=(--project=chromium)
  elif [[ -z "$specs" ]]; then
    e2e_args+=(--project=chromium --pass-with-no-tests --grep-invert .)
  else
    read -ra changed_args <<<"--project=chromium $specs"
    e2e_args+=("${changed_args[@]}")
  fi
fi

step() {
  printf '\n==> %s\n' "$1"
}

if runs lint; then
  step "Formatting (cargo fmt + topcoat fmt)"
  cargo fmt --check
  topcoat fmt --check $(find src -name "*.rs")

  step "Project conventions (hard-coded paths, limits in messages)"
  python3 scripts/check_conventions.py

  step "Script tests (session recall, progress log, e2e waits, feedback triage, worktrees, landing, test lock)"
  python3 scripts/recall_test.py
  python3 scripts/progress_test.py
  python3 scripts/e2e_waits_test.py
  python3 scripts/feedback_triage_test.py
  python3 scripts/worktree_guard_test.py
  python3 scripts/land_test.py
  python3 scripts/changed_specs_test.py
  python3 scripts/tail_worktrees_test.py
  python3 scripts/test_runner_test.py

  step "Clippy (warnings are errors)"
  cargo clippy --all-targets -- -D warnings
fi

if runs deps; then
  step "Dependencies (advisories, licenses, sources, unused)"
  cargo deny check
  cargo machete
fi

if runs e2e; then
  mkdir -p target
  CARGO_TARGET_DIR=target/e2e topcoat asset bundle >target/e2e-build.log 2>&1 &
  e2e_build=$!
  trap 'kill "$e2e_build" 2>/dev/null || true' EXIT
fi

if runs rust; then
  step "sqlx offline query data (regenerated)"
  scripts/sqlx-prepare.sh

  step "Rust tests (with coverage)"
  topcoat asset bundle
  rust_tests() {
    rm -f target/state-machines/*.json target/state-machines/walks/*.json
    cargo llvm-cov --json --summary-only --output-path target/coverage.json 2>&1 | tee target/rust-tests.log
  }
  only_test_db_collisions() {
    python3 - target/rust-tests.log <<'PY'
import re, sys
lines = open(sys.argv[1], errors="replace").read().splitlines()
failed = {m[1] for line in lines if (m := re.match(r"test (\S+) \.\.\. FAILED$", line))}
collided = {
    m[1]
    for line, message in zip(lines, lines[1:])
    if (m := re.match(r"thread '([^']+)' .*panicked at", line))
    and message.startswith("failed to connect to setup test database")
    and '"55006"' in message
}
sys.exit(0 if failed and failed <= collided else 1)
PY
  }
  if ! rust_tests; then
    only_test_db_collisions || { python3 scripts/state_machine_report.py; exit 1; }
    echo "Rerunning Rust tests once: every failure was a test database that another worktree's run was using"
    rust_tests || { python3 scripts/state_machine_report.py; exit 1; }
  fi

  step "Coverage (Rust tests: all code, actions, queries)"
  python3 scripts/coverage.py

  step "State machine report"
  python3 scripts/state_machine_report.py
fi

if runs e2e; then
  step "Building the e2e server"
  if ! wait "$e2e_build"; then
    cat target/e2e-build.log
    exit 1
  fi

  step "Behavior tests (Playwright) ${e2e_args[*]:-}"
  (cd e2e && npx playwright test ${e2e_args[@]+"${e2e_args[@]}"}) || { python3 scripts/state_machine_report.py; exit 1; }

  step "State machine report (with browser results)"
  python3 scripts/state_machine_report.py
fi

if [[ "$part" == mutants ]]; then
  step "Mutation testing (the files in .cargo/mutants.toml; about three hours, run locally only)"
  topcoat asset bundle
  cargo mutants --in-place
fi

printf '\nAll checks passed.\n'

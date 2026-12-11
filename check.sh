#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

node_bin=$(scripts/pinned-node.sh)
[[ -z "$node_bin" ]] || export PATH="$node_bin:$PATH"

if [[ -z "${DATABASE_URL:-}" ]]; then
  worktree_database=$(scripts/worktree-database.sh)
  [[ -z "$worktree_database" ]] || export DATABASE_URL="$worktree_database"
fi

part=all
changed=0
quick=0
e2e_args=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --changed) changed=1 ;;
    --quick) changed=1; quick=1 ;;
    --lint) changed=1; quick=1; part=lint ;;
    --part) [[ $# -ge 2 ]] || { echo "--part needs lint, deps, rust, e2e or mutants" >&2; exit 2; }; part="$2"; shift ;;
    --) shift; e2e_args+=("$@"); break ;;
    *) echo "Unknown argument: $1 (use --changed, --quick, --lint, --part lint|deps|rust|e2e|mutants (not --part=), -- <playwright args>)" >&2; exit 2 ;;
  esac
  shift
done

IFS=, read -ra parts <<<"$part"
for one in "${parts[@]}"; do
  case "$one" in
    all | lint | deps | rust | e2e | mutants) ;;
    *) echo "--part must be lint, deps, rust, e2e or mutants (or several, comma-separated)" >&2; exit 2 ;;
  esac
done

in_part() {
  [[ "$part" == all || ",$part," == *",$1,"* || ( "$1" == scripts && ",$part," == *",lint,"* ) ]]
}

runs() {
  in_part "$1" && [[ "$wanted" == *" $1 "* ]]
}

wanted=" lint deps scripts rust e2e "
if [[ $changed == 1 ]]; then
  if [[ -z "${CHANGED_SINCE:-}" && "$(git rev-parse --absolute-git-dir)" != "$(git rev-parse --path-format=absolute --git-common-dir)" ]]; then
    export CHANGED_SINCE=origin/main
  fi
  wanted=" lint $(python3 scripts/changed_specs.py --steps) "
  specs=$(python3 scripts/changed_specs.py)
  if [[ "$specs" == "ALL" ]]; then
    wanted+="e2e "
    e2e_args+=(--project=chromium)
  elif [[ -n "$specs" ]]; then
    wanted+="e2e "
    read -ra changed_args <<<"--project=chromium $specs"
    e2e_args+=("${changed_args[@]}")
  fi
fi

step_name=""
step_started=$SECONDS
timings=()

end_step() {
  [[ -z "$step_name" ]] || timings+=("${step_name%% (*} $((SECONDS - step_started))s")
  step_name=""
}

finish() {
  end_step
  printf '\nStep times: %s (total %ss)\n' "$(IFS=';'; echo "${timings[*]:-}" | sed 's/;/, /g')" "$SECONDS"
  [[ -z "${e2e_build:-}" ]] || kill "$e2e_build" 2>/dev/null || true
}
trap finish EXIT

step() {
  end_step
  step_name=$1
  step_started=$SECONDS
  printf 'step\t%s\t%s\n' "$(date +%s)" "${1%% (*}" >>target/check-progress.tsv
  printf '\n==> %s\n' "$1"
}

skipped=()
for optional in scripts deps rust e2e; do
  in_part "$optional" || continue
  [[ "$wanted" == *" $optional "* ]] || skipped+=("$optional")
done
[[ ${#skipped[@]} -eq 0 ]] || printf 'Skipped (nothing this change touches affects them): %s\n' "${skipped[*]}"

planned=()
for one in lint scripts deps rust e2e; do
  if runs "$one"; then planned+=("$one"); fi
done
if runs rust && [[ $quick == 0 ]]; then planned+=(coverage); fi
if [[ "$part" == mutants ]]; then planned+=(mutants); fi
mkdir -p target
printf 'plan\t%s\t%s\n' "$(date +%s)" "${planned[*]:-}" >target/check-progress.tsv

if runs lint; then
  step "Formatting (cargo fmt + topcoat fmt)"
  cargo fmt --check
  topcoat fmt --check $(find src -name "*.rs")

  step "Project conventions (hard-coded paths, limits in messages)"
  python3 scripts/check_conventions.py

  if [[ "$wanted" == *" scripts "* ]]; then
    step "Script tests (every scripts/*_test.py, in parallel)"
    python3 scripts/script_tests.py
  fi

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
fi

if runs rust; then
  step "sqlx offline query data (regenerated)"
  scripts/sqlx-prepare.sh

  if [[ $quick == 1 ]]; then
    step "Rust tests (no coverage: --quick)"
  else
    step "Rust tests (with coverage)"
  fi
  topcoat asset bundle
  rm -f target/state-machines/*.json target/state-machines/walks/*.json
  if [[ $quick == 1 ]]; then
    cargo test --tests || { python3 scripts/state_machine_report.py; exit 1; }
  else
    cargo llvm-cov --json --summary-only --output-path target/coverage.json || { python3 scripts/state_machine_report.py; exit 1; }

    step "Coverage (Rust tests: all code, actions, queries)"
    python3 scripts/coverage.py
  fi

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

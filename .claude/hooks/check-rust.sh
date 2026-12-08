#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
cwd=$(jq -r '.cwd // empty' <<<"$input")
cd "${cwd:-${CLAUDE_PROJECT_DIR:-.}}" || exit 0
cd "$(git rev-parse --show-toplevel 2>/dev/null || pwd)" || exit 0

pgrep -x cargo-mutants >/dev/null 2>&1 && exit 0

if [[ -z "${DATABASE_URL:-}" ]]; then
  worktree_database=$(scripts/worktree-database.sh 2>/dev/null)
  [[ -z "$worktree_database" ]] || export DATABASE_URL="$worktree_database"
fi

if ! conventions=$(python3 scripts/check_conventions.py 2>&1); then
  if [[ "$(jq -r '.stop_hook_active // false' <<<"$input")" == "true" ]]; then
    jq -n --arg e "$conventions" '{systemMessage: ("Project conventions still fail:\n" + $e)}'
    exit 0
  fi
  printf 'scripts/check_conventions.py fails. Fix these before finishing:\n%s\n' "$conventions" >&2
  exit 2
fi

state_dir=target/claude-check
mkdir -p "$state_dir"
stamp="$state_dir/last-pass"

fingerprint=$(
  {
    git diff HEAD -- '*.rs' 'Cargo.toml' 'Cargo.lock' 'migrations/*'
    git ls-files --others --exclude-standard -- '*.rs' 'migrations/*' | xargs -I{} shasum {} 2>/dev/null
  } | shasum | cut -d' ' -f1
)

[[ -f "$stamp" && "$(cat "$stamp")" == "$fingerprint" ]] && exit 0

if output=$(cargo clippy --all-targets --message-format short --quiet -- -D warnings 2>&1); then
  scripts/sqlx-prepare.sh >/dev/null 2>&1
  echo "$fingerprint" > "$stamp"
  exit 0
fi

errors=$(printf '%s\n' "$output" | grep -E '^(error|warning)|^[^ ].*: (error|warning)' | head -40)
[[ -n "$errors" ]] || errors=$(printf '%s\n' "$output" | tail -40)

if [[ "$(jq -r '.stop_hook_active // false' <<<"$input")" == "true" ]]; then
  jq -n --arg e "$errors" '{systemMessage: ("cargo clippy still fails:\n" + $e)}'
  exit 0
fi

printf 'cargo clippy (-D warnings) fails. Fix these before finishing:\n%s\n' "$errors" >&2
exit 2

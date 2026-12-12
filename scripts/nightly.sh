#!/usr/bin/env bash
set -uo pipefail

cd "$(dirname "$0")/.." || exit 1
common=$(git rev-parse --path-format=absolute --git-common-dir) || exit 1
day=$(date +%F)
out="$common/nightly"
mkdir -p "$out"
[[ -z "$(find "$out/running" -maxdepth 0 -mmin +720 2>/dev/null)" ]] || rmdir "$out/running"
mkdir "$out/running" 2>/dev/null || { echo "A nightly run is already going ($out/running)"; exit 0; }
trap 'rmdir "$out/running"' EXIT
log="$out/$day.log"

section() {
  printf '\n== %s %s\n' "$(date +%H:%M:%S)" "$1" >>"$log"
}

mutants() {
  local head last tree status
  git fetch --quiet origin main >>"$log" 2>&1
  head=$(git rev-parse origin/main)
  last=$(cat "$out/mutants.sha" 2>/dev/null)
  if [[ -n "$last" ]] && git diff --quiet "$last" "$head" -- src .cargo/mutants.toml 2>/dev/null; then
    echo "Skipped: nothing in src/ changed since the last clean run (${last:0:7})." >>"$log"
    return
  fi
  tree=".claude/worktrees/nightly-mutants-$day"
  git worktree remove --force "$tree" >/dev/null 2>&1
  git worktree prune
  git worktree add --quiet --detach "$tree" "$head" >>"$log" 2>&1 || return
  (cd "$tree" && { scripts/worktree-setup.sh; ./check.sh --part mutants; }) >"$out/$day-mutants.log" 2>&1
  status=$?
  if [[ $status == 0 ]]; then
    echo "$head" >"$out/mutants.sha"
    echo "Every mutant was caught." >>"$log"
  else
    echo "Mutants missed or the run failed: $out/$day-mutants.log" >>"$log"
  fi
  git worktree remove --force "$tree" >>"$log" 2>&1
}

cleanup_agent() {
  local token
  token=$(security find-generic-password -a "${USER:-$(id -un)}" -s claude-nightly -w 2>/dev/null)
  if [[ -n "$token" ]]; then
    export CLAUDE_CODE_OAUTH_TOKEN=$token
  else
    echo "No claude-nightly keychain item; using the normal sign-in." >>"$log"
  fi
  claude -p --permission-mode auto --worktree "nightly-$day" "Run the nightly skill for $day." >>"$log" 2>&1
}

section "CI after landing (scripts/follow_ci.py --all)"
python3 scripts/follow_ci.py --all >>"$log" 2>&1

section "Mutation testing (./check.sh --part mutants)"
mutants

section "Cleanup agent (the nightly skill)"
(cleanup_agent)

section "Done"

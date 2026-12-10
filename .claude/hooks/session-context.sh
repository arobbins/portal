#!/usr/bin/env bash
set -uo pipefail

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0

with_timeout() {
  perl -e 'alarm shift; exec @ARGV' "$@"
}

branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo unknown)
changed=$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')
in_worktree=0
[[ "$(git rev-parse --absolute-git-dir 2>/dev/null)" == "$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" ]] || in_worktree=1

worktrees() {
  local path name ahead dirty list=()
  while read -r path; do
    [[ "$path" == */.claude/worktrees/* && -d "$path" ]] || continue
    name=${path##*/}
    ahead=$(git -C "$path" rev-list --count origin/main..HEAD 2>/dev/null || echo "?")
    dirty=$(git -C "$path" status --porcelain 2>/dev/null | wc -l | tr -d ' ')
    if [[ "$ahead" == 0 && "$dirty" == 0 ]]; then
      list+=("$name (nothing to land)")
    else
      list+=("$name ($ahead commit(s) to land, $dirty uncommitted file(s))")
    fi
  done < <(git worktree list --porcelain | sed -n 's/^worktree //p')
  [[ ${#list[@]} -eq 0 ]] || printf -- '- Worktrees (other sessions may be working in them): %s\n' "$(printf '%s; ' "${list[@]}" | sed 's/; $//')"
}

echo "Project status at session start:"
echo "- Git: branch $branch, $changed changed file(s)"

if [[ $in_worktree == 1 ]]; then
  with_timeout 120 scripts/worktree-setup.sh
else
  echo "- Checkout: the main checkout. Read and answer here; before the first change, call EnterWorktree with a short task name (Claude's edits and git writes here are blocked, so parallel sessions never collide)."
  worktrees
fi

nightly_report() {
  local common report
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || return
  report=$(find "$common/nightly" -maxdepth 1 -name '*.md' -mtime -2 2>/dev/null | sort | tail -1)
  [[ -n "$report" ]] || return
  echo "- Nightly report ($(basename "$report" .md)): $(head -1 "$report" | sed 's/^Summary: //') Tell the user and offer to go through it: $report"
}

work_queue() {
  local open
  open=$(python3 scripts/work_queue.py summary 2>/dev/null) || return
  [[ -n "$open" ]] || return
  echo "- Work queue: $open. Answer parked questions with the intake skill; scripts/workers.sh starts workers."
}

main_checkout_services() {
  migrations=$(with_timeout 8 sqlx migrate info 2>&1)
  if [[ $? -eq 0 ]]; then
    pending=$(grep -c '/pending' <<<"$migrations")
    if [[ "$pending" -gt 0 ]]; then
      echo "- Dev database: reachable, $pending pending migration(s) — run \`sqlx migrate run\` before building:"
      grep '/pending' <<<"$migrations" | sed 's/^/    /'
    else
      echo "- Dev database: reachable, all migrations applied"
    fi
  else
    echo "- Dev database: NOT reachable (sqlx migrate info failed). Builds still work with SQLX_OFFLINE=true (uses .sqlx/), but new or changed queries need Postgres; ask the user to start it."
  fi

  scripts/sweep-scratch-databases.sh
  nightly_report
  work_queue

  if lsof -nP -iTCP:3000 -sTCP:LISTEN >/dev/null 2>&1; then
    echo "- topcoat dev: something is listening on :3000 (don't start a second server; use http://localhost:3000)"
  else
    echo "- topcoat dev: nothing on :3000 (start it with \`topcoat dev\` if you need the app running)"
  fi
}
[[ $in_worktree == 1 ]] || main_checkout_services

ci_line() {
  with_timeout 5 gh run list --workflow check.yml --limit 1 "$@" \
    --json conclusion,status,headSha,event,createdAt,url \
    -q '.[0] // empty | "\(.status)/\(.conclusion) on \(.headSha[0:7]) (\(.event), \(.createdAt[0:16])Z) \(.url)"' 2>/dev/null
}
if command -v gh >/dev/null 2>&1; then
  ci_dir=$(mktemp -d)
  ci_line --branch main --event push >"$ci_dir/latest" &
  ci_line --event schedule >"$ci_dir/nightly" &
  wait
  latest=$(cat "$ci_dir/latest")
  nightly=$(cat "$ci_dir/nightly")
  rm -rf "$ci_dir"
  echo "- CI (latest push to main): ${latest:-unknown}"
  echo "- CI (latest nightly, all browsers): ${nightly:-none yet}"
  if grep -Eq '/(failure|timed_out|startup_failure)' <<<"$latest$nightly"; then
    echo "  A CI run is red: tell the user before starting new work and offer to fix it (gh run view <id> --log-failed)."
  fi
else
  echo "- CI: gh not installed, status unknown"
fi
exit 0

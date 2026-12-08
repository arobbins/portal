#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
[[ -z "${CLAUDE_ALLOW_MAIN_EDITS:-}" ]] || exit 0

project=$(git -C "${CLAUDE_PROJECT_DIR:-.}" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || exit 0
tool=$(jq -r '.tool_name // empty' <<<"$input")
cwd=$(jq -r '.cwd // empty' <<<"$input")
cwd=${cwd:-$PWD}

MAIN="Blocked: Claude never changes the main checkout, so parallel sessions can't overwrite each other's work. Reading and answering need nothing; for a change, call EnterWorktree with a short task name (e.g. login-copy), then make it at the same path inside the worktree. Finished work lands on main through the commit skill (scripts/land.py)."

block() {
  printf '%s\n' "$1" >&2
  exit 2
}

existing_dir() {
  local dir=$1
  while [[ ! -d "$dir" ]]; do dir=$(dirname "$dir"); done
  printf '%s' "$dir"
}

checkout_kind() {
  local dir git_dir common_dir
  dir=$(existing_dir "$1")
  git_dir=$(git -C "$dir" rev-parse --absolute-git-dir 2>/dev/null) || { echo other; return; }
  common_dir=$(git -C "$dir" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || { echo other; return; }
  if [[ "$common_dir" != "$project" ]]; then
    echo other
  elif [[ "$git_dir" == "$common_dir" ]]; then
    echo main
  else
    echo worktree
  fi
}

runs() {
  grep -Eq "(^|[;&|(\`]|\\\$\\()[[:space:]]*([A-Z_]+=[^[:space:]]*[[:space:]]+)*(rtk[[:space:]]+)?$1" <<<"$command"
}

guard_file() {
  local file
  file=$(jq -r '.tool_input.file_path // .tool_input.notebook_path // empty' <<<"$input")
  [[ -n "$file" ]] || exit 0
  [[ "$file" == /* ]] || file="$cwd/$file"
  [[ $(checkout_kind "$(dirname "$file")") == main ]] || exit 0
  git -C "$(existing_dir "$(dirname "$file")")" check-ignore -q "$file" && exit 0
  block "$MAIN"
}

guard_main_command() {
  runs 'git[[:space:]]+(add|commit|merge|rebase|reset|checkout|switch|stash|cherry-pick|revert|pull|rm|mv|restore|am|apply|clean)([[:space:]]|$)' &&
    block "$MAIN"
  runs '(topcoat[[:space:]]+fmt|cargo[[:space:]]+fmt)' && ! grep -q -- '--check' <<<"$command" &&
    block "$MAIN"
  runs '(scripts/sqlx-prepare\.sh|cargo[[:space:]]+sqlx[[:space:]]+prepare|sqlx[[:space:]]+migrate[[:space:]]+add)' &&
    block "$MAIN"
  exit 0
}

guard_worktree_command() {
  runs 'git[[:space:]]+push([[:space:]].*)?[[:space:]:]main([[:space:]]|$)' &&
    block "Blocked: work reaches main only through scripts/land.py (the commit skill), which takes the landing lock, rebases, rechecks and fast-forwards the main checkout. Push your own branch if you need it on GitHub."
  runs 'topcoat[[:space:]]+dev([[:space:]]|$)' &&
    block "Blocked: the dev server belongs to the main checkout (:3000) and migrates the shared dev database when it starts. Check this worktree with the verify skill (its own e2e server, database and screenshots); the user sees it on :3000 once it lands."
  if runs 'sqlx[[:space:]]+(migrate[[:space:]]+(run|revert)|database[[:space:]]+(create|drop|reset|setup))' &&
    ! grep -q 'DATABASE_URL=' <<<"$command"; then
    block "Blocked: from a worktree, .env's DATABASE_URL is the shared dev database. check.sh, the Rust hook and scripts/sqlx-prepare.sh use this worktree's own database; for a manual sqlx command, prefix DATABASE_URL=<the URL scripts/worktree-database.sh prints>."
  fi
  exit 0
}

case "$tool" in
  Write | Edit | NotebookEdit) guard_file ;;
  Bash)
    command=$(jq -r '.tool_input.command // empty' <<<"$input")
    case $(checkout_kind "$cwd") in
      main) guard_main_command ;;
      worktree) guard_worktree_command ;;
    esac
    ;;
esac
exit 0

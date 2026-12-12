#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
[[ -z "${CLAUDE_ALLOW_MAIN_EDITS:-}" ]] || exit 0

project=$(git -C "${CLAUDE_PROJECT_DIR:-.}" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || exit 0
tool=$(jq -r '.tool_name // empty' <<<"$input")
cwd=$(jq -r '.cwd // empty' <<<"$input")
cwd=${cwd:-$PWD}

MAIN="Blocked: Claude never changes the main checkout, so parallel sessions can't overwrite each other's work. Reading and answering need nothing; for a change, call EnterWorktree with a short task name (e.g. login-copy), then make it at the same path inside the worktree. Finished work lands on main through the commit skill (scripts/land.py)."
PUSH="Blocked: work reaches main only through scripts/land.py (the commit skill), which takes the landing lock, requires a recorded check pass, rebases, rechecks and fast-forwards the main checkout. Push your own branch if you need it on GitHub."
DEV_DATABASE="Blocked: from a worktree, .env's DATABASE_URL is the shared dev database. check.sh, the Rust hook and scripts/sqlx-prepare.sh use this worktree's own database; for a manual sqlx command, prefix DATABASE_URL=<the URL scripts/worktree-database.sh prints>."

WORD='(^|[^[:alnum:]_./-])'
VALUE='[^[:space:];&|]+'
GIT="${WORD}git([[:space:]]+(-C|-c)[[:space:]]+${VALUE}|[[:space:]]+--[a-z-]+(=${VALUE})?)*[[:space:]]+"
GIT_WRITES='(add|commit|merge|rebase|reset|checkout|switch|stash|cherry-pick|revert|pull|rm|mv|restore|am|apply|clean)([^[:alnum:]-]|$)'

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
  grep -Eq "$WORD$1" <<<"$command"
}

git_target() {
  local dir=$cwd option
  while read -r option; do
    [[ -n "$option" ]] || continue
    option=${option//[\"\']/}
    if [[ "$option" == /* ]]; then dir=$option; else dir="$dir/$option"; fi
  done < <(grep -Eo -- "-C[[:space:]]+${VALUE}" <<<"$1" | sed -E 's/^-C[[:space:]]+//')
  printf '%s' "$dir"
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

guard_git() {
  local invocation
  grep -Eq "${GIT}push([[:space:]]+[^;&|]*)?[[:space:]:+](refs/heads/)?main([[:space:];&|]|$)" <<<"$command" &&
    block "$PUSH"
  while read -r invocation; do
    [[ -n "$invocation" ]] || continue
    [[ $(checkout_kind "$(git_target "$invocation")") == main ]] && block "$MAIN"
  done < <(grep -Eo "${GIT}${GIT_WRITES}" <<<"$command")
}

formats_another_repository() {
  local shell_syntax='[;&|$`()<>"'"'"'\\]' manifest
  [[ "$command" =~ $shell_syntax || "$command" == *$'\n'* ]] && return 1
  runs 'topcoat[[:space:]]+fmt' && return 1
  grep -Eq '(^|[[:space:]])--([[:space:]]|$)' <<<"$command" && return 1
  manifest=$(grep -Eo -- '--manifest-path[=[:space:]]+[^[:space:]]+' <<<"$command" | sed -E 's/^--manifest-path[=[:space:]]+//')
  [[ -n "$manifest" && "$manifest" != *$'\n'* && "$manifest" == /* && "$manifest" != *..* ]] || return 1
  [[ $(checkout_kind "$(dirname "$manifest")") != main ]]
}

guard_main_command() {
  runs '(topcoat[[:space:]]+fmt|cargo[[:space:]]+fmt)' && ! grep -q -- '--check' <<<"$command" &&
    ! formats_another_repository && block "$MAIN"
  { grep -q 'sqlx-prepare\.sh' <<<"$command" || runs '(cargo[[:space:]]+sqlx[[:space:]]+prepare|sqlx[[:space:]]+migrate[[:space:]]+add)'; } &&
    block "$MAIN"
}

names_database() {
  grep -Eq "DATABASE_URL=${VALUE}[[:space:]]+([A-Z_]+=[^[:space:]]*[[:space:]]+)*(cargo[[:space:]]+)?sqlx|--database-url" <<<"$command"
}

guard_worktree_command() {
  runs 'topcoat[[:space:]]+dev([[:space:]]|$)' &&
    block "Blocked: the dev server belongs to the main checkout (:3000) and migrates the shared dev database when it starts. Check this worktree with the verify skill (its own e2e server and database); the user sees it on :3000 once it lands."
  if runs '(sqlx[[:space:]]+(migrate[[:space:]]+(run|revert)|database[[:space:]]+(create|drop|reset|setup))|cargo[[:space:]]+sqlx[[:space:]]+prepare)' &&
    ! names_database; then
    block "$DEV_DATABASE"
  fi
}

case "$tool" in
  Write | Edit | NotebookEdit) guard_file ;;
  Bash)
    command=$(jq -r '.tool_input.command // empty' <<<"$input")
    if text=$(awk -f "$(dirname "${BASH_SOURCE[0]}")/heredoc-text.awk" <<<"$command"); then command=$text; fi
    guard_git
    case $(checkout_kind "$cwd") in
      main) guard_main_command ;;
      worktree) guard_worktree_command ;;
    esac
    ;;
esac
exit 0

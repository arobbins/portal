#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
[[ "$(jq -r '.tool_response.action // empty' <<<"$input")" == remove ]] || exit 0
path=$(jq -r '.tool_response.worktreePath // empty' <<<"$input")
[[ -n "$path" && ! -e "$path" ]] || exit 0
postgres="${CLAUDE_PROJECT_DIR:-}/scripts/worktree_postgres.py"
[[ ! -f "$postgres" ]] || python3 "$postgres" stop "$path" >/dev/null 2>&1
drop="${CLAUDE_PROJECT_DIR:-}/scripts/drop-scratch-databases-in-background.sh"
[[ -x "$drop" ]] || exit 0
name=${path##*/}
"$drop" "$name" || exit 0
context="Stopped worktree $name's Postgres server and dropping its scratch databases in the background (log: target/scratch-databases.log in the main checkout)."
jq -n --arg context "$context" '{hookSpecificOutput: {hookEventName: "PostToolUse", additionalContext: $context}}'

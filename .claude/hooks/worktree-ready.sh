#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
dir=$(jq -r '.tool_response.worktreePath // .cwd // empty' <<<"$input")
[[ -n "$dir" && -x "$dir/scripts/worktree-setup.sh" ]] || exit 0
context=$("$dir/scripts/worktree-setup.sh" "$dir" 2>&1)
[[ -n "$context" ]] || exit 0
jq -n --arg context "$context" '{hookSpecificOutput: {hookEventName: "PostToolUse", additionalContext: $context}}'

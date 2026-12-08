#!/usr/bin/env bash
set -uo pipefail

input=$(cat)
file=$(jq -r '.tool_input.file_path // .tool_response.filePath // empty' <<<"$input")
[[ "$file" == *.rs ]] || exit 0
[[ -f "$file" ]] || exit 0

cd "$(git -C "$(dirname "$file")" rev-parse --show-toplevel 2>/dev/null || printf '%s' "${CLAUDE_PROJECT_DIR:-.}")" || exit 0

if ! output=$(topcoat fmt --rustfmt "$file" 2>&1); then
  printf 'topcoat fmt failed on %s:\n%s\n' "$file" "$output" >&2
  exit 2
fi

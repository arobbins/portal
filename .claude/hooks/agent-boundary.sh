#!/usr/bin/env bash
set -uo pipefail

role="${1:-}"
input=$(cat)
root="${CLAUDE_PROJECT_DIR:-$(pwd)}"
tool=$(jq -r '.tool_name // empty' <<<"$input")

block() {
  printf '%s\n' "$1" >&2
  exit 2
}

relative() {
  local path="${1#"$root"/}"
  path="${path#./}"
  [[ "$path" == *.claude/worktrees/*/* ]] && path="${path#*.claude/worktrees/*/}"
  printf '%s' "$path"
}

under() {
  [[ "$target" == "$1" || "$target" == "$1"/* || "$target" == */"$1" || "$target" == */"$1"/* ]]
}

target=$(relative "$(jq -r '.tool_input.file_path // .tool_input.path // .tool_input.notebook_path // empty' <<<"$input")")
pattern=$(jq -r '.tool_input.pattern // .tool_input.glob // empty' <<<"$input")
command=$(jq -r '.tool_input.command // empty' <<<"$input")

scenario_writer() {
  case "$tool" in
    Read | Grep | Glob)
      [[ "$target$pattern" == *.recall* || "$target$pattern" == *.claude/projects* ]] &&
        block "Blocked: past sessions (.recall/, ~/.claude/projects/) hold the implementation and the holdout scenarios; work without them."
      { under src || [[ "$pattern" == src/* || "$pattern" == *"/src/"* ]]; } &&
        block "Blocked: the scenario writer judges the build independently, so it never reads the implementation (src/). Work from the spec, e2e/support/ and the pages as a user sees them."
      [[ "$tool" != "Read" && -z "$target" && "$pattern" != e2e/* && "$pattern" != specs/* ]] &&
        block "Blocked: search with a path under e2e/ or specs/, so the search can't reach src/."
      ;;
    Write | Edit)
      [[ "$target" == e2e/scenarios/* || "$target" == e2e/support/* ]] ||
        block "Blocked: the scenario writer only writes e2e/scenarios/ and e2e/support/."
      ;;
    Bash)
      grep -Eq 'recall\.py|\.recall|sessions\.sqlite|\.claude/projects' <<<"$command" &&
        block "Blocked: past sessions (scripts/recall.py, .recall/, ~/.claude/projects/) hold the implementation and the holdout scenarios; work without them."
      grep -Eq '(^|[^[:alnum:]_.])src(/|[[:space:]]|$)|\.rs([^[:alnum:]]|$)' <<<"$command" &&
        block "Blocked: the scenario writer never reads the implementation (src/, *.rs)."
      if grep -Eq '(^|[[:space:];|&(])(grep|egrep|rg|ag|find|fd|tree)([[:space:]]|$)' <<<"$command" &&
        ! grep -Eq '(e2e|specs)/' <<<"$command"; then
        block "Blocked: searches must name a path under e2e/ or specs/, so they can't reach src/."
      fi
      ;;
  esac
}

spec_builder() {
  case "$tool" in
    Write | Edit)
      { under e2e/scenarios || under specs; } &&
        block "Blocked: the builder never edits specs or scenarios. If a scenario can't pass as written, stop and report the conflict; the main session drafts a spec amendment."
      ;;
    Read | Grep | Glob)
      [[ "$target$pattern" == *.recall* || "$target$pattern" == *.claude/projects* ]] &&
        block "Blocked: past sessions (.recall/, ~/.claude/projects/) hold the implementation and the holdout scenarios; work without them."
      { under e2e/scenarios || [[ "$target" == *e2e/scenarios* || "$pattern" == *scenarios* ]]; } &&
        block "Blocked: the scenarios are a holdout. Build from the spec; run them with 'npx playwright test scenarios/<name>.spec.ts' and read the failure output."
      ;;
    Bash)
      grep -Eq 'recall\.py|\.recall|sessions\.sqlite|\.claude/projects' <<<"$command" &&
        block "Blocked: past sessions (scripts/recall.py, .recall/, ~/.claude/projects/) hold the implementation and the holdout scenarios; work without them."
      if grep -Eq '(^|[[:space:];|&(])(grep|egrep|rg|ag|find|fd|tree)([[:space:]]|$)' <<<"$command" &&
        ! grep -Eq '(^|[[:space:]"'"'"'=])(\./)?(src|assets|migrations|scripts|\.claude|e2e/tests|e2e/support|specs)(/|[[:space:]"'"'"']|$)' <<<"$command"; then
        block "Blocked: searches must name a path (src/, assets/, migrations/, e2e/tests/, …), so they can't reach the holdout scenarios."
      fi
      if grep -q 'scenarios' <<<"$command" && ! grep -Eq 'playwright test|check-summary\.sh|check_conventions\.py' <<<"$command"; then
        block "Blocked: the scenarios are a holdout. Run them with Playwright or check, but don't read them."
      fi
      grep -Eq '(>|tee|sed -i|mv|cp|rm)[^|;&]*(e2e/scenarios|specs/)' <<<"$command" &&
        block "Blocked: the builder never edits specs or scenarios."
      ;;
  esac
}

explorer() {
  case "$tool" in
    mcp__playwright*__browser_run_code_unsafe)
      block "Blocked: run_code_unsafe runs outside the page and can read any file. Use the other browser tools."
      ;;
    mcp__playwright*__browser_navigate | mcp__playwright*__browser_tabs)
      local url
      url=$(jq -r '.tool_input.url // empty' <<<"$input")
      [[ -z "$url" || "$url" == http://localhost:3099* || "$url" == http://127.0.0.1:3099* ]] ||
        block "Blocked: the explorer only browses the explore server (http://localhost:3099). Read emails with Read and Glob on e2e/.explore-mail/."
      ;;
    mcp__playwright*__* | mcp__webserver__send_feedback | SubagentHandback | ToolSearch) ;;
    Read | Grep | Glob)
      local place="${target:-$pattern}"
      [[ "$place" != *..* ]] && [[ "$place" == specs || "$place" == specs/* || "$place" == e2e/explore* || "$place" == e2e/.explore-mail* ]] ||
        block "Blocked: the explorer judges the app as a user would. Read only specs/, e2e/explore/ (assignments) and e2e/.explore-mail/ (the emails the app sent)."
      ;;
    Bash)
      [[ "$command" =~ ^ls(\ -[a-zA-Z]+)?\ ([^[:space:];|&\`\$\(\)]*/)?e2e/\.explore-mail/?$ ]] ||
        block "Blocked: the explorer's only shell command is listing its emails: ls e2e/.explore-mail/"
      ;;
    *)
      block "Blocked: the explorer only uses the browser, reads specs, assignments and emails, and reports with send_feedback."
      ;;
  esac
}

case "$role" in
  explorer) explorer ;;
  scenario-writer) scenario_writer ;;
  spec-builder) spec_builder ;;
esac
exit 0

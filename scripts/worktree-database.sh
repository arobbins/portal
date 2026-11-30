#!/usr/bin/env bash
set -euo pipefail

worktree_slug() {
  local git_dir common_dir
  git_dir=$(git rev-parse --absolute-git-dir)
  common_dir=$(git rev-parse --path-format=absolute --git-common-dir)
  [[ "$git_dir" == "$common_dir" ]] && return 0
  basename "$(git rev-parse --show-toplevel)" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9]+/_/g; s/^_+|_+$//g'
}

dev_database_url() {
  local line
  line=$(grep -E '^DATABASE_URL=' .env 2>/dev/null | head -1 || true)
  line=${line#DATABASE_URL=}
  line=${line#\"}
  printf '%s' "${line%\"}"
}

database_url_for() {
  local base query
  base=${1%%\?*}
  query=""
  [[ "$1" == *\?* ]] && query="?${1#*\?}"
  printf '%s_%s_%s%s' "$base" "$2" "$3" "$query"
}

main() {
  cd "$(git rev-parse --show-toplevel)"
  local slug dev url
  slug=${2:-$(worktree_slug)}
  [[ -n "$slug" ]] || exit 0
  dev=$(dev_database_url)
  [[ -n "$dev" ]] || { echo "No DATABASE_URL in .env to derive the worktree's database from" >&2; exit 1; }
  case "${1:-build}" in
    build)
      url=$(database_url_for "$dev" "$slug" build)
      DATABASE_URL="$url" sqlx database create >&2
      DATABASE_URL="$url" sqlx migrate run >&2
      printf '%s\n' "$url"
      ;;
    drop)
      for kind in build test; do
        DATABASE_URL=$(database_url_for "$dev" "$slug" "$kind") sqlx database drop -y >&2 || true
      done
      ;;
    *) echo "usage: scripts/worktree-database.sh [build | drop [worktree slug]]" >&2; exit 2 ;;
  esac
}

main "$@"

#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ -z "${DATABASE_URL:-}" ]]; then
  worktree_database=$(scripts/worktree-database.sh)
  [[ -z "$worktree_database" ]] || export DATABASE_URL="$worktree_database"
fi

touch src/main.rs
cargo sqlx prepare -- --all-targets

#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ -z "${DATABASE_URL:-}" ]]; then
  worktree_database=$(scripts/worktree-database.sh)
  [[ -z "$worktree_database" ]] || export DATABASE_URL="$worktree_database"
fi

stamp=target/claude-check/sqlx-prepared
roots=(src/main.rs build.rs)

fingerprint() {
  {
    printf '%s\n' "${DATABASE_URL:-}"
    git ls-files -co --exclude-standard -- '*.rs' 'migrations/*' Cargo.toml Cargo.lock '.sqlx/*' | sort | xargs shasum 2>/dev/null
  } | shasum | cut -d' ' -f1
}

if [[ -f "$stamp" && "$(cat "$stamp")" == "$(fingerprint)" ]]; then
  echo "Query data already matches this code and database; skipped."
  exit 0
fi

saved=$(mktemp -d)
for root in "${roots[@]}"; do touch -r "$root" "$saved/${root//\//_}"; done
touch src/main.rs
cargo sqlx prepare -- --all-targets
for root in "${roots[@]}"; do touch -r "$saved/${root//\//_}" "$root"; done
rm -rf "$saved"

mkdir -p "$(dirname "$stamp")"
fingerprint >"$stamp"

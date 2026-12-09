#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
scratch=$(perl -e 'alarm shift; exec @ARGV' 15 scripts/scratch-databases.sh list 2>/dev/null) || exit 0
[[ -n "$scratch" && "$scratch" != "No scratch databases." ]] || exit 0
count=$(wc -l <<<"$scratch" | tr -d ' ')
scripts/drop-scratch-databases-in-background.sh || exit 0
echo "- Scratch databases of removed worktrees: $count, dropping in the background (log: target/scratch-databases.log)"

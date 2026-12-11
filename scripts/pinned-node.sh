#!/usr/bin/env bash
set -uo pipefail

cd "$(dirname "$0")/.." || exit 0
wanted=$(tr -d '[:space:]' <.node-version 2>/dev/null)
[[ -n "$wanted" ]] || exit 0

for dir in "${NVM_DIR:-$HOME/.nvm}"/versions/node/v"$wanted".*/bin; do
  version=${dir%/bin}
  if [[ -x "$dir/node" ]]; then echo "${version##*/v} $dir"; fi
done | sort -t. -k1,1n -k2,2n -k3,3n | tail -1 | cut -d' ' -f2-

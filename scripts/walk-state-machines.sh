#!/usr/bin/env bash
set -uo pipefail

cd "$(dirname "$0")/.."
minutes=${1:-30}
walks=${STATE_MACHINE_WALKS:-500}
log=target/state-machines/walks/soak.log
mkdir -p target/state-machines/walks
: >"$log"

SQLX_OFFLINE=false cargo test --no-run --target-dir target/walks >/dev/null 2>&1 \
  || { echo "The tests don't build: run cargo test to see why."; exit 1; }

deadline=$(( $(date +%s) + minutes * 60 ))
rounds=0
while (( $(date +%s) < deadline )); do
  seed=$(od -An -N8 -tu8 /dev/urandom | tr -d ' ')
  rounds=$((rounds + 1))
  if ! STATE_MACHINE_WALK_SEED=$seed STATE_MACHINE_WALKS=$walks SQLX_OFFLINE=false \
      cargo test --target-dir target/walks tests::walk:: >>"$log" 2>&1; then
    echo "Round $rounds (seed $seed) found a walk that breaks a model:"
    grep -A40 -E "walk [0-9]+ broke" "$log" | grep -B40 -m1 "^Replay:" || tail -40 "$log"
    exit 1
  fi
done
echo "$rounds rounds of $walks walks per machine, no model broken in $minutes minutes."

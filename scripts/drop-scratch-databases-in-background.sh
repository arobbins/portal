#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV or die "exec: $!"' \
  nice -n 10 scripts/scratch-databases.sh drop "$@" \
  >>target/scratch-databases.log 2>&1 </dev/null &

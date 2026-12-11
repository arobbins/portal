#!/usr/bin/env bash
set -euo pipefail

count=${1:-2}
if [[ ! "$count" =~ ^[1-3]$ ]]; then
  echo "usage: scripts/workers.sh [count]: 1 to 3 workers (default 2); more slow every build (worktrees.md)" >&2
  exit 2
fi

common=$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-common-dir)
main=$(dirname "$common")

worker=(claude --permission-mode auto /next)
running=$(ps -axo args= | grep -cxF "${worker[*]}" || true)
open=$(cd "$main" && python3 "$(dirname "$0")/work_queue.py" summary)
if ((running >= count)); then
  echo "$running workers already running (the next skill). Queue: ${open:-empty}."
  exit 0
fi

for n in $(seq $((running + 1)) "$count"); do
  rex run --interactive --focus=false --cwd "$main" --label "worker $n" -- "${worker[@]}"
done

started=$((count - running))
plural=s
((started != 1)) || plural=
already=
((running == 0)) || already=" ($running already running)"
echo "Started $started worker$plural$already in Rex tabs (the next skill, in $main). Queue: ${open:-empty}."

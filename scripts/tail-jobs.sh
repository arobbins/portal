#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
interval="${1:-2}"
case "$interval" in
  ''|*[!0-9.]*) echo "usage: $0 [seconds between polls]" >&2; exit 2 ;;
esac
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
: > "$dir/old"
echo "Following jobs: queued, attempt, done, failed (Ctrl-C stops)"
while true; do
  scripts/sql.sh "SELECT id, kind, status, attempts, coalesce(left(last_error, 120), '') err FROM jobs WHERE status = 'queued' OR created_at > now() - interval '1 day' ORDER BY id" \
    | grep '^{' | jq -r '[.id, .kind, .status, .attempts, .err] | map(tostring) | @tsv' > "$dir/new" || true
  awk -F'\t' -v now="$(date +%T)" '
    FILENAME == ARGV[1] { kind[$1] = $2; status[$1] = $3; tries[$1] = $4; next }
    { seen[$1] = 1 }
    !($1 in status) { print now "  " $3 "  " $2 " #" $1 (($5 != "") ? "  " $5 : ""); next }
    $3 != status[$1] { print now "  " $3 "  " $2 " #" $1 "  after " $4 " attempts  " $5; next }
    $4 != tries[$1] { print now "  attempt " $4 "  " $2 " #" $1 (($5 != "") ? "  last error: " $5 : "") }
    END { for (id in status) if (!(id in seen) && status[id] == "queued") print now "  done  " kind[id] " #" id }
  ' "$dir/old" "$dir/new"
  mv "$dir/new" "$dir/old"
  sleep "$interval"
done

#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
interval="${1:-2}"
case "$interval" in
  ''|*[!0-9.]*) echo "usage: $0 [seconds between polls]" >&2; exit 2 ;;
esac
last=$(scripts/sql.sh "SELECT coalesce(max(id),0) m FROM account_events" | jq -r .m)
case "$last" in
  ''|*[!0-9]*) echo "Couldn't read account_events (is the dev database up?)" >&2; exit 1 ;;
esac
echo "Following account events after #$last (Ctrl-C stops)"
while true; do
  rows=$(scripts/sql.sh "SELECT id, created_at::time(0) t, user_id, kind, channel, detail::text detail FROM account_events WHERE id > $last ORDER BY id LIMIT 500" | grep '^{' || true)
  if [ -n "$rows" ]; then
    echo "$rows" | jq -r '"\(.t)  \(.kind)  user \(.user_id)  \(.channel)\(if .detail == "{}" then "" else "  " + .detail end)"'
    last=$(echo "$rows" | tail -1 | jq -r .id)
  fi
  sleep "$interval"
done

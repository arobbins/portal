#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
root=$(pwd)
label=dev.webserver.nightly
agents=${NIGHTLY_AGENTS_DIR:-$HOME/Library/LaunchAgents}
launchctl=${LAUNCHCTL:-launchctl}
plist="$agents/$label.plist"
mkdir -p "$agents" target

cat >"$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key>
  <array><string>/bin/zsh</string><string>-lic</string><string>exec "$root/scripts/nightly.sh"</string></array>
  <key>StartCalendarInterval</key>
  <dict><key>Hour</key><integer>3</integer><key>Minute</key><integer>0</integer></dict>
  <key>StandardOutPath</key><string>$root/target/nightly-launchd.log</string>
  <key>StandardErrorPath</key><string>$root/target/nightly-launchd.log</string>
</dict>
</plist>
EOF

"$launchctl" bootout "gui/$(id -u)/$label" >/dev/null 2>&1 || true
"$launchctl" bootstrap "gui/$(id -u)" "$plist"
echo "Installed $plist: scripts/nightly.sh runs at 03:00 (at the next wake if the Mac was asleep)."

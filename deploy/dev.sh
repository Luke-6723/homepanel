#!/usr/bin/env bash
# Runs a development copy beside an installed panel, with its own socket, port and
# database. Needs sudo for the agent. Stop it with Ctrl+C.
# Usage: deploy/dev.sh NAME PORT, then open http://localhost:PORT
set -euo pipefail

if [[ $# -ne 2 || ! $1 =~ ^[a-z-]+$ || ! $2 =~ ^[0-9]+$ ]]; then
  echo "Usage: deploy/dev.sh NAME PORT" >&2
  exit 2
fi

cd "$(dirname "$0")/.."
state="/var/lib/homepanel-dev-$1"
socket="/run/homepanel-dev-$1.sock"
agent="homepanel-dev-$1"

[[ -d web/dist/assets ]] || npm run build
cargo build
sudo install -d -m 0700 "$state"

stop() {
  sudo systemctl stop "$agent" 2>/dev/null || true
  sudo rm -f "$socket"
}
trap stop EXIT
stop
# The same sandbox as the installed agent, so that its limits show up here too.
sandbox=()
while read -r property; do
  sandbox+=(--property="$property")
done < <(grep -E '^(UMask|Restrict|Private|Protect|ReadWrite|Lock|Memory|SystemCall|Watchdog|TimeoutAbort)' deploy/homepanel-agent.service)
sandbox+=(--property=ExecStopPost="$PWD/target/debug/homepanel release-fan")
if [[ -n ${HOMEPANEL_SYS:-} ]]; then
  sandbox+=(--setenv=HOMEPANEL_SYS="$HOMEPANEL_SYS")
fi
sudo systemd-run --quiet --collect --unit="$agent" "${sandbox[@]}" \
  --setenv=HOMEPANEL_STATE="$state" --setenv=HOMEPANEL_SOCKET="$socket" \
  --setenv=HOMEPANEL_WEB_USER="$(id -un)" "$PWD/target/debug/homepanel" agent

HOMEPANEL_ORIGIN="http://localhost:$2" HOMEPANEL_LISTEN="127.0.0.1:$2" \
  HOMEPANEL_SOCKET="$socket" target/debug/homepanel web

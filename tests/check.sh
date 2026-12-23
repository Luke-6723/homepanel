#!/usr/bin/env bash
# Runs every check of the project, the independent ones at the same time.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

logs="$(mktemp -d)"
trap 'rm -rf "$logs"' EXIT

run() {
  local name=$1
  shift
  if "$@" >"$logs/$name" 2>&1; then
    echo "ok      $name"
    return
  fi
  echo "FAILED  $name"
  tail -n 60 "$logs/$name"
  touch "$logs/failed"
}

run lint npm run -s lint &
run typecheck npm run -s typecheck &
run frontend-tests npm test &
run shellcheck shellcheck deploy/install.sh tests/check.sh deploy/dev.sh \
  tests/remote_access_network.sh &
{
  run frontend-build npm run build
  run fmt cargo fmt --check
  run clippy cargo clippy --all-targets -- -D warnings
  run rust-tests cargo test
} &
wait

[[ ! -e $logs/failed ]]

#!/usr/bin/env bash
# Runs every test-*.sh next to this script. Exits non-zero if any fails.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

status=0
for test in "$HERE"/test-*.sh; do
  if "$test"; then
    echo "== PASS $(basename "$test")"
  else
    echo "== FAIL $(basename "$test")"
    status=1
  fi
done
exit "$status"

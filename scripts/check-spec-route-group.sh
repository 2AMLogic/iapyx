#!/usr/bin/env bash
# check-spec-route-group.sh — the spec-route path check for a merge group.
#
#   scripts/check-spec-route-group.sh --base <sha> --head <sha>
#
# The spec route (CONTRIBUTING.md) is a rule about one pull request: a change
# under docs/specs/ comes with nothing else but its row in docs/sources.md. A
# merge queue's candidate commit can stack several pull requests on its base,
# so checking base..head as one diff would fail a specification pull request
# queued beside a code pull request. This walks the first-parent commits from
# base to head and runs check-spec-route.sh on each against its first parent.
#
# Exit: 0 every change passes; 1 a change breaks the rule; 2 the range could
# not be resolved. A missing base or head is an error, never a pass.
set -euo pipefail

ME="$(basename "$0" .sh)"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/check-spec-route.sh"

base=''
head=''
while [ "$#" -gt 0 ]; do
  option="$1"
  case "$option" in
    --base | --head) ;;
    *) echo "$ME: unknown argument: $option" >&2; exit 2 ;;
  esac
  if [ "$#" -lt 2 ]; then
    echo "$ME: $option needs a commit" >&2
    exit 2
  fi
  case "$option" in
    --base) base="$2" ;;
    --head) head="$2" ;;
  esac
  shift 2
done

for name in base head; do
  ref="${!name}"
  if [ -z "$ref" ]; then
    echo "$ME: --$name is required" >&2
    exit 2
  fi
  git rev-parse -q --verify "$ref^{commit}" >/dev/null || {
    echo "$ME: not a commit: $ref" >&2
    exit 2
  }
done

commits="$(git rev-list --first-parent --reverse "$base..$head")"
if [ -z "$commits" ]; then
  echo "$ME: no commits between $base and $head" >&2
  exit 2
fi

status=0
while IFS= read -r commit; do
  echo "$ME: checking $commit"
  rc=0
  "$CHECK" --base "$commit^1" --head "$commit" || rc=$?
  if [ "$rc" -gt 1 ]; then
    exit "$rc"
  fi
  if [ "$rc" -eq 1 ]; then
    status=1
  fi
done <<<"$commits"
exit "$status"

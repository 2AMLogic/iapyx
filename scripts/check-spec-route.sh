#!/usr/bin/env bash
# Fails a pull request that touches both docs/specs/ and a path outside it.
#
# The spec route (CONTRIBUTING.md, "The spec route for copyleft sources")
# keeps reading sessions and implementing sessions apart: a session that has
# opened copyleft source writes a specification and nothing else, so its pull
# request touches docs/specs/ and docs/sources.md and nothing else. This
# check makes that rule mechanical.
#
# Usage: scripts/check-spec-route.sh [--base <ref>] [--head <ref>]
#   --base  the branch the pull request targets (default: origin/main, else main)
#   --head  the pull request's tip (default: HEAD)
#
# The paths checked are those of `git diff` from the merge base to the head:
# the set the forge shows under "Files changed".
# Exit: 0 the route is respected, 1 it is not, 2 the check could not run.
set -euo pipefail

ME="$(basename "$0" .sh)"
SPEC_DIR=docs/specs/
SOURCES=docs/sources.md

base=''
head=''
while [ "$#" -gt 0 ]; do
  option="$1"
  case "$option" in
    --base | --head) ;;
    *) echo "$ME: unknown argument: $option" >&2; exit 2 ;;
  esac
  if [ "$#" -lt 2 ]; then
    echo "$ME: $option needs a ref" >&2
    exit 2
  fi
  case "$option" in
    --base) base="$2" ;;
    --head) head="$2" ;;
  esac
  shift 2
done

top="$(git rev-parse --show-toplevel)" || {
  echo "$ME: not inside a git repository" >&2
  exit 2
}
cd "$top"

if [ -z "$head" ]; then
  head=HEAD
fi
if [ -z "$base" ]; then
  if git rev-parse -q --verify origin/main >/dev/null; then
    base=origin/main
  else
    base=main
  fi
fi

for ref in "$base" "$head"; do
  git rev-parse -q --verify "$ref^{commit}" >/dev/null || {
    echo "$ME: not a commit: $ref" >&2
    exit 2
  }
done
if ! merge_base="$(git merge-base "$base" "$head")"; then
  echo "$ME: no merge base for $base and $head" >&2
  exit 2
fi

spec_touched=0
outside=()
# --no-renames reports a move as the deletion of the old path and the
# addition of the new one, so both sides of it are checked.
while IFS= read -r -d '' path; do
  case "$path" in
    "$SPEC_DIR"*) spec_touched=1 ;;
    "$SOURCES") ;;
    *) outside+=("$path") ;;
  esac
done < <(git diff --name-only --no-renames -z "$merge_base" "$head")

if [ "$spec_touched" -eq 0 ]; then
  echo "$ME: $base..$head touches nothing under $SPEC_DIR"
  exit 0
fi
if [ "${#outside[@]}" -eq 0 ]; then
  echo "$ME: a spec pull request: changes stay under $SPEC_DIR and in $SOURCES"
  exit 0
fi

{
  echo "$ME: this pull request touches $SPEC_DIR and paths outside it:"
  printf '  %s\n' "${outside[@]}"
  cat <<EOF

The spec route keeps a reading session's pull request to $SPEC_DIR and
$SOURCES (CONTRIBUTING.md, "The spec route for copyleft sources"): a session
that has opened copyleft source writes no engine code. Split the pull
request; the engine change is its own.
EOF
} >&2
exit 1

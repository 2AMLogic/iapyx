#!/usr/bin/env bash
# Tests for scripts/check-spec-route.sh.
#
# Builds a throwaway repository whose main branch holds a spec directory and
# engine code, gives it one branch per pull-request shape, and asserts the
# check's exit code for each: 0 when the pull request respects the spec route,
# 1 when it does not, 2 when the check cannot run.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/../check-spec-route.sh"

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT

REPO="$SCRATCH/repo"
git init -q -b main "$REPO"
git -C "$REPO" config user.email builder@example.com
git -C "$REPO" config user.name builder

pass=0
fail=0

write() {
  mkdir -p "$REPO/$(dirname "$1")"
  printf '%s\n' "$2" > "$REPO/$1"
}

# branch <name> <path>...: a branch off main that adds a line to each path
# and commits. With no path it only creates the branch.
branch() {
  local name="$1"
  shift
  git -C "$REPO" checkout -q -b "$name" main
  [ "$#" -gt 0 ] || return 0
  local p
  for p in "$@"; do
    write "$p" "change on $name"
  done
  git -C "$REPO" add -A
  git -C "$REPO" commit -q -m "$name"
}

# record <name> <want-exit> <got-exit> <output> <text the output must contain>
record() {
  local name="$1" want="$2" got="$3" output="$4" must="${5:-}"
  if [ "$got" -eq "$want" ] && [[ -z "$must" || "$output" == *"$must"* ]]; then
    pass=$((pass + 1))
    echo "ok   $name"
  else
    fail=$((fail + 1))
    echo "FAIL $name: expected exit $want${must:+ naming \"$must\"}, got $got"
    printf '%s\n' "$output" | sed 's/^/     | /'
  fi
}

# expect <name> <want-exit> <head-ref> [<text the output must contain>]
expect() {
  local name="$1" want="$2" head_ref="$3" must="${4:-}" got output
  output="$(cd "$REPO" && "$CHECK" --base main --head "$head_ref" 2>&1)" && got=0 || got=$?
  record "$name" "$want" "$got" "$output" "$must"
}

write docs/specs/README.md '# Specifications'
write docs/sources.md '# Sources'
write iapyx/src/lib.rs '//! engine'
write CONTRIBUTING.md '# Contributing'
git -C "$REPO" add -A
git -C "$REPO" commit -q -m base

branch spec-only docs/specs/event-order.md
branch spec-and-sources docs/specs/event-order.md docs/sources.md
branch nested-spec-only docs/specs/kernel/event-order.md
branch spec-and-sources-and-engine docs/specs/event-order.md docs/sources.md iapyx/src/lib.rs
branch spec-and-engine docs/specs/event-order.md iapyx/src/lib.rs
branch spec-and-test docs/specs/event-order.md tests/event_order.rs
branch spec-and-contributing docs/specs/event-order.md CONTRIBUTING.md
branch spec-and-workflow docs/specs/event-order.md .github/workflows/ci.yml
branch engine-only iapyx/src/lib.rs tests/event_order.rs
branch spec-like-name-outside docs/specs.md iapyx/src/lib.rs

branch delete-spec-and-engine
git -C "$REPO" rm -q docs/specs/README.md
write iapyx/src/lib.rs 'change on delete-spec-and-engine'
git -C "$REPO" add -A
git -C "$REPO" commit -q -m delete-spec-and-engine

branch rename-spec-out
git -C "$REPO" mv docs/specs/README.md iapyx/spec-notes.md
git -C "$REPO" commit -q -m rename-spec-out

expect 'a pull request that touches only docs/specs/ passes' 0 spec-only
expect 'docs/specs/ plus docs/sources.md passes' 0 spec-and-sources
expect 'a nested file under docs/specs/ is a spec path' 0 nested-spec-only
expect 'docs/specs/ plus engine code fails' 1 spec-and-engine iapyx/src/lib.rs
expect 'docs/specs/ plus tests fails' 1 spec-and-test tests/event_order.rs
expect 'docs/specs/ plus docs/sources.md plus engine code fails' 1 spec-and-sources-and-engine iapyx/src/lib.rs
expect 'docs/specs/ plus CONTRIBUTING.md fails' 1 spec-and-contributing CONTRIBUTING.md
expect 'docs/specs/ plus a workflow fails' 1 spec-and-workflow .github/workflows/ci.yml
expect 'a pull request that touches no spec path is unconstrained' 0 engine-only
expect 'docs/specs.md is not under docs/specs/' 0 spec-like-name-outside
expect 'deleting a spec plus engine code fails' 1 delete-spec-and-engine iapyx/src/lib.rs
expect 'moving a spec out of docs/specs/ counts as touching both sides' 1 rename-spec-out iapyx/spec-notes.md

git -C "$REPO" checkout -q spec-and-engine
got=0
output="$(cd "$REPO" && "$CHECK" --base main 2>&1)" || got=$?
record 'without --head the check reads HEAD' 1 "$got" "$output" iapyx/src/lib.rs

got=0
output="$(cd "$REPO" && "$CHECK" --base no-such-ref --head main 2>&1)" || got=$?
record 'an unreadable base is an error, not a pass' 2 "$got" "$output"

got=0
output="$(cd "$REPO" && "$CHECK" --base 2>&1)" || got=$?
record 'a missing ref is a usage error' 2 "$got" "$output"

echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]

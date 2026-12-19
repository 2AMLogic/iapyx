#!/usr/bin/env bash
# Tests for scripts/check-spec-route-group.sh against a throwaway repository
# whose main branch receives one merge commit per pull request, as a merge
# queue builds it.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/../check-spec-route-group.sh"

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT

REPO="$SCRATCH/repo"
git init -q -b main "$REPO"
git -C "$REPO" config user.email builder@example.com
git -C "$REPO" config user.name builder
git -C "$REPO" config commit.gpgsign false

pass=0
fail=0

# land <name> <path>...: a branch off main that adds a line to each path,
# merged back with a merge commit.
land() {
  local name="$1" p
  shift
  git -C "$REPO" checkout -q -b "$name" main
  for p in "$@"; do
    mkdir -p "$REPO/$(dirname "$p")"
    printf '%s\n' "change on $name" >>"$REPO/$p"
  done
  git -C "$REPO" add -A
  git -C "$REPO" commit -q -m "$name"
  git -C "$REPO" checkout -q main
  git -C "$REPO" merge -q --no-ff -m "merge $name" "$name"
}

# expect <name> <want-exit> <base> <head>
expect() {
  local name="$1" want="$2" got output
  shift 2
  output="$(cd "$REPO" && "$CHECK" "$@" 2>&1)" && got=0 || got=$?
  if [ "$got" -eq "$want" ]; then
    pass=$((pass + 1))
    echo "ok   $name"
  else
    fail=$((fail + 1))
    echo "FAIL $name: expected exit $want, got $got"
    printf '%s\n' "$output" | sed 's/^/     | /'
  fi
}

mkdir -p "$REPO/docs/specs" "$REPO/iapyx/src"
printf '%s\n' '# Sources' >"$REPO/docs/sources.md"
printf '%s\n' '//! engine' >"$REPO/iapyx/src/lib.rs"
git -C "$REPO" add -A
git -C "$REPO" commit -q -m base
base="$(git -C "$REPO" rev-parse HEAD)"

land spec-only docs/specs/event-order.md docs/sources.md
after_spec="$(git -C "$REPO" rev-parse HEAD)"
land engine-only iapyx/src/lib.rs
after_engine="$(git -C "$REPO" rev-parse HEAD)"
land mixed docs/specs/strengths.md iapyx/src/lib.rs
after_mixed="$(git -C "$REPO" rev-parse HEAD)"

expect 'a group of one spec pull request passes' 0 --base "$base" --head "$after_spec"
expect 'a spec pull request queued beside an engine pull request passes' 0 --base "$base" --head "$after_engine"
expect 'a mixed pull request fails inside a larger group' 1 --base "$base" --head "$after_mixed"
expect 'a group of only the mixed pull request fails' 1 --base "$after_engine" --head "$after_mixed"
expect 'a missing base is an error' 2 --head "$after_spec"
expect 'an empty base is an error' 2 --base '' --head "$after_spec"
expect 'a base that is not a commit is an error' 2 --base 0000000000000000000000000000000000000000 --head "$after_spec"
expect 'an empty range is an error' 2 --base "$after_spec" --head "$after_spec"
expect 'an unknown argument is an error' 2 --range x

echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]

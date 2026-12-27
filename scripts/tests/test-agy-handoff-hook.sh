#!/usr/bin/env bash
# Tests the SessionStart path of the patched Antigravity bridge
# (.claude/skills/repo/hooks/guard-agy-bridge.sh, pinned in .repo/resync-ignore):
# it announces only a note Git confirms is untracked, and never quotes it.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BRIDGE="$HERE/../../.claude/skills/repo/hooks/guard-agy-bridge.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
unset LOOM_ROLE GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
export GIT_CEILING_DIRECTORIES="$TMP"

failures=0

# run_hook <dir> - the bridge's answer to a SessionStart in <dir>.
run_hook() {
  jq -cn --arg cwd "$1" '{hookEventName:"SessionStart", cwd:$cwd}' | "$BRIDGE"
}

# silent <name> <dir>
silent() {
  local out
  out="$(run_hook "$2")"
  if [[ "$out" != "{}" ]]; then
    echo "FAIL $1: expected {}, got $out"
    failures=$((failures + 1))
  fi
}

# new_repo <name> - a repository holding a local handoff note.
new_repo() {
  local dir="$TMP/$1"
  git init -q "$dir"
  mkdir "$dir/.claude"
  echo "note-contents-marker" >"$dir/.claude/handoff.md"
  printf '%s\n' "$dir"
}

repo="$(new_repo untracked)"
out="$(run_hook "$repo")"
if [[ "$out" != *".claude/handoff.md"* || "$out" == *note-contents-marker* ]]; then
  echo "FAIL untracked note: expected the fixed notice, got $out"
  failures=$((failures + 1))
fi

echo "/.claude/handoff.md" >"$repo/.gitignore"
if [[ "$(run_hook "$repo")" != "$out" ]]; then
  echo "FAIL ignored note: expected the same notice as an untracked one"
  failures=$((failures + 1))
fi

repo="$(new_repo tracked)"
git -C "$repo" add -f .claude/handoff.md
silent "tracked note" "$repo"

repo="$(new_repo bad-index)"
echo "not an index" >"$repo/.git/index"
silent "Git listing fails" "$repo"

mkdir -p "$TMP/no-repo/.claude"
echo "note-contents-marker" >"$TMP/no-repo/.claude/handoff.md"
silent "no worktree" "$TMP/no-repo"

repo="$(new_repo symlink)"
mv "$repo/.claude/handoff.md" "$TMP/outside.md"
ln -s "$TMP/outside.md" "$repo/.claude/handoff.md"
silent "symlinked note" "$repo"

[[ "$failures" -eq 0 ]]

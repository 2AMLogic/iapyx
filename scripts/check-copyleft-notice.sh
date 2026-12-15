#!/usr/bin/env bash
# Fails when a tracked file outside the vendored trees carries GPL, AGPL or
# LGPL notice text.
#
# iapyx is MIT-licensed and written from scratch (CONTRIBUTING.md, "The one
# hard rule"), so a copyleft notice in a tracked file means that source was
# pasted in rather than learned from. The scan covers the files git tracks,
# so what it checks is what a commit would ship.
#
# Usage: scripts/check-copyleft-notice.sh    (from anywhere in the repository)
# Exit: 0 no notice found, 1 a notice was found, 2 the scan could not run.
set -euo pipefail

ME="$(basename "$0" .sh)"

top="$(git rev-parse --show-toplevel)" || {
  echo "$ME: not inside a git repository" >&2
  exit 2
}
cd "$top"

# Notice text that marks a file as GPL, AGPL or LGPL. Each alternative is a
# form a real header carries. The match is case-insensitive.
PATTERNS=(
  # the title every GPL, LGPL and AGPL notice carries, whichever line break
  # the header wraps it at
  'General Public License'
  # SPDX identifiers and short forms: GPL-2.0, LGPL-3.0-only, AGPLv3, "GPL 2"
  '(^|[^A-Za-z0-9_])(A?GPL|LGPL)v?[ -]?[0-9]'
)

# Trees checked in as installed tooling rather than as iapyx's own code.
# Loom installs and resyncs them wholesale, so their contents are their
# upstream's and not this project's to edit.
VENDORED_TREES=(
  .loom/
  .claude/
  .codex/
  .agents/
)

# Files that name the copyleft licences without being under them. Add an
# entry only with a reason a reviewer can check.
EXEMPT_FILES=(
  CONTRIBUTING.md                       # the boundary table names each source's licence
  docs/sources.md                       # the sources register names each source's licence
  scripts/check-copyleft-notice.sh      # the patterns themselves
  scripts/tests/test-copyleft-notice.sh # plants a header to prove the scan fails
)

args=()
for pattern in "${PATTERNS[@]}"; do
  args+=(-e "$pattern")
done
excludes=()
for tree in "${VENDORED_TREES[@]}"; do
  excludes+=(":(exclude,glob)$tree**")
done
for file in "${EXEMPT_FILES[@]}"; do
  excludes+=(":(exclude)$file")
done

# git grep exits 0 when it finds a match and 1 when it finds none.
matches="$(git grep -n -i -E "${args[@]}" -- . "${excludes[@]}")" && rc=0 || rc=$?
case $rc in
  1)
    echo "$ME: no GPL, AGPL or LGPL notice in tracked files"
    exit 0
    ;;
  0) ;;
  *)
    echo "$ME: git grep exited $rc" >&2
    exit 2
    ;;
esac

{
  echo "$ME: GPL, AGPL or LGPL notice text in tracked files:"
  printf '%s\n' "$matches" | sed 's/^/  /'
  cat <<'EOF'

iapyx is MIT-licensed and written from scratch (CONTRIBUTING.md, "The one
hard rule"). Remove the notice, or the file. A file that may name the
licences without being under them belongs in EXEMPT_FILES in this script,
with a reason a reviewer can check.
EOF
} >&2
exit 1

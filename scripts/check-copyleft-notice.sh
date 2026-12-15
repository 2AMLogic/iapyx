#!/usr/bin/env bash
# Fails when a tracked file outside the vendored trees carries GPL, AGPL or
# LGPL notice text.
#
# iapyx is MIT-licensed and written from scratch (CONTRIBUTING.md, "The one
# hard rule"), so a copyleft notice in a tracked file means that source was
# pasted in rather than learned from. The scan covers the files git tracks,
# so what it checks is what a commit would ship.
#
# One line is exempt in place. A specification under docs/specs/ opens with
# a header block whose Licence: field names the licence of the source it was
# read from (docs/specs/README.md), and the spec route exists only for
# copyleft sources, so that field always names a GPL, LGPL or AGPL licence.
# The specification itself is MIT like the rest of the repository, so the
# field names a licence without carrying one. The field's lines are dropped
# from the scan; the rest of the file, header block included, is scanned.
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

# spec_licence_lines: prints "<path>:<line>" for every line of the Licence:
# field in a specification's header block, one tracked file under docs/specs/
# at a time. The header block is the run of "Field:  value" lines, each with
# its indented continuation lines, that the file opens with; a title line,
# blank lines and one opening code fence may come first. A blank line, a
# closing fence or any line that is neither a field nor a continuation ends
# it, so a Licence: line anywhere else in the file is not exempt.
spec_licence_lines() {
  git ls-files -z -- docs/specs/ |
    while IFS= read -r -d '' path; do
      [ -f "$path" ] || continue
      awk -v path="$path" '
        /^[ \t\r]*$/ { if (field) exit; next }
        /^```/       { if (field || fenced) exit; fenced = 1; next }
        /^#/        { if (field) exit; next }
        /^[A-Za-z][A-Za-z ]*:/ {
          field = 1
          licence = /^Licence:/
          if (licence) print path ":" NR
          next
        }
        /^[ \t]/ { if (!field) exit; if (licence) print path ":" NR; next }
        { exit }
      ' "$path"
    done
}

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
  0 | 1) ;;
  *)
    echo "$ME: git grep exited $rc" >&2
    exit 2
    ;;
esac

if [ "$rc" -eq 0 ]; then
  # git grep prints "<path>:<line>:<text>", and a spec's path carries no
  # ":<digits>:" of its own, so the first one ends at the line number.
  matches="$(
    printf '%s\n' "$matches" |
      SPEC_LICENCE_LINES="$(spec_licence_lines)" awk '
        BEGIN {
          n = split(ENVIRON["SPEC_LICENCE_LINES"], lines, "\n")
          for (i = 1; i <= n; i++) exempt[lines[i]] = 1
        }
        {
          if (match($0, /:[0-9]+:/) && substr($0, 1, RSTART + RLENGTH - 2) in exempt) next
          print
        }
      '
  )"
fi

if [ -z "$matches" ]; then
  echo "$ME: no GPL, AGPL or LGPL notice in tracked files"
  exit 0
fi

{
  echo "$ME: GPL, AGPL or LGPL notice text in tracked files:"
  printf '%s\n' "$matches" | sed 's/^/  /'
  cat <<'EOF'

iapyx is MIT-licensed and written from scratch (CONTRIBUTING.md, "The one
hard rule"). Remove the notice, or the file. A file that may name the
licences without being under them belongs in EXEMPT_FILES in this script,
with a reason a reviewer can check. A specification's header names its
source's licence on the Licence: field of the block it opens with; that
field alone is exempt, and a header line listed here does not follow
docs/specs/README.md.
EOF
} >&2
exit 1

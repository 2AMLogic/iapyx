#!/usr/bin/env bash
# Tests for scripts/collect-changelog.sh.
#
# Builds a throwaway repository with a CHANGELOG.md and change files under
# changelog.d/, and asserts what a collection writes, that the release
# workflow's notes step prints exactly the collected section, and what a
# collection refuses: exit 1 for a tree it will not collect, with nothing
# written, and exit 2 when it cannot run. The last test collects the change
# files this repository carries, so a file the script would refuse at a
# release fails here first.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COLLECT="$HERE/../collect-changelog.sh"
ROOT="$(cd "$HERE/../.." && pwd)"
WORKFLOW="$ROOT/.github/workflows/release.yml"

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT

REPO="$SCRATCH/repo"
git init -q -b main "$REPO"

pass=0
fail=0

# changelog [<line under Unreleased>]: a header, an Unreleased section that
# is empty unless a line is given, and one older release.
changelog() {
  {
    printf '# Changelog\n\nThe format is Keep a Changelog.\n\n## [Unreleased]\n'
    [ "$#" -eq 0 ] || printf '\n%s\n' "$1"
    printf '\n## [0.0.1] - 2026-12-01\n\n### Added\n\n- the first release\n'
  } > "$REPO/CHANGELOG.md"
}

# change <file name> <text>: one change file.
change() {
  mkdir -p "$REPO/changelog.d"
  printf '%s' "$2" > "$REPO/changelog.d/$1"
}

# fresh: an empty Unreleased section and change files of three kinds, named
# so that neither the order of the kinds nor the order within a kind is the
# order of the file names.
fresh() {
  rm -rf "$REPO/changelog.d"
  changelog
  change fixed-12.md $'- twelve\n'
  change removed-11.md $'- eleven\n'
  change added-words-only.md $'- words only\n'
  change added-10-again.md $'- ten again\n'
  change added-10.md $'- ten\n'
  change added-9.md $'- nine, first bullet\n  with a second line\n- nine, second bullet\n'
}

# state: every file of the repository with its checksum.
state() {
  (cd "$REPO" && find . -path ./.git -prune -o -type f -exec cksum {} + | sort -k3)
}

ok() {
  pass=$((pass + 1))
  echo "ok   $1"
}

not_ok() {
  fail=$((fail + 1))
  echo "FAIL $1"
  [ "$#" -lt 2 ] || printf '%s\n' "$2" | sed 's/^/     | /'
}

# collect <argument>...: run the script in the repository, into $got and
# $output.
collect() {
  got=0
  output="$(cd "$REPO" && "$COLLECT" "$@" 2>&1)" || got=$?
}

# same <name> <expected text> <actual text>
same() {
  if [ "$2" = "$3" ]; then
    ok "$1"
  else
    not_ok "$1" "$(diff -u --label expected --label actual <(printf '%s\n' "$2") <(printf '%s\n' "$3") || true)"
  fi
}

# refused <name> <want-exit> <text the output must contain> <argument>...:
# the script exits as wanted, names the reason and changes no file.
refused() {
  local name="$1" want="$2" must="$3" before
  shift 3
  before="$(state)"
  collect "$@"
  if [ "$got" -ne "$want" ] || [[ "$output" != *"$must"* ]]; then
    not_ok "$name: expected exit $want naming \"$must\", got $got" "$output"
  elif [ "$(state)" != "$before" ]; then
    not_ok "$name: a refused collection changed the repository" "$(state)"
  else
    ok "$name"
  fi
}

SECTION='### Added

- nine, first bullet
  with a second line
- nine, second bullet
- ten
- ten again
- words only

### Removed

- eleven

### Fixed

- twelve'

# A preview prints the section and changes nothing.
fresh
before="$(state)"
collect --preview
same 'a preview prints the kinds in changelog order and the changes in issue order' "$SECTION" "$output"
same 'a preview exits 0' 0 "$got"
same 'a preview changes no file' "$before" "$(state)"

# A collection writes the release section under an empty Unreleased section,
# above the older release, and deletes the change files.
collect 0.1.0 --date 2026-12-22
same 'a collection exits 0' 0 "$got"
same 'a collection writes the release above the older one' "# Changelog

The format is Keep a Changelog.

## [Unreleased]

## [0.1.0] - 2026-12-22

$SECTION

## [0.0.1] - 2026-12-01

### Added

- the first release" "$(cat "$REPO/CHANGELOG.md")"
same 'a collection deletes the change files' '' "$(ls -A "$REPO/changelog.d" 2>/dev/null || true)"

# The notes of the release are what the release workflow reads back from the
# changelog: its "Release notes" step, run here as the workflow runs it.
notes_run="$(awk '
  /^      - name: Release notes$/ { step = 1; next }
  step && /^      - / { exit }
  step && /^        run: \|$/ { block = 1; next }
  block && /^          / { print substr($0, 11) }
' "$WORKFLOW")"
if [ -z "$notes_run" ]; then
  not_ok 'the release workflow has a Release notes step'
elif ! notes_output="$(cd "$REPO" && bash -eo pipefail -c "$notes_run" 2>&1)"; then
  not_ok 'the Release notes step runs' "$notes_output"
else
  # The step leaves the notes in notes.md: the blank line under the release
  # heading, the section, and the blank line above the older release. The
  # closing dot keeps the trailing blank line through the substitution.
  same 'the release notes are exactly the collected section' "
$SECTION

." "$(cat "$REPO/notes.md" && echo .)"
fi
rm -f "$REPO/notes.md"

# What was collected is released: a second collection has nothing to take,
# and the version cannot be collected twice.
refused 'a collection with no change files is refused' 1 'no change files' 0.2.0 --date 2026-12-23
change added-13.md $'- thirteen\n'
refused 'a version the changelog already has is refused' 1 'already has' 0.1.0 --date 2026-12-23

# The date defaults to today's, in UTC.
today="$(date -u +%F)"
collect 0.2.0
heading="$(grep -m 1 '^## \[0' "$REPO/CHANGELOG.md")"
if [ "$got" -eq 0 ] && { [ "$heading" = "## [0.2.0] - $today" ] || [ "$heading" = "## [0.2.0] - $(date -u +%F)" ]; }; then
  ok 'the date of a release defaults to today'
else
  not_ok "the date of a release defaults to today: got $got and \"$heading\"" "$output"
fi

# A changelog with no release yet ends with the collected section.
fresh
printf '# Changelog\n\n## [Unreleased]\n' > "$REPO/CHANGELOG.md"
collect 0.1.0 --date 2026-12-22
same 'the first release is collected under Unreleased' "# Changelog

## [Unreleased]

## [0.1.0] - 2026-12-22

$SECTION" "$(cat "$REPO/CHANGELOG.md")"

# A linked Unreleased heading is kept as it is written.
fresh
sed -i.bak 's|^## \[Unreleased\]$|## [Unreleased](https://example.invalid/compare/v0.0.1...HEAD)|' "$REPO/CHANGELOG.md"
rm "$REPO/CHANGELOG.md.bak"
collect 0.1.0 --date 2026-12-22
same 'a linked Unreleased heading is kept' '## [Unreleased](https://example.invalid/compare/v0.0.1...HEAD)
## [0.1.0] - 2026-12-22
## [0.0.1] - 2026-12-01' "$(grep '^## \[' "$REPO/CHANGELOG.md")"

# A pre-release version is a version.
fresh
collect 0.1.0-rc.1 --date 2026-12-22
same 'a pre-release version is collected' '## [0.1.0-rc.1] - 2026-12-22' "$(grep -m 1 '^## \[0' "$REPO/CHANGELOG.md")"

# A tree the script will not collect: exit 1, and nothing is written.
fresh
change misc-3.md $'- three\n'
refused 'a change file of no known kind is refused' 1 'changelog.d/misc-3.md' 0.1.0 --date 2026-12-22
refused 'a preview refuses it as well' 1 'changelog.d/misc-3.md' --preview

fresh
change Added-3.md $'- three\n'
refused 'a kind is written in lower case' 1 'changelog.d/Added-3.md' 0.1.0 --date 2026-12-22

fresh
change added-3.txt $'- three\n'
refused 'a change file is a .md file' 1 'changelog.d/added-3.txt' 0.1.0 --date 2026-12-22

fresh
change added.md $'- three\n'
refused 'a change file names more than its kind' 1 'changelog.d/added.md' 0.1.0 --date 2026-12-22

fresh
mkdir -p "$REPO/changelog.d/added-3.md"
: > "$REPO/changelog.d/added-3.md/keep"
refused 'a directory is not a change file' 1 'changelog.d/added-3.md' 0.1.0 --date 2026-12-22

fresh
change added-3.md ''
refused 'an empty change file is refused' 1 'changelog.d/added-3.md' 0.1.0 --date 2026-12-22

fresh
change added-3.md $'three\n'
refused 'a change file opens with a bullet' 1 'changelog.d/added-3.md:1' 0.1.0 --date 2026-12-22

fresh
change added-3.md $'- three\n\n- four\n'
refused 'a blank line in a change file is refused' 1 'changelog.d/added-3.md:2' 0.1.0 --date 2026-12-22

fresh
change added-3.md $'- three\n### Fixed\n'
refused 'a heading in a change file is refused' 1 'changelog.d/added-3.md:2' 0.1.0 --date 2026-12-22

fresh
change added-3.md $'- three\n continued by one space\n'
refused 'a continuation line is indented by two spaces' 1 'changelog.d/added-3.md:2' 0.1.0 --date 2026-12-22

fresh
changelog '- written into the changelog'
refused 'a line under Unreleased is refused' 1 '## [Unreleased]' 0.1.0 --date 2026-12-22
refused 'a preview refuses a line under Unreleased' 1 '## [Unreleased]' --preview

fresh
printf '# Changelog\n\n## [0.0.1] - 2026-12-01\n' > "$REPO/CHANGELOG.md"
refused 'a changelog without an Unreleased section is refused' 1 "no \`## [Unreleased]\`" 0.1.0 --date 2026-12-22

fresh
refused 'the version of an older release is refused' 1 'already has' 0.0.1 --date 2026-12-22

# With no change files a preview prints nothing and passes: the state right
# after a release.
rm -rf "$REPO/changelog.d"
changelog
collect --preview
same 'a preview of no change files prints nothing' '' "$output"
same 'a preview of no change files exits 0' 0 "$got"

# Usage and environment errors are exit 2, never a collection.
fresh
refused 'no argument is a usage error' 2 'Usage'
refused 'a version with the v of a tag is a usage error' 2 'not a version' v0.1.0
refused 'a version of two parts is a usage error' 2 'not a version' 0.1
refused 'a date in another form is a usage error' 2 'not a date' 0.1.0 --date 22-12-2026
refused 'a month past December is a usage error' 2 'not a date' 0.1.0 --date 2026-13-01
refused 'a missing date is a usage error' 2 'needs a value' 0.1.0 --date
refused 'an unknown option is a usage error' 2 'unknown argument' 0.1.0 --tag v0.1.0
refused 'a second version is a usage error' 2 'unknown argument' 0.1.0 0.2.0
refused 'a preview takes no version' 2 'Usage' --preview 0.1.0

rm "$REPO/CHANGELOG.md"
refused 'a missing changelog cannot be collected into' 2 'no CHANGELOG.md' 0.1.0 --date 2026-12-22

got=0
output="$(cd "$SCRATCH" && "$COLLECT" --preview 2>&1)" || got=$?
if [ "$got" -eq 2 ]; then
  ok 'outside a repository the script cannot run'
else
  not_ok "outside a repository the script cannot run: got $got" "$output"
fi

# The change files this repository carries are ones a release will collect.
got=0
output="$(cd "$ROOT" && "$COLLECT" --preview 2>&1)" || got=$?
if [ "$got" -eq 0 ]; then
  ok "this repository's change files collect"
else
  not_ok "this repository's change files collect: got $got" "$output"
fi

echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]

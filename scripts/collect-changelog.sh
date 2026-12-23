#!/usr/bin/env bash
# Collects the change files of changelog.d/ into a release section of
# CHANGELOG.md.
#
# Between releases a change is a file of its own under changelog.d/, named
# `<kind>-<issue>.md`, and `## [Unreleased]` of CHANGELOG.md stays empty, so
# that no two pull requests write to the same lines (CONTRIBUTING.md,
# "Releases"). Cutting a release moves the files into the changelog: this
# script writes `## [X.Y.Z] - YYYY-MM-DD` under `## [Unreleased]`, with the
# bullets of each kind under its heading, and deletes the files. The kinds
# come in the order Keep a Changelog lists them. Within a kind the files come
# in the order of their issue numbers and then of their names, and a file
# named without a number comes after the numbered ones.
#
# Usage: scripts/collect-changelog.sh <X.Y.Z> [--date <YYYY-MM-DD>]
#        scripts/collect-changelog.sh --preview
#        (from anywhere in the repository)
#   <X.Y.Z>    the version being released, without the `v` of its tag
#   --date     the date of the release; today's date in UTC when not given
#   --preview  print the section the change files make, and change nothing
#
# Exit: 0 collected, or previewed; 1 the change files or the changelog are
# not ones to collect, and nothing was written; 2 the script could not run.
set -euo pipefail

ME="$(basename "$0" .sh)"
CHANGELOG=CHANGELOG.md
DIR=changelog.d
KINDS=(added changed deprecated removed fixed security)
HEADINGS=(Added Changed Deprecated Removed Fixed Security)
TAB=$'\t'

usage() {
  cat >&2 <<EOF
Usage: scripts/$ME.sh <X.Y.Z> [--date <YYYY-MM-DD>]
       scripts/$ME.sh --preview
EOF
  exit 2
}

# is_date <text>: a calendar date written YYYY-MM-DD.
is_date() {
  local year month day days
  [[ "$1" =~ ^([0-9]{4})-([0-9]{2})-([0-9]{2})$ ]] || return 1
  year=$((10#${BASH_REMATCH[1]}))
  month=$((10#${BASH_REMATCH[2]}))
  day=$((10#${BASH_REMATCH[3]}))
  case "$month" in
    1 | 3 | 5 | 7 | 8 | 10 | 12) days=31 ;;
    4 | 6 | 9 | 11) days=30 ;;
    2)
      days=28
      if ((year % 4 == 0 && (year % 100 != 0 || year % 400 == 0))); then
        days=29
      fi
      ;;
    *) return 1 ;;
  esac
  ((day >= 1 && day <= days))
}

version=''
date=''
preview=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --preview)
      preview=1
      shift
      ;;
    --date)
      if [ "$#" -lt 2 ]; then
        echo "$ME: --date needs a value" >&2
        exit 2
      fi
      date="$2"
      shift 2
      ;;
    -*)
      echo "$ME: unknown argument: $1" >&2
      exit 2
      ;;
    *)
      if [ -n "$version" ]; then
        echo "$ME: unknown argument: $1" >&2
        exit 2
      fi
      version="$1"
      shift
      ;;
  esac
done

if [ "$preview" -eq 1 ]; then
  [ -z "$version$date" ] || usage
else
  [ -n "$version" ] || usage
  if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$ ]]; then
    echo "$ME: not a version: $version (expected X.Y.Z, without the v of a tag)" >&2
    exit 2
  fi
  [ -n "$date" ] || date="$(date -u +%F)"
  if ! is_date "$date"; then
    echo "$ME: not a date: $date (expected YYYY-MM-DD)" >&2
    exit 2
  fi
fi

top="$(git rev-parse --show-toplevel)" || {
  echo "$ME: not inside a git repository" >&2
  exit 2
}
cd "$top"

[ -f "$CHANGELOG" ] || {
  echo "$ME: no $CHANGELOG at $top" >&2
  exit 2
}

problems=()

# Every entry of the directory is a change file, or the collection would
# leave it behind. One line per file: the place of its kind, whether its name
# has no number, the number, the name after the kind, and the path.
files=''
if [ -d "$DIR" ]; then
  for path in "$DIR"/*; do
    [ -e "$path" ] || [ -L "$path" ] || continue
    if [ ! -f "$path" ] || [ -L "$path" ] ||
      ! [[ "${path#"$DIR"/}" =~ ^([a-z]+)-([a-z0-9]+(-[a-z0-9]+)*)\.md$ ]]; then
      problems+=("$path: not a change file, which is a file named <kind>-<issue>.md in lower case")
      continue
    fi
    kind="${BASH_REMATCH[1]}"
    rest="${BASH_REMATCH[2]}"
    place=''
    for index in "${!KINDS[@]}"; do
      [ "${KINDS[$index]}" != "$kind" ] || place="$index"
    done
    if [ -z "$place" ]; then
      problems+=("$path: \`$kind\` is not a kind of change (${KINDS[*]})")
      continue
    fi
    if [ ! -s "$path" ]; then
      problems+=("$path: holds no change")
      continue
    fi
    line="$(awk '
      FNR == 1 && !/^- [^ ]/ { print FNR; exit }
      !/^- [^ ]/ && !(/^  / && /[^ ]/) { print FNR; exit }
    ' "$path")"
    if [ "$line" = 1 ]; then
      problems+=("$path:1: a change file opens with a bullet, \`- \` and its text")
      continue
    elif [ -n "$line" ]; then
      problems+=("$path:$line: neither a bullet, \`- \` and its text, nor a continuation line indented by two spaces")
      continue
    fi
    if [[ "$rest" =~ ^([0-9]+)(-|$) ]]; then
      worded=0
      number=$((10#${BASH_REMATCH[1]}))
    else
      worded=1
      number=0
    fi
    files+="$place$TAB$worded$TAB$number$TAB$rest$TAB$path"$'\n'
  done
fi
files="$(printf '%s' "$files" | LC_ALL=C sort -t "$TAB" -k1,1n -k2,2n -k3,3n -k4,4)"

# `## [Unreleased]` is the first entry and holds nothing: what it would hold
# is in the change files.
unreleased="$(awk '
  /^## \[/ {
    if (seen) exit
    seen = 1
    if ($0 !~ /^## \[Unreleased/) exit
    print "top"
    next
  }
  seen && NF { print FNR; exit }
' "$CHANGELOG")"
case "$unreleased" in
  '') problems+=("$CHANGELOG has no \`## [Unreleased]\` section at its top") ;;
  top) ;;
  *) problems+=("$CHANGELOG:${unreleased#top?}: \`## [Unreleased]\` holds a line of its own, and a change not yet released is a file under $DIR/") ;;
esac

if [ "$preview" -eq 0 ]; then
  if awk -v heading="## [$version]" 'index($0, heading) == 1 { found = 1 } END { exit !found }' "$CHANGELOG"; then
    problems+=("$CHANGELOG already has a \`## [$version]\` section")
  fi
  if [ -z "$files" ] && [ "${#problems[@]}" -eq 0 ]; then
    problems+=("there are no change files under $DIR/, so there is nothing to release")
  fi
fi

if [ "${#problems[@]}" -gt 0 ]; then
  {
    printf "$ME: %s\n" "${problems[@]}"
    echo "$ME: nothing was written (CONTRIBUTING.md, \"Releases\")"
  } >&2
  exit 1
fi

# section: the change files as the changelog carries them, a heading for each
# kind that has a file and the bullets of its files under it.
section() {
  local place last='' path
  while IFS="$TAB" read -r place _ _ _ path; do
    if [ "$place" != "$last" ]; then
      [ -z "$last" ] || echo
      printf '### %s\n\n' "${HEADINGS[$place]}"
      last="$place"
    fi
    # awk ends the last line of a file that does not end it.
    awk 1 "$path"
  done <<< "$files"
}

if [ "$preview" -eq 1 ]; then
  [ -z "$files" ] || section
  exit 0
fi

# The changelog up to its Unreleased heading, the new section, and the older
# releases below it. The lines between the heading and the next entry are
# blank, as checked above.
collected="$(mktemp)"
trap 'rm -f "$collected"' EXIT
{
  awk '{ print } /^## \[Unreleased/ { exit }' "$CHANGELOG"
  printf '\n## [%s] - %s\n\n' "$version" "$date"
  section
  awk '
    /^## \[/ { entries++ }
    entries >= 2 {
      if (!older) print ""
      older = 1
      print
    }
  ' "$CHANGELOG"
} > "$collected"
cat "$collected" > "$CHANGELOG"

count=0
while IFS="$TAB" read -r _ _ _ _ path; do
  rm -f "$path"
  count=$((count + 1))
done <<< "$files"
rmdir "$DIR" 2> /dev/null || true

echo "$ME: collected $count change files from $DIR/ under \`## [$version] - $date\` of $CHANGELOG"

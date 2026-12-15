#!/usr/bin/env bash
# Fails when a release tag, the crates' version and the top entry of
# CHANGELOG.md disagree.
#
# A release is one version seen in three places: the tag a maintainer pushes,
# `workspace.package.version` in Cargo.toml, which every crate takes, and the
# newest released heading of CHANGELOG.md (CONTRIBUTING.md, "Releases"). This
# check makes that rule mechanical. Without --tag it compares the crates with
# the changelog, which is the state between releases; with --tag it holds the
# tag to both. The top entry is the first `## [X.Y.Z]` heading after
# `## [Unreleased]`, so a changelog whose newest entry is not at the top
# fails as well.
#
# Usage: scripts/check-release-version.sh [--tag <name>]   (from anywhere in the repository)
#   --tag  the release tag, as `vX.Y.Z`; a tag without the v prefix is refused
#
# With no released entry yet, the changelog describes the placeholder version
# 0.0.0, which is what the crates carry until the first release.
# Exit: 0 the versions agree, 1 they disagree, 2 the check could not run.
set -euo pipefail

ME="$(basename "$0" .sh)"
CHANGELOG=CHANGELOG.md

tag=''
while [ "$#" -gt 0 ]; do
  option="$1"
  case "$option" in
    --tag) ;;
    *) echo "$ME: unknown argument: $option" >&2; exit 2 ;;
  esac
  if [ "$#" -lt 2 ]; then
    echo "$ME: $option needs a value" >&2
    exit 2
  fi
  tag="$2"
  shift 2
done

top="$(git rev-parse --show-toplevel)" || {
  echo "$ME: not inside a git repository" >&2
  exit 2
}
cd "$top"

[ -f "$CHANGELOG" ] || {
  echo "$ME: no $CHANGELOG at $top" >&2
  exit 2
}
for tool in cargo jq; do
  command -v "$tool" >/dev/null || {
    echo "$ME: $tool is not installed" >&2
    exit 2
  }
done

# Every workspace member's resolved version, which is the workspace's own
# unless a crate pins one. cargo metadata reads what cargo would publish, so
# `version.workspace = true` needs no parsing here.
if ! members="$(cargo metadata --no-deps --format-version 1 --manifest-path "$top/Cargo.toml" |
  jq -r '.packages[] | "\(.name) \(.version)"')"; then
  echo "$ME: cargo metadata could not read the workspace" >&2
  exit 2
fi
[ -n "$members" ] || {
  echo "$ME: the workspace has no members" >&2
  exit 2
}

if [ "$(printf '%s\n' "$members" | awk '{print $2}' | sort -u | wc -l)" -ne 1 ]; then
  {
    echo "$ME: workspace members disagree on their version:"
    printf '%s\n' "$members" | sed 's/^/  /'
    cat <<EOF

Every crate takes \`version.workspace = true\`; a crate with a version of its
own is the one to fix (CONTRIBUTING.md, "Releases").
EOF
  } >&2
  exit 1
fi
crate_version="$(printf '%s\n' "$members" | awk '{print $2}' | head -n 1)"

# The newest released heading, read as its version. `## [Unreleased]` and its
# linked form are not an entry.
entry="$(awk '
  /^## \[/ {
    if ($0 ~ /^## \[Unreleased/) next
    sub(/^## \[/, "")
    sub(/\].*$/, "")
    print
    exit
  }
' "$CHANGELOG")"
entry_text="${entry:-none (no released entry yet)}"

if [ -n "$tag" ]; then
  case "$tag" in
    v?*) tag_version="${tag#v}" ;;
    *)
      echo "$ME: not a release tag: $tag (expected v followed by the version, as in v0.1.0)" >&2
      exit 1
      ;;
  esac
else
  tag_version=''
fi
tag_text="${tag_version:-none given}"

# A changelog with no released entry yet stands for the placeholder version.
agree=1
[ "${entry:-0.0.0}" = "$crate_version" ] || agree=0
[ -z "$tag_version" ] || [ "$tag_version" = "$crate_version" ] || agree=0
if [ "$agree" -eq 1 ]; then
  if [ -z "$entry" ]; then
    echo "$ME: ${tag:+tag $tag, }the crates are $crate_version and $CHANGELOG records no release yet"
  else
    echo "$ME: ${tag:+tag $tag, }the crates and the top of $CHANGELOG agree on $crate_version"
  fi
  exit 0
fi

{
  echo "$ME: the tag, the crates and the top of $CHANGELOG disagree:"
  printf '  tag: %s\n  crates: %s\n  top of %s: %s\n' "$tag_text" "$crate_version" "$CHANGELOG" "$entry_text"
  cat <<EOF

A release is one version in all three: the tag is \`v\` followed by the crates'
version, and the newest entry of $CHANGELOG is \`## [X.Y.Z] - YYYY-MM-DD\`
above every older one (CONTRIBUTING.md, "Releases").
EOF
} >&2
exit 1

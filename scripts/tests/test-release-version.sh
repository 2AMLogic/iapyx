#!/usr/bin/env bash
# Tests for scripts/check-release-version.sh.
#
# Builds a throwaway workspace whose crates take the workspace version, pairs
# it with a CHANGELOG.md, and asserts the check's exit code for each pairing:
# 0 when the tag, the crates and the top changelog entry agree, 1 when they do
# not, 2 when the check cannot run.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/../check-release-version.sh"

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT

REPO="$SCRATCH/repo"
git init -q -b main "$REPO"

pass=0
fail=0

# workspace <workspace-version> [<version the second crate pins itself>]:
# a virtual workspace whose members take the workspace version, unless the
# second crate is given a version of its own.
workspace() {
  mkdir -p "$REPO/crates/one/src" "$REPO/crates/two/src"
  printf '[workspace]\nmembers = ["crates/one", "crates/two"]\n\n[workspace.package]\nversion = "%s"\n' "$1" > "$REPO/Cargo.toml"
  printf '[package]\nname = "one"\nversion.workspace = true\nedition = "2021"\n' > "$REPO/crates/one/Cargo.toml"
  : > "$REPO/crates/one/src/lib.rs"
  : > "$REPO/crates/two/src/lib.rs"
  if [ "$#" -gt 1 ]; then
    printf '[package]\nname = "two"\nversion = "%s"\nedition = "2021"\n' "$2" > "$REPO/crates/two/Cargo.toml"
  else
    printf '[package]\nname = "two"\nversion.workspace = true\nedition = "2021"\n' > "$REPO/crates/two/Cargo.toml"
  fi
}

# changelog <released entry>...: an Unreleased section followed by one
# released entry per argument, newest first.
changelog() {
  {
    printf '# Changelog\n\n## [Unreleased]\n\n### Added\n- in progress\n'
    local entry
    for entry in "$@"; do
      printf '\n## [%s] - 2026-12-15\n\n### Added\n- release %s\n' "$entry" "$entry"
    done
    printf '\n'
  } > "$REPO/CHANGELOG.md"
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

# expect <name> <want-exit> [--tag <tag>] [<text the output must contain>]
expect() {
  local name="$1" want="$2"
  shift 2
  local args=()
  if [ "${1:-}" = --tag ]; then
    args=(--tag "$2")
    shift 2
  fi
  local must="${1:-}" got output
  output="$(cd "$REPO" && "$CHECK" ${args[@]+"${args[@]}"} 2>&1)" && got=0 || got=$?
  record "$name" "$want" "$got" "$output" "$must"
}

workspace 0.0.0
changelog
expect 'no release yet: the placeholder version and no released entry agree' 0 '' 'CHANGELOG.md records no release yet'
expect 'a tag for a changelog with no released entry fails' 1 --tag v0.1.0 'top of CHANGELOG.md: none'

workspace 0.1.0
changelog 0.1.0
expect 'the crates and the top entry agree without a tag' 0 '' 'agree on 0.1.0'
expect 'a tag matching the crates and the top entry passes' 0 --tag v0.1.0 'tag v0.1.0, the crates and the top of CHANGELOG.md agree on 0.1.0'

workspace 0.1.0
changelog 0.1.0 0.0.1
expect 'an older entry below the top one is not read' 0 --tag v0.1.0 'agree on 0.1.0'

workspace 0.2.0
changelog 0.1.0 0.2.0
expect 'a newer entry filed below an older one is not the top entry' 1 --tag v0.2.0 'top of CHANGELOG.md: 0.1.0'

workspace 0.0.0
changelog 0.1.0
expect 'a released entry above a placeholder version fails' 1 '' 'crates: 0.0.0'

workspace 0.1.0
changelog
expect 'a version bumped without a released entry fails' 1 '' 'top of CHANGELOG.md: none'

workspace 0.2.0
changelog 0.1.0 0.0.1
expect 'a changelog left behind the crates fails and names the top entry' 1 '' 'top of CHANGELOG.md: 0.1.0'
expect 'a tag for a stale changelog fails and names the tag' 1 --tag v0.2.0 'tag: 0.2.0'

workspace 0.1.0
changelog 0.2.0
expect 'a tag behind the top entry fails' 1 --tag v0.1.0 'tag: 0.1.0'

workspace 0.1.0
changelog 0.1.0
expect 'a tag naming another version fails' 1 --tag v0.2.0 'tag: 0.2.0'
expect 'a tag without the v prefix is refused' 1 --tag 0.1.0 'not a release tag'
expect 'a pre-release tag against a final version fails' 1 --tag v0.1.0-rc.1 'tag: 0.1.0-rc.1'

workspace 0.1.0-rc.1
changelog 0.1.0-rc.1
expect 'a pre-release version agrees throughout' 0 --tag v0.1.0-rc.1 'agree on 0.1.0-rc.1'

workspace 0.1.0 0.2.0
changelog 0.1.0
expect 'a member pinning its own version fails and names it' 1 --tag v0.1.0 'two 0.2.0'

workspace 0.1.0 0.2.0
changelog 0.1.0
expect 'a member that differs fails without a tag too' 1 '' 'two 0.2.0'

# A linked heading and an empty Unreleased section read the same way.
workspace 0.1.0
cat > "$REPO/CHANGELOG.md" <<'EOF'
# Changelog

## [Unreleased](https://example.invalid/compare/v0.1.0...HEAD)

## [0.1.0](https://example.invalid/compare/v0.0.1...v0.1.0) - 2026-12-15

### Added
- everything
EOF
expect 'linked headings read as their version' 0 --tag v0.1.0 'agree on 0.1.0'

# A released heading in another form is no entry at all.
cat > "$REPO/CHANGELOG.md" <<'EOF'
# Changelog

## [Unreleased]

## 0.1.0 - 2026-12-15

### Added
- everything
EOF
expect 'a heading without brackets is no released entry' 1 --tag v0.1.0 'top of CHANGELOG.md: none'

# Usage and environment errors are exit 2, never a pass.
workspace 0.1.0
changelog 0.1.0
got=0
output="$(cd "$REPO" && "$CHECK" --tag 2>&1)" || got=$?
record 'a missing tag value is a usage error' 2 "$got" "$output" 'needs a value'

got=0
output="$(cd "$REPO" && "$CHECK" --version 0.1.0 2>&1)" || got=$?
record 'an unknown option is a usage error' 2 "$got" "$output" 'unknown argument'

got=0
output="$(cd "$REPO" && "$CHECK" 0.1.0 2>&1)" || got=$?
record 'a stray argument is a usage error' 2 "$got" "$output"

rm "$REPO/CHANGELOG.md"
got=0
output="$(cd "$REPO" && "$CHECK" 2>&1)" || got=$?
record 'a missing changelog cannot be checked' 2 "$got" "$output" 'no CHANGELOG.md'

got=0
output="$(cd "$SCRATCH" && "$CHECK" 2>&1)" || got=$?
record 'outside a repository the check cannot run' 2 "$got" "$output"

echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]

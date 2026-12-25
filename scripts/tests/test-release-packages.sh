#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

# Run the workflow's packaging step with a Cargo shim that records the
# requested crates and delegates metadata reads to the real Cargo.
package_run="$(awk '
  /^      - name: Package the crates$/ { step = 1; next }
  step && /^      - / { exit }
  step && /^        run: \|$/ { block = 1; next }
  step && /^        run: / { print substr($0, 14); exit }
  block && /^          / { print substr($0, 11) }
' .github/workflows/release.yml)"
if [[ -z "$package_run" ]]; then
  echo "The release workflow has no packaging command" >&2
  exit 1
fi

cargo() {
  case "$1" in
    metadata) command cargo "$@"; return ;;
    package) shift ;;
    *) echo "Unexpected Cargo command: $1" >&2; return 1 ;;
  esac

  while (( $# )); do
    case "$1" in
      --package=*) printf '%s\n' "${1#--package=}" ;;
      -p|--package) shift; printf '%s\n' "$1" ;;
      *) echo "Unexpected cargo package argument: $1" >&2; return 1 ;;
    esac
    shift
  done
}
export -f cargo

actual="$(bash -eo pipefail -c "$package_run" | sort)"
expected="$(command cargo metadata --no-deps --format-version 1 |
  jq -er '.packages[] | select(.publish == null) | .name' | sort)"

diff -u --label 'Publishable workspace crates' --label 'Selected release crates' \
  <(printf '%s\n' "$expected") <(printf '%s\n' "$actual")

#!/usr/bin/env bash
# Tests for scripts/check-copyleft-notice.sh.
#
# Builds a throwaway repository, plants licence text in tracked files and
# asserts the check's exit code for each: 0 when the tree carries no GPL, AGPL
# or LGPL notice, 1 when it does, with the failing output naming the file.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/../check-copyleft-notice.sh"

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT

REPO="$SCRATCH/repo"
git init -q -b main "$REPO"
git -C "$REPO" config user.email builder@example.com
git -C "$REPO" config user.name builder

pass=0
fail=0

# write <path>: the content arrives on stdin.
write() {
  mkdir -p "$REPO/$(dirname "$1")"
  cat > "$REPO/$1"
}

# record <name> <want-exit> <got-exit> <output> [<text the output must contain>]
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

# expect <name> <want-exit> [<text the output must contain>]
expect() {
  local name="$1" want="$2" must="${3:-}" got output
  output="$(cd "$REPO" && "$CHECK" 2>&1)" && got=0 || got=$?
  record "$name" "$want" "$got" "$output" "$must"
}

write iapyx/src/lib.rs <<'EOF'
// SPDX-License-Identifier: MIT
//! engine
EOF

write LICENSE <<'EOF'
MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction.
EOF

write LICENSE-APACHE <<'EOF'
Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
EOF

write Cargo.toml <<'EOF'
[package]
name = "probe"
license = "MIT OR Apache-2.0 OR BSD-2-Clause OR BSD-3-Clause OR ISC OR Zlib OR Unicode-3.0 OR Unlicense"
EOF

git -C "$REPO" add -A
expect 'a tree of permissively licensed files passes' 0

write .loom/hooks/probe.sh <<'EOF'
# It under the terms of the GNU General Public License as published by
# the Free Software Foundation.
EOF
write .agents/skills/probe.md <<'EOF'
This program is free software; you can redistribute it under the terms of the
GNU Lesser General Public License; either version 3 of the License, or
(at your option) any later version.
EOF
git -C "$REPO" add -A
expect 'a vendored tree (.loom) is outside the scan' 0
expect 'a vendored tree (.agents) is outside the scan' 0

write CONTRIBUTING.md <<'EOF'
| Icarus Verilog and its `ivtest` suite, GTKWave | GPL-2.0 | Run as external programs |
| Verilator | LGPL-3.0 or Artistic-2.0 (dual, per its own notice) | Run as an external program |
EOF
git -C "$REPO" add -A
expect 'an exempt file may name the licences' 0

write planted/untracked.rs <<'EOF'
// It under the terms of the GNU General Public License as published by
// the Free Software Foundation.
EOF
expect 'an untracked file is not scanned' 0
rm "$REPO/planted/untracked.rs"

write planted/gpl-boilerplate.c <<'EOF'
/*
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 2 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 */
int main(void) { return 0; }
EOF
git -C "$REPO" add -A
expect 'a planted GPL header fails, naming the file' 1 planted/gpl-boilerplate.c

write planted/lgpl-wrapped.rs <<'EOF'
// Copyright (C) 2003 Example Systems. This program is free software; you
// can redistribute it and/or modify it under the terms of the GNU
// Lesser General Public License Version 3.
EOF
git -C "$REPO" add -A
expect 'a header wrapped between GNU and Lesser still fails' 1 planted/lgpl-wrapped.rs

write planted/agpl.md <<'EOF'
Licensed under the GNU Affero General Public License, Version 3.
EOF
git -C "$REPO" add -A
expect 'an AGPL notice fails' 1 planted/agpl.md

write planted/library.c <<'EOF'
/* This library is free software; you can redistribute it and/or modify it
 * under the terms of the GNU Library General Public License as published by
 * the Free Software Foundation; version 2. */
EOF
git -C "$REPO" add -A
expect 'the pre-2.1 name of the LGPL fails' 1 planted/library.c

write planted/spdx-gpl.rs <<'EOF'
// SPDX-License-Identifier: GPL-2.0-only
EOF
write planted/spdx-lgpl.rs <<'EOF'
// SPDX-License-Identifier: LGPL-2.1
EOF
write planted/spdx-agpl.toml <<'EOF'
license = "AGPL-3.0-or-later"
EOF
git -C "$REPO" add -A
expect 'a GPL SPDX identifier fails, naming the file' 1 planted/spdx-gpl.rs
expect 'an LGPL SPDX identifier fails, naming the file' 1 planted/spdx-lgpl.rs
expect 'an AGPL SPDX identifier fails, naming the file' 1 planted/spdx-agpl.toml

write planted/uppercase.txt <<'EOF'
GNU GENERAL PUBLIC LICENSE
Version 2, June 1991
EOF
git -C "$REPO" add -A
expect 'an upper-case notice fails' 1 planted/uppercase.txt

expect 'the failing output names every planted file' 1 'GNU General Public License as published by'

rm -r "$REPO/planted"
git -C "$REPO" add -A
expect 'removing the planted files makes the tree pass again' 0

echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]

#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
DIST_DIR="$ROOT/site/dist"

echo "[build-site] compiling iapyx-wasm (wasm32-wasip1 --release)..."
cargo build --manifest-path "$ROOT/Cargo.toml" \
  -p iapyx-wasm \
  --target wasm32-wasip1 \
  --release \
  --config 'profile.release.opt-level="s"' \
  --config 'profile.release.lto="thin"' \
  --config 'profile.release.codegen-units=1' \
  --config 'profile.release.strip="symbols"'

WASM_BIN="$TARGET_DIR/wasm32-wasip1/release/iapyx_wasm.wasm"
if [[ ! -f "$WASM_BIN" ]]; then
  echo "[build-site] error: expected WASM artifact at $WASM_BIN" >&2
  exit 1
fi

rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR/assets/wasm" "$DIST_DIR/assets/brand"

cp "$ROOT/site/index.html" "$DIST_DIR/index.html"
cp "$ROOT/site/404.html" "$DIST_DIR/404.html"
cp "$ROOT/site/assets/styles.css" "$DIST_DIR/assets/styles.css"
cp "$ROOT/site/assets/workbench.js" "$DIST_DIR/assets/workbench.js"
cp "$ROOT/site/assets/workbench-worker.js" "$DIST_DIR/assets/workbench-worker.js"
cp "$ROOT/site/assets/brand/"*.webp "$DIST_DIR/assets/brand/"
cp -R "$ROOT/site/presets" "$DIST_DIR/presets"
# Every file a preset in workbench.js names must be in the built site.
PRESET_FILES="$(awk '
  /^    id: "/ { split($0, q, "\""); id = q[2] }
  /^    files: \[/ { n = split($0, q, "\""); for (i = 2; i <= n; i += 2) print id "/" q[i] }
' "$ROOT/site/assets/workbench.js")"
if [[ -z "$PRESET_FILES" ]]; then
  echo "[build-site] error: found no preset files listed in workbench.js" >&2
  exit 1
fi
while IFS= read -r name; do
  if [[ ! -f "$DIST_DIR/presets/$name" ]]; then
    echo "[build-site] error: workbench.js names a missing preset file: presets/$name" >&2
    exit 1
  fi
done <<<"$PRESET_FILES"
cp "$WASM_BIN" "$DIST_DIR/assets/wasm/iapyx_wasm.wasm"

WASM_BYTES="$(wc -c < "$DIST_DIR/assets/wasm/iapyx_wasm.wasm" | tr -d ' ')"
echo "[build-site] staged $DIST_DIR (iapyx_wasm.wasm: ${WASM_BYTES} bytes)"

#!/usr/bin/env bash
# Builds the viewer of the platform page: the suite for the web, into public/viewer/, and puts the
# sample models of the proof into public/models/. Needs wasm-bindgen-cli of the version in
# Cargo.lock (`cargo install wasm-bindgen-cli --version <that> --locked`).
#
#   web/platform/build-viewer.sh [--skip-cargo]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cd "$root"
if [ "${1:-}" != "--skip-cargo" ]; then
  cargo build --release --locked --target wasm32-unknown-unknown --bin open-3d-viewer -j 4
fi
target="${CARGO_TARGET_DIR:-target}"
mkdir -p "$here/public/viewer" "$here/public/models"
wasm-bindgen --target web --no-typescript --out-dir "$here/public/viewer" "$target/wasm32-unknown-unknown/release/open-3d-viewer.wasm"
cp "$here/viewer.html" "$here/public/viewer/index.html"
cp "$here/viewer-start.js" "$here/public/viewer/start.js"
cp test-models/ifc-wall-opening.ifc test-models/ifc-shared-space-layer.ifc "$here/public/models/"
# the house of the proof, where it is at hand
if [ -f "${O3V_SAMPLE_HOUSE:-}" ]; then
  cp "$O3V_SAMPLE_HOUSE" "$here/public/models/rijwoning.ifcx"
fi
ls -la "$here/public/viewer"

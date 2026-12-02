#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${REPO_ROOT}"

cargo build -p gslicer-wasm --target wasm32-unknown-unknown --release --offline

WASM_SRC="${REPO_ROOT}/target/wasm32-unknown-unknown/release/gslicer_wasm.wasm"
WASM_DST="${REPO_ROOT}/web/gslicer.wasm"

mkdir -p "${REPO_ROOT}/web"
cp "${WASM_SRC}" "${WASM_DST}"

SIZE_BYTES=$(wc -c < "${WASM_DST}" | tr -d ' ')
GZIP_BYTES=$(gzip -9 -n -c "${WASM_DST}" | wc -c | tr -d ' ')
echo "Built ${WASM_DST} (${SIZE_BYTES} bytes raw, ${GZIP_BYTES} bytes gzipped)"

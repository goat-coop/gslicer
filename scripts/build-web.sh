#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${REPO_ROOT}"

cargo build -p gslicer-wasm --target wasm32-unknown-unknown --release --offline

WASM_SRC="${REPO_ROOT}/target/wasm32-unknown-unknown/release/gslicer_wasm.wasm"
WASM_DST="${REPO_ROOT}/web/gslicer.wasm"
STAGE_DIR="${REPO_ROOT}/target/web"
TARBALL_PATH="${REPO_ROOT}/target/gslicer-web.tar.gz"

mkdir -p "${REPO_ROOT}/web"
cp "${WASM_SRC}" "${WASM_DST}"

rm -rf "${STAGE_DIR}"
mkdir -p "${STAGE_DIR}/assets"
cp "${REPO_ROOT}/web/index.html" "${STAGE_DIR}/index.html"
cp "${REPO_ROOT}/web/style.css" "${STAGE_DIR}/style.css"
cp "${REPO_ROOT}/web/boot.js" "${STAGE_DIR}/boot.js"
cp "${REPO_ROOT}/assets/goat.svg" "${STAGE_DIR}/assets/goat.svg"
cp "${WASM_DST}" "${STAGE_DIR}/gslicer.wasm"

tar -czf "${TARBALL_PATH}" -C "${STAGE_DIR}" .

TOTAL_RAW=0
TOTAL_GZ=0
echo "Staged web bundle in ${STAGE_DIR}:"
for rel in index.html style.css boot.js assets/goat.svg gslicer.wasm; do
    f="${STAGE_DIR}/${rel}"
    raw=$(wc -c < "${f}" | tr -d ' ')
    gz=$(gzip -9 -n -c "${f}" | wc -c | tr -d ' ')
    TOTAL_RAW=$((TOTAL_RAW + raw))
    TOTAL_GZ=$((TOTAL_GZ + gz))
    printf "  %-18s raw=%9d bytes  gz=%9d bytes\n" "${rel}" "${raw}" "${gz}"
done
TAR_BYTES=$(wc -c < "${TARBALL_PATH}" | tr -d ' ')
printf "  %-18s raw=%9d bytes  gz=%9d bytes\n" "TOTAL" "${TOTAL_RAW}" "${TOTAL_GZ}"
echo "Created ${TARBALL_PATH} (${TAR_BYTES} bytes)"

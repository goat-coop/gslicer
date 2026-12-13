#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${REPO_ROOT}"

cargo build --release --offline

WASM_SRC="${REPO_ROOT}/target/wasm32-unknown-unknown/release/gslicer.wasm"
WASM_DST="${REPO_ROOT}/web/gslicer.wasm"
STAGE_DIR="${REPO_ROOT}/target/web"
TARBALL_PATH="${REPO_ROOT}/target/gslicer-web.tar.gz"

mkdir -p "${REPO_ROOT}/web"
cp "${WASM_SRC}" "${WASM_DST}"

REBUILD_MPY=0
if [ "${1:-}" = "--rebuild-mpy" ] || [ ! -f "${REPO_ROOT}/web/micropython.wasm" ] || [ ! -f "${REPO_ROOT}/web/micropython.mjs" ]; then
    REBUILD_MPY=1
elif find "${REPO_ROOT}/mpy-goat" -type f -newer "${REPO_ROOT}/web/micropython.wasm" | grep -q .; then
    REBUILD_MPY=1
fi

if [ "${REBUILD_MPY}" -eq 1 ]; then
    "${SCRIPT_DIR}/build-micropython.sh"
fi

rm -rf "${STAGE_DIR}"
mkdir -p "${STAGE_DIR}/assets" "${STAGE_DIR}/plugins"
cp "${REPO_ROOT}/web/index.html" "${STAGE_DIR}/index.html"
cp "${REPO_ROOT}/web/style.css" "${STAGE_DIR}/style.css"
cp "${REPO_ROOT}/web/boot.js" "${STAGE_DIR}/boot.js"
cp "${REPO_ROOT}/web/plugin_store.js" "${STAGE_DIR}/plugin_store.js"
cp "${REPO_ROOT}/assets/goat.svg" "${STAGE_DIR}/assets/goat.svg"
cp "${WASM_DST}" "${STAGE_DIR}/gslicer.wasm"
cp "${REPO_ROOT}/web/micropython.mjs" "${STAGE_DIR}/micropython.mjs"
cp "${REPO_ROOT}/web/micropython.wasm" "${STAGE_DIR}/micropython.wasm"
cp "${REPO_ROOT}/docs/GOAT_SCRIPTING_GUIDE.md" "${STAGE_DIR}/goat-guide.md"
cp "${REPO_ROOT}/docs/GOAT_SCRIPTING_GUIDE.md" "${STAGE_DIR}/llms.txt"
if compgen -G "${REPO_ROOT}/web/plugins/*.py" >/dev/null; then
    cp "${REPO_ROOT}"/web/plugins/*.py "${STAGE_DIR}/plugins/"
fi

ABI_VER="$(sed -n 's/^pub const GSLICER_ABI_VERSION: u32 = \([0-9]*\);/\1/p' "${REPO_ROOT}/src/lib.rs" | head -n 1)"
cat > "${STAGE_DIR}/manifest.json" <<EOF
{
  "abi_version": ${ABI_VER:-1},
  "gslicer_wasm": "gslicer.wasm",
  "micropython_wasm": "micropython.wasm",
  "micropython_mjs": "micropython.mjs"
}
EOF

tar -czf "${TARBALL_PATH}" -C "${STAGE_DIR}" .

TOTAL_RAW=0
TOTAL_GZ=0
echo "Staged web bundle in ${STAGE_DIR}:"
for rel in index.html style.css boot.js plugin_store.js manifest.json goat-guide.md llms.txt assets/goat.svg gslicer.wasm micropython.mjs micropython.wasm; do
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

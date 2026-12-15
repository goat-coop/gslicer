#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
MPY_DIR="${REPO_ROOT}/target/micropython"
EMSDK_DIR="${EMSDK:-/home/arc/work/emsdk}"

if [ -f "${EMSDK_DIR}/emsdk_env.sh" ]; then
    # shellcheck disable=SC1091
    source "${EMSDK_DIR}/emsdk_env.sh" >/dev/null
fi

if ! command -v emcc >/dev/null 2>&1; then
    echo "Error: emcc not found. Install or export EMSDK=/path/to/emsdk." >&2
    exit 1
fi

if [ ! -d "${MPY_DIR}/.git" ]; then
    mkdir -p "${REPO_ROOT}/target"
    git clone --depth 1 --branch v1.24.1 https://github.com/micropython/micropython.git "${MPY_DIR}"
fi

if [ ! -f "${MPY_DIR}/lib/micropython-lib/README.md" ]; then
    make -C "${MPY_DIR}/ports/webassembly" submodules
fi

python3 - "${MPY_DIR}/ports/webassembly/library.js" <<'PY'
import sys
p = sys.argv[1]
s = open(p, "r", encoding="utf-8").read()
s2 = s.replace('["number"],\n                ["null"],', '[],\n                [],')
s2 = s2.replace('"null",\n                            ["null"],\n                            ["null"],', 'null,\n                            [],\n                            [],')
if s2 != s:
    open(p, "w", encoding="utf-8").write(s2)
PY

python3 - "${MPY_DIR}/ports/webassembly/api.js" <<'PY'
import sys
p = sys.argv[1]
s = open(p, "r", encoding="utf-8").read()
old = """        runPythonAsync(code) {
            const len = Module.lengthBytesUTF8(code);
            const buf = Module._malloc(len + 1);
            Module.stringToUTF8(code, buf, len + 1);
            const value = Module._malloc(3 * 4);
            Module.ccall(
                "mp_js_do_exec_async",
                "number",
                ["pointer", "number", "pointer"],
                [buf, len, value],
            );"""
new = """        async runPythonAsync(code) {
            const len = Module.lengthBytesUTF8(code);
            const buf = Module._malloc(len + 1);
            Module.stringToUTF8(code, buf, len + 1);
            const value = Module._malloc(3 * 4);
            await Module.ccall(
                "mp_js_do_exec_async",
                "number",
                ["pointer", "number", "pointer"],
                [buf, len, value],
                { async: true },
            );"""
if old in s:
    open(p, "w", encoding="utf-8").write(s.replace(old, new, 1))
PY

python3 - "${MPY_DIR}/ports/webassembly/variants/standard/mpconfigvariant.mk" <<'PY'
import sys
p = sys.argv[1]
s = open(p, "r", encoding="utf-8").read()
if "ASYNCIFY_STACK_SIZE" not in s:
    s = s.replace("JSFLAGS += -s ASYNCIFY", "JSFLAGS += -s ASYNCIFY -s ASYNCIFY_STACK_SIZE=65536 -s ALLOW_MEMORY_GROWTH=1")
elif "ALLOW_MEMORY_GROWTH" not in s:
    s = s.replace("ASYNCIFY_STACK_SIZE=65536", "ASYNCIFY_STACK_SIZE=65536 -s ALLOW_MEMORY_GROWTH=1")
open(p, "w", encoding="utf-8").write(s)
PY

NPROC="$(nproc 2>/dev/null || echo 4)"
make -C "${MPY_DIR}/mpy-cross" CFLAGS_EXTRA="-Wno-error=unterminated-string-initialization" -j"${NPROC}"
make -C "${MPY_DIR}/ports/webassembly" \
    USER_C_MODULES="${REPO_ROOT}/mpy-goat" \
    FROZEN_MANIFEST="${REPO_ROOT}/mpy-goat/manifest.py" \
    -j"${NPROC}"

mkdir -p "${REPO_ROOT}/web"
cp "${MPY_DIR}/ports/webassembly/build-standard/micropython.mjs" "${REPO_ROOT}/web/micropython.mjs"
cp "${MPY_DIR}/ports/webassembly/build-standard/micropython.wasm" "${REPO_ROOT}/web/micropython.wasm"

echo "Built web/micropython.mjs and web/micropython.wasm with compiled-in goat module."

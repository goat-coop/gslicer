const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8");

/**
 * Browser bridge around the `gslicer.wasm` linear-memory ABI.
 */
export class GslicerWasm {
    /**
     * @param {WebAssembly.Instance} instance
     */
    constructor(instance) {
        this.instance = instance;
        this.exports = instance.exports;
        this.memory = this.exports.memory;
    }

    /**
     * Loads and instantiates `/gslicer.wasm` using streaming compilation with ArrayBuffer fallback.
     * @param {string} url
     * @returns {Promise<GslicerWasm>}
     */
    static async load(url = "/gslicer.wasm") {
        const imports = {};
        let result;
        if (typeof WebAssembly.instantiateStreaming === "function") {
            try {
                result = await WebAssembly.instantiateStreaming(fetch(url), imports);
            } catch (_streamingErr) {
                const resp = await fetch(url);
                if (!resp.ok) {
                    throw new Error(`Failed to fetch ${url}: HTTP ${resp.status}`);
                }
                const bytes = await resp.arrayBuffer();
                result = await WebAssembly.instantiate(bytes, imports);
            }
        } else {
            const resp = await fetch(url);
            if (!resp.ok) {
                throw new Error(`Failed to fetch ${url}: HTTP ${resp.status}`);
            }
            const bytes = await resp.arrayBuffer();
            result = await WebAssembly.instantiate(bytes, imports);
        }
        return new GslicerWasm(result.instance);
    }

    /**
     * Allocates a temporary WASM buffer, copies `bytes` into it, invokes `fn(ptr, len)`,
     * and deallocates the input buffer in `finally`.
     * @template T
     * @param {Uint8Array} bytes
     * @param {(ptr: number, len: number) => T} fn
     * @returns {T}
     */
    _withBytes(bytes, fn) {
        const len = bytes ? bytes.byteLength : 0;
        if (len === 0) {
            return fn(0, 0);
        }
        const ptr = this.exports.gslicer_alloc(len);
        try {
            new Uint8Array(this.memory.buffer, ptr, len).set(bytes);
            return fn(ptr, len);
        } finally {
            this.exports.gslicer_dealloc(ptr, len);
        }
    }

    /**
     * Allocates and copies a JSON-serialized value into WASM memory for the duration of `fn`.
     * @template T
     * @param {unknown} obj
     * @param {(ptr: number, len: number) => T} fn
     * @returns {T}
     */
    _withJson(obj, fn) {
        const bytes = textEncoder.encode(JSON.stringify(obj ?? {}));
        return this._withBytes(bytes, fn);
    }

    _readError() {
        const ptr = this.exports.gslicer_error_ptr();
        const len = this.exports.gslicer_error_len();
        if (!ptr || len === 0) {
            return "Unknown WASM error";
        }
        const copy = new Uint8Array(this.memory.buffer, ptr, len).slice();
        return textDecoder.decode(copy);
    }

    _checkCode(code) {
        if (code < 0) {
            throw new Error(this._readError());
        }
        return code;
    }

    _readResultJson() {
        const ptr = this.exports.gslicer_result_ptr();
        const len = this.exports.gslicer_result_len();
        if (!ptr || len === 0) {
            return null;
        }
        const copy = new Uint8Array(this.memory.buffer, ptr, len).slice();
        return JSON.parse(textDecoder.decode(copy));
    }

    _readBinaryBytes() {
        const ptr = this.exports.gslicer_binary_ptr();
        const len = this.exports.gslicer_binary_len();
        if (!ptr || len === 0) {
            return new Uint8Array(0);
        }
        return new Uint8Array(this.memory.buffer, ptr, len).slice();
    }

    _readBinaryFloats() {
        const copy = this._readBinaryBytes();
        if (copy.byteLength < 4) {
            return new Float32Array(0);
        }
        const floatCount = Math.floor(copy.byteLength / 4);
        return new Float32Array(copy.buffer, 0, floatCount);
    }

    /**
     * Lists all built-in printer models supported by `gslicer-drivers`.
     * @returns {Array<{model_id: string, display_name: string, manufacturer: string, description: string, default_port: number, driver_id: string}>}
     */
    listModels() {
        this._checkCode(this.exports.gslicer_list_models());
        return this._readResultJson() || [];
    }

    /**
     * Creates a `PrinterProfile` for the given model and connection details.
     * @param {{model_id: string, id?: string, name?: string, host?: string, port?: number}} req
     */
    createProfile(req) {
        this._withJson(req, (ptr, len) => {
            this._checkCode(this.exports.gslicer_create_profile(ptr, len));
        });
        return this._readResultJson();
    }

    /**
     * Parses STL bytes, centers the mesh on the bed, and returns stats + mesh vertex/normal floats.
     * @param {Uint8Array} stlBytes
     * @param {{name?: string, bed_width?: number, bed_depth?: number, center_origin?: boolean}} opts
     */
    loadStl(stlBytes, opts = {}) {
        const inputBytes = stlBytes instanceof Uint8Array ? stlBytes : new Uint8Array(stlBytes);
        const optBytes = textEncoder.encode(JSON.stringify(opts));
        const stlLen = inputBytes.byteLength;
        const optLen = optBytes.byteLength;

        const stlPtr = stlLen > 0 ? this.exports.gslicer_alloc(stlLen) : 0;
        const optPtr = optLen > 0 ? this.exports.gslicer_alloc(optLen) : 0;
        try {
            if (stlLen > 0) {
                new Uint8Array(this.memory.buffer, stlPtr, stlLen).set(inputBytes);
            }
            if (optLen > 0) {
                new Uint8Array(this.memory.buffer, optPtr, optLen).set(optBytes);
            }
            this._checkCode(this.exports.gslicer_load_stl(stlPtr, stlLen, optPtr, optLen));
        } finally {
            if (optLen > 0) this.exports.gslicer_dealloc(optPtr, optLen);
            if (stlLen > 0) this.exports.gslicer_dealloc(stlPtr, stlLen);
        }

        const stats = this._readResultJson();
        const meshFloats = this._readBinaryFloats();
        return { stats, meshFloats };
    }

    /**
     * Generates a demo cube mesh centered on the bed.
     * @param {{name?: string, size?: number, bed_width?: number, bed_depth?: number, center_origin?: boolean}} opts
     */
    loadDemoCube(opts = {}) {
        this._withJson(opts, (ptr, len) => {
            this._checkCode(this.exports.gslicer_load_demo_cube(ptr, len));
        });
        const stats = this._readResultJson();
        const meshFloats = this._readBinaryFloats();
        return { stats, meshFloats };
    }

    /**
     * Recenters the currently loaded mesh for new bed dimensions or origin mode.
     * @param {{bed_width?: number, bed_depth?: number, center_origin?: boolean}} opts
     */
    recenterMesh(opts = {}) {
        this._withJson(opts, (ptr, len) => {
            this._checkCode(this.exports.gslicer_recenter_mesh(ptr, len));
        });
        const stats = this._readResultJson();
        const meshFloats = this._readBinaryFloats();
        return { stats, meshFloats };
    }

    /**
     * Initializes an incremental slice job with the given `SliceSettings`.
     * @param {object} settings
     * @returns {{total_layers: number}}
     */
    sliceBegin(settings) {
        this._withJson(settings, (ptr, len) => {
            this._checkCode(this.exports.gslicer_slice_begin(ptr, len));
        });
        return this._readResultJson();
    }

    /**
     * Advances the active slice job by up to `maxLayers`.
     * @param {number} maxLayers
     * @returns {{completed_layers: number, total_layers: number, finished: boolean}}
     */
    sliceStep(maxLayers = 16) {
        this._checkCode(this.exports.gslicer_slice_step(maxLayers >>> 0));
        return this._readResultJson();
    }

    /**
     * Exports toolpath line vertices up to `maxLayerIdx` (`-1` for all layers).
     * @param {number} maxLayerIdx
     * @returns {{layer_count: number, vertex_count: number, floats: Float32Array}}
     */
    getToolpath(maxLayerIdx = -1) {
        this._checkCode(this.exports.gslicer_get_toolpath(maxLayerIdx | 0));
        const info = this._readResultJson();
        const floats = this._readBinaryFloats();
        return { ...info, floats };
    }

    /**
     * Packages sliced layers into `.gx` or `.gcode` bytes using the printer's driver.
     * @param {object} profile
     * @param {object} settings
     * @param {string} filename
     */
    packageJob(profile, settings, filename = "") {
        this._withJson({ profile, settings, filename }, (ptr, len) => {
            this._checkCode(this.exports.gslicer_package_job(ptr, len));
        });
        const meta = this._readResultJson();
        const bytes = this._readBinaryBytes();
        return { ...meta, bytes };
    }

    /**
     * Creates a sans-I/O driver protocol session and returns its integer handle.
     * @param {{driver_id: string, op: string, filename?: string, start_after?: boolean}} req
     * @returns {number}
     */
    sessionCreate(req) {
        return this._withJson(req, (ptr, len) => {
            return this._checkCode(this.exports.gslicer_session_create(ptr, len));
        });
    }

    /**
     * Feeds raw bytes received from the printer TCP channel into the session.
     * @param {number} handle
     * @param {Uint8Array} bytes
     */
    sessionFeed(handle, bytes) {
        const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
        this._withBytes(data, (ptr, len) => {
            this._checkCode(this.exports.gslicer_session_feed(handle >>> 0, ptr, len));
        });
    }

    /**
     * Polls the next `DriverAction` from the session.
     * If `action.type === "send_bytes"`, attaches `action.bytes` (`Uint8Array`).
     * @param {number} handle
     */
    sessionPoll(handle) {
        this._checkCode(this.exports.gslicer_session_poll(handle >>> 0));
        const action = this._readResultJson();
        if (action && action.type === "send_bytes") {
            action.bytes = this._readBinaryBytes();
        }
        return action;
    }

    /**
     * Closes and releases a protocol session handle.
     * @param {number} handle
     */
    sessionClose(handle) {
        this.exports.gslicer_session_close(handle >>> 0);
    }
}

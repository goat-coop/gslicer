import { deletePlugin, listPlugins, savePlugin, seedStarterPlugins } from "./plugin_store.js";

const dec = new TextDecoder("utf-8"), enc = new TextEncoder();
const canvas = document.getElementById("viewport-canvas");
const gl = canvas.getContext("webgl2", { antialias: true, alpha: false }) || canvas.getContext("webgl", { antialias: true, alpha: false });
if (!gl) throw new Error("WebGL is not supported by this browser.");

const MESH_VS = "attribute vec3 a_pos;attribute vec3 a_normal;uniform mat4 u_mvp;varying vec3 v_normal;void main(){v_normal=a_normal;gl_Position=u_mvp*vec4(a_pos,1.0);}";
const MESH_FS = "precision mediump float;varying vec3 v_normal;uniform vec3 u_color;uniform float u_alpha;void main(){float nl=length(v_normal);vec3 n=nl>0.0001?v_normal/nl:vec3(0.0,0.0,1.0);vec3 l1=normalize(vec3(0.45,-0.55,0.70));vec3 l2=normalize(vec3(-0.40,0.55,0.35));float s=clamp(0.26+max(dot(n,l1),0.0)*0.68+max(dot(n,l2),0.0)*0.45+max(dot(-n,l1),0.0)*0.20,0.0,1.0);gl_FragColor=vec4(u_color*s,u_alpha);}";
const COLOR_MESH_VS = "attribute vec3 a_pos;attribute vec3 a_normal;attribute vec3 a_color;uniform mat4 u_mvp;varying vec3 v_normal;varying vec3 v_color;void main(){v_normal=a_normal;v_color=a_color;gl_Position=u_mvp*vec4(a_pos,1.0);}";
const COLOR_MESH_FS = "precision mediump float;varying vec3 v_normal;varying vec3 v_color;uniform float u_alpha;void main(){float nl=length(v_normal);vec3 n=nl>0.0001?v_normal/nl:vec3(0.0,0.0,1.0);vec3 l1=normalize(vec3(0.45,-0.55,0.70));vec3 l2=normalize(vec3(-0.40,0.55,0.35));float s=clamp(0.26+max(dot(n,l1),0.0)*0.68+max(dot(n,l2),0.0)*0.45+max(dot(-n,l1),0.0)*0.20,0.0,1.0);gl_FragColor=vec4(v_color*s,u_alpha);}";
const LINE_VS = "attribute vec3 a_pos;attribute vec3 a_color;uniform mat4 u_mvp;varying vec3 v_color;void main(){v_color=a_color;gl_Position=u_mvp*vec4(a_pos,1.0);}";
const LINE_FS = "precision mediump float;varying vec3 v_color;uniform float u_alpha;void main(){gl_FragColor=vec4(v_color,u_alpha);}";

function mkProg(vsSrc, fsSrc) {
    const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); return o; };
    const p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, vsSrc));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, fsSrc));
    gl.linkProgram(p);
    return p;
}

const meshProg = mkProg(MESH_VS, MESH_FS), cmProg = mkProg(COLOR_MESH_VS, COLOR_MESH_FS), lineProg = mkProg(LINE_VS, LINE_FS);
const mLoc = { pos: gl.getAttribLocation(meshProg, "a_pos"), norm: gl.getAttribLocation(meshProg, "a_normal"), mvp: gl.getUniformLocation(meshProg, "u_mvp"), col: gl.getUniformLocation(meshProg, "u_color"), alpha: gl.getUniformLocation(meshProg, "u_alpha") };
const cmLoc = { pos: gl.getAttribLocation(cmProg, "a_pos"), norm: gl.getAttribLocation(cmProg, "a_normal"), col: gl.getAttribLocation(cmProg, "a_color"), mvp: gl.getUniformLocation(cmProg, "u_mvp"), alpha: gl.getUniformLocation(cmProg, "u_alpha") };
const lLoc = { pos: gl.getAttribLocation(lineProg, "a_pos"), col: gl.getAttribLocation(lineProg, "a_color"), mvp: gl.getUniformLocation(lineProg, "u_mvp"), alpha: gl.getUniformLocation(lineProg, "u_alpha") };
const bufs = [gl.createBuffer(), gl.createBuffer(), gl.createBuffer(), gl.createBuffer()];
gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.clearColor(0.067, 0.082, 0.114, 1.0);

function syncSize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2), r = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.floor(r.width * dpr)), h = Math.max(1, Math.floor(r.height * dpr));
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    gl.viewport(0, 0, canvas.width, canvas.height);
}

const cfg = (typeof window !== "undefined" && window.GSLICER_CONFIG) || {};
const assetBase = (typeof cfg.assetBase === "string" && cfg.assetBase.trim()
    ? cfg.assetBase.trim()
    : new URL(".", import.meta.url).href).replace(/\/+$/, "");
const queryProxy = new URLSearchParams(location.search).get("proxy");
let proxyWsUrl = queryProxy && queryProxy.trim()
    ? queryProxy.trim()
    : cfg.proxy === true
        ? `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`
        : (typeof cfg.proxy === "string" && cfg.proxy.trim() ? cfg.proxy.trim() : null);

let exp = null, mp = null, ws = null, rafPending = false, accountSignedIn = false;
let pluginCache = [], goatPanels = [], lastToolError = "", watchTimer = null;
const watchedTools = new Map();

const DC_TAG_JSON = 0x01;
const DC_TAG_BINARY = 0x02;
const DC_TAG_LZ4 = 0x03;
const printerUnit = new Map();
const webrtcPeers = new Map();
const channelRoute = new Map();
const webrtcCooldown = new Map();
const accountOnlineUnits = new Set();

function unitCodeFromProxyUrl() {
    if (!proxyWsUrl) return "";
    const m = proxyWsUrl.match(/\/ws\/client\/([^/?#]+)/);
    return m ? decodeURIComponent(m[1]) : "";
}

function sendDcJson(dc, txt) {
    const body = enc.encode(txt);
    const out = new Uint8Array(1 + body.byteLength);
    out[0] = DC_TAG_JSON;
    out.set(body, 1);
    dc.send(out.buffer);
}

function sendDcBinary(peer, bytes, blockPtr, blockLen) {
    const dc = peer.dc;
    if (peer.lz4 && bytes.length === 8194 && blockLen > 0 && blockLen < 8192) {
        const out = new Uint8Array(3 + blockLen);
        out[0] = DC_TAG_LZ4;
        out.set(bytes.subarray(0, 2), 1);
        out.set(new Uint8Array(exp.memory.buffer, blockPtr, blockLen), 3);
        dc.send(out.buffer);
        return;
    }
    const out = new Uint8Array(1 + bytes.byteLength);
    out[0] = DC_TAG_BINARY;
    out.set(bytes, 1);
    dc.send(out.buffer);
}

function logFfFrame(dir, frame) {
    if (!frame || frame.byteLength < 3 || frame.byteLength > 256) return;
    const cid = (frame[0] << 8) | frame[1];
    const payload = frame.subarray(2);
    if (dir === "tx" && payload[0] !== 0x7e) return;
    if (dir === "rx" && payload[0] === 0x5a && payload[1] === 0x5a) return;
    console.log(`[ff ${dir} ch=${cid}]`, dec.decode(payload).replace(/[\r\n]+/g, " | ").trim());
}

function teardownWebrtcPeer(unitCode, peer, notifyChannels = true) {
    if (webrtcPeers.get(unitCode) === peer) webrtcPeers.delete(unitCode);
    for (const [cid, p] of Array.from(channelRoute.entries())) {
        if (p !== peer) continue;
        channelRoute.delete(cid);
        if (notifyChannels && exp) {
            const errJson = JSON.stringify({ type: "channel_error", channel_id: cid, message: "WebRTC DataChannel closed" });
            queueMicrotask(() => {
                if (exp) callStr((ptr, n) => exp.gslicer_app_ws_text(ptr, n), errJson);
            });
        }
    }
    try { peer.dc?.close(); } catch (_) {}
    try { peer.pc?.close(); } catch (_) {}
}

function closeAllWebrtcPeers() {
    for (const [u, peer] of Array.from(webrtcPeers.entries())) {
        teardownWebrtcPeer(u, peer, false);
    }
    channelRoute.clear();
}

async function ensureWebrtcPeer(unitCode) {
    if (!unitCode || !ws || ws.readyState !== 1 || typeof RTCPeerConnection !== "function") return;
    const now = performance.now();
    const cur = webrtcPeers.get(unitCode);
    if (cur) {
        if (cur.dc?.readyState === "open") return;
        if (now - cur.startedMs < 15000) return;
        teardownWebrtcPeer(unitCode, cur, true);
    }
    const lastFail = webrtcCooldown.get(unitCode);
    if (lastFail !== undefined && now - lastFail < 15000) return;

    const peerId = `p_${Math.random().toString(36).slice(2, 10)}`;
    const pc = new RTCPeerConnection({ iceServers: [{ urls: "stun:stun.l.google.com:19302" }] });
    const dc = pc.createDataChannel("gprint", { ordered: true });
    dc.binaryType = "arraybuffer";

    const peer = { unitCode, peerId, pc, dc, startedMs: now, remoteSet: false, pendingIce: [] };
    webrtcPeers.set(unitCode, peer);

    pc.onicecandidate = (ev) => {
        if (webrtcPeers.get(unitCode) !== peer) return;
        const cand = ev.candidate?.candidate;
        if (cand && ws && ws.readyState === 1) {
            ws.send(JSON.stringify({ type: "webrtc_ice", unit_code: unitCode, peer_id: peerId, candidate: cand }));
        }
    };
    pc.onconnectionstatechange = () => {
        if (webrtcPeers.get(unitCode) !== peer) return;
        const st = pc.connectionState;
        console.log(`[webrtc] connectionState (${unitCode}): ${st}`);
        if (st === "failed" || st === "closed") {
            webrtcCooldown.set(unitCode, performance.now());
            teardownWebrtcPeer(unitCode, peer, true);
        }
    };
    dc.onopen = () => {
        if (webrtcPeers.get(unitCode) !== peer) return;
        console.log(`[webrtc] Direct DataChannel open (${unitCode})`);
        showToastMsg(`Direct WebRTC connected (${unitCode})`);
    };
    dc.onclose = () => {
        if (webrtcPeers.get(unitCode) !== peer) return;
        webrtcCooldown.set(unitCode, performance.now());
        teardownWebrtcPeer(unitCode, peer, true);
    };
    dc.onmessage = (ev) => {
        if (webrtcPeers.get(unitCode) !== peer || !exp) return;
        if (!(ev.data instanceof ArrayBuffer)) return;
        const u8 = new Uint8Array(ev.data);
        if (u8.byteLength < 1) return;
        if (u8[0] === DC_TAG_LZ4 && u8.length === 1) {
            peer.lz4 = true;
        } else if (u8[0] === DC_TAG_JSON) {
            const text = dec.decode(u8.subarray(1));
            try {
                const msg = JSON.parse(text);
                if ((msg?.type === "channel_closed" || msg?.type === "channel_error") && msg.channel_id !== undefined) {
                    channelRoute.delete(msg.channel_id);
                }
            } catch (_) {}
            callStr((p, n) => exp.gslicer_app_ws_text(p, n), text);
        } else if (u8[0] === DC_TAG_BINARY) {
            const inner = u8.subarray(1);
            logFfFrame("rx", inner);
            withBytes(inner, (p, n) => exp.gslicer_app_ws_binary(p, n));
        }
    };

    try {
        const offer = await pc.createOffer();
        await pc.setLocalDescription(offer);
        if (webrtcPeers.get(unitCode) !== peer || !ws || ws.readyState !== 1) {
            teardownWebrtcPeer(unitCode, peer, false);
            return;
        }
        console.log(`[webrtc] sending offer (${unitCode}, peer=${peerId})`);
        ws.send(JSON.stringify({ type: "webrtc_offer", unit_code: unitCode, peer_id: peerId, sdp: offer.sdp }));
    } catch (err) {
        console.warn("[webrtc] offer failed:", err);
        webrtcCooldown.set(unitCode, performance.now());
        teardownWebrtcPeer(unitCode, peer, false);
    }
}

async function handleWebrtcSignal(msg) {
    const t = msg?.type;
    if (!t || !t.startsWith("webrtc_")) return false;
    let peer = null;
    if (msg.unit_code && webrtcPeers.get(msg.unit_code)?.peerId === msg.peer_id) {
        peer = webrtcPeers.get(msg.unit_code);
    } else {
        for (const p of webrtcPeers.values()) {
            if (p.peerId === msg.peer_id) { peer = p; break; }
        }
    }
    if (t === "webrtc_error") {
        console.warn("[webrtc] bridge signal error:", msg.message || msg);
        if (peer) {
            webrtcCooldown.set(peer.unitCode, performance.now());
            teardownWebrtcPeer(peer.unitCode, peer, true);
        }
        return true;
    }
    if (!peer) return true;
    if (t === "webrtc_answer" && msg.sdp) {
        try {
            console.log(`[webrtc] got answer (${peer.unitCode}, peer=${peer.peerId})`);
            await peer.pc.setRemoteDescription({ type: "answer", sdp: msg.sdp });
            peer.remoteSet = true;
            for (const c of peer.pendingIce) {
                peer.pc.addIceCandidate({ candidate: c, sdpMid: "0", sdpMLineIndex: 0 }).catch(() => {});
            }
            peer.pendingIce = [];
        } catch (err) {
            console.warn("[webrtc] setRemoteDescription failed:", err);
            webrtcCooldown.set(peer.unitCode, performance.now());
            teardownWebrtcPeer(peer.unitCode, peer, true);
        }
    } else if (t === "webrtc_ice" && msg.candidate) {
        if (peer.remoteSet) {
            peer.pc.addIceCandidate({ candidate: msg.candidate, sdpMid: "0", sdpMLineIndex: 0 }).catch(() => {});
        } else {
            peer.pendingIce.push(msg.candidate);
        }
    }
    return true;
}

function appendPyLog(line, isErr = false) {
    const el = document.getElementById("plugin-console");
    if (!el) return;
    const prefix = isErr ? "[err] " : "";
    el.textContent += `${prefix}${line}\n`;
    el.scrollTop = el.scrollHeight;
}

function reportGoatError(context, err) {
    let formatted = "";
    let shortMsg = err?.message || String(err);
    if (mp) {
        try {
            const g = mp.pyimport("goat");
            const raw = g._last_error_json();
            if (raw) {
                const info = JSON.parse(raw);
                formatted = info.formatted || "";
                const loc = info.line ? `${info.file}:${info.line}${info.col ? `:${info.col}` : ""}` : info.file;
                shortMsg = `${loc}: ${info.message || shortMsg}`;
            }
        } catch (_) {}
    }
    const text = formatted || `${context}: ${shortMsg}`;
    lastToolError = text;
    appendPyLog(text, true);
    showToastMsg(`${context}: ${shortMsg}`, true);
}

function toRawPluginUrl(url) {
    const m = url.trim().match(/^https?:\/\/github\.com\/([^/]+)\/([^/]+)\/blob\/(.+)$/);
    if (m) return `https://raw.githubusercontent.com/${m[1]}/${m[2]}/${m[3]}`;
    return url.trim();
}

async function installToolCode({ id, name, code, sourceUrl = null }) {
    const existing = pluginCache.find((p) => p.id === id);
    await savePlugin({
        id,
        name,
        code,
        enabled: existing ? existing.enabled : true,
        values: existing?.values || {},
        builtin: false,
        sourceUrl: sourceUrl ?? existing?.sourceUrl ?? null,
    });
    pluginCache = await listPlugins();
    renderPluginList();
    await syncGoatPlugins();
}

async function installPluginFromUrl(rawUrl) {
    const url = toRawPluginUrl(rawUrl);
    if (!url) return;
    if (url.startsWith("file:") && location.protocol !== "file:") {
        showToastMsg("Browsers block file:// fetch from https:// — use 'Load .py' to pick local files", true);
        pickToolFile();
        return;
    }
    const resp = await fetch(url, { cache: "no-store" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const code = await resp.text();
    const file = url.split("/").pop() || "tool.py";
    const id = file.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_") || "tool";
    await installToolCode({ id, name: file, code, sourceUrl: url });
    showToastMsg(`Loaded ${file}`);
}

async function reloadTool(p) {
    const w = watchedTools.get(p.id);
    if (w?.handle) {
        const f = await w.handle.getFile();
        w.lastModified = f.lastModified;
        await installToolCode({ id: p.id, name: f.name, code: await f.text() });
        showToastMsg(`Reloaded ${f.name}`);
        return;
    }
    if (p.sourceUrl) {
        await installPluginFromUrl(p.sourceUrl);
        return;
    }
    showToastMsg(`Re-open ${p.name} via Load .py to reload from disk`, true);
}

function ensureWatchLoop() {
    const anyWatching = [...watchedTools.values()].some((w) => w.watching);
    if (!anyWatching && watchTimer) {
        clearInterval(watchTimer);
        watchTimer = null;
        return;
    }
    if (anyWatching && !watchTimer) {
        watchTimer = setInterval(async () => {
            for (const [id, w] of watchedTools.entries()) {
                if (!w.watching) continue;
                try {
                    const f = await w.handle.getFile();
                    if (f.lastModified !== w.lastModified) {
                        w.lastModified = f.lastModified;
                        await installToolCode({ id, name: f.name, code: await f.text() });
                        appendPyLog(`Reloaded ${f.name}`);
                    }
                } catch (_) {}
            }
        }, 800);
    }
}

async function pickToolFile() {
    if (window.showOpenFilePicker) {
        try {
            const [handle] = await window.showOpenFilePicker({
                types: [{ description: "Python Tool", accept: { "text/x-python": [".py"] } }],
            });
            if (!handle) return;
            const f = await handle.getFile();
            const id = f.name.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_") || "tool";
            watchedTools.set(id, { handle, lastModified: f.lastModified, watching: true });
            await installToolCode({ id, name: f.name, code: await f.text() });
            ensureWatchLoop();
            showToastMsg(`Loaded ${f.name} (watching)`);
            return;
        } catch (err) {
            if (err?.name === "AbortError") return;
        }
    }
    document.getElementById("plugin-file-input")?.click();
}

const str = (p, n) => n ? dec.decode(new Uint8Array(exp.memory.buffer, p, n)) : "";
const byId = (p, n) => document.getElementById(str(p, n));
function withBytes(b, fn) {
    const n = b.byteLength, p = n ? exp.gslicer_alloc(n) : 0;
    try { if (n) new Uint8Array(exp.memory.buffer, p, n).set(b); return fn(p, n); }
    finally { if (n) exp.gslicer_dealloc(p, n); }
}
function withF32(arr, fn) {
    const byteLen = arr.byteLength, p = byteLen ? exp.gslicer_alloc(byteLen) : 0;
    try {
        if (byteLen) new Float32Array(exp.memory.buffer, p, arr.length).set(arr);
        return fn(p, arr.length);
    } finally {
        if (byteLen) exp.gslicer_dealloc(p, byteLen);
    }
}
const callStr = (fn, a, b) => {
    const ba = enc.encode(a);
    if (b === undefined) return withBytes(ba, (pa, na) => fn(pa, na));
    const bb = enc.encode(b);
    return withBytes(ba, (pa, na) => withBytes(bb, (pb, nb) => fn(pa, na, pb, nb)));
};

function showToastMsg(msg, isError = false) {
    const t = document.getElementById("toast-bar");
    if (!t) return;
    t.textContent = msg;
    t.className = isError ? "toast-bar toast-error" : "toast-bar";
}

function getAllPluginValues() {
    const out = {};
    for (const p of pluginCache) out[p.id] = p.values || {};
    return out;
}

function renderGoatPanels() {
    const root = document.getElementById("goat-panels-root");
    if (!root) return;
    root.innerHTML = "";
    for (const panel of goatPanels) {
        const card = document.createElement("div");
        card.className = "goat-panel";
        const title = document.createElement("div");
        title.className = "goat-panel-title";
        title.textContent = panel.title || panel.id;
        card.appendChild(title);

        const pluginRec = pluginCache.find((p) => p.id === panel.plugin);
        const vals = (pluginRec && pluginRec.values) || {};

        for (const c of panel.controls || []) {
            const row = document.createElement("div");
            row.className = "goat-ctrl-row";
            if (c.type === "button") {
                const btn = document.createElement("button");
                btn.type = "button";
                btn.className = "btn btn-sm btn-primary";
                btn.textContent = c.label || c.id;
                btn.addEventListener("click", async () => {
                    if (!mp) return;
                    try {
                        await mp.runPythonAsync(`import goat\ngoat._trigger_action(${JSON.stringify(panel.plugin)}, ${JSON.stringify(c.id)})`);
                    } catch (err) {
                        reportGoatError(`Tool '${panel.plugin}'`, err);
                    }
                });
                row.appendChild(btn);
            } else {
                const lbl = document.createElement("label");
                const nameSpan = document.createElement("span");
                nameSpan.textContent = c.label || c.id;
                const valSpan = document.createElement("span");
                const cur = vals[c.id] !== undefined ? vals[c.id] : c.default;
                lbl.appendChild(nameSpan);
                lbl.appendChild(valSpan);
                row.appendChild(lbl);

                let input;
                if (c.type === "select") {
                    input = document.createElement("select");
                    for (const opt of c.options || []) {
                        const o = document.createElement("option");
                        o.value = opt;
                        o.textContent = opt;
                        if (String(cur) === opt) o.selected = true;
                        input.appendChild(o);
                    }
                } else {
                    input = document.createElement("input");
                    if (c.type === "slider") {
                        input.type = "range";
                        input.min = String(c.min ?? 0);
                        input.max = String(c.max ?? 1);
                        input.step = String(c.step ?? 0.1);
                        input.value = String(cur ?? 0);
                        valSpan.textContent = String(input.value);
                    } else if (c.type === "number") {
                        input.type = "number";
                        input.min = String(c.min ?? 0);
                        input.max = String(c.max ?? 100);
                        input.step = String(c.step ?? 0.1);
                        input.value = String(cur ?? 0);
                    } else if (c.type === "toggle") {
                        input.type = "checkbox";
                        input.checked = Boolean(cur);
                    } else if (c.type === "color") {
                        input.type = "color";
                        input.value = String(cur || "#00ffff");
                    } else if (c.type === "file") {
                        input.type = "file";
                        input.accept = c.accept || "*/*";
                    } else {
                        input.type = "text";
                        input.value = String(cur ?? "");
                    }
                }

                input.addEventListener("input", async () => {
                    if (c.type === "file") return;
                    const v = c.type === "toggle"
                        ? input.checked
                        : (c.type === "slider" || c.type === "number")
                            ? Number(input.value)
                            : input.value;
                    if (c.type === "slider") valSpan.textContent = String(v);
                    if (pluginRec) {
                        pluginRec.values = pluginRec.values || {};
                        pluginRec.values[c.id] = v;
                        await savePlugin(pluginRec);
                    }
                });
                row.appendChild(input);
            }
            card.appendChild(row);
        }
        root.appendChild(card);
    }
}

async function syncGoatPlugins() {
    if (!mp) return;
    goatPanels = [];
    const g = mp.pyimport("goat");
    g._reset_registry();
    for (const p of pluginCache) {
        if (!p.enabled) continue;
        try {
            const fname = p.name || `${p.id}.py`;
            await mp.runPythonAsync(`import goat\ngoat._exec_plugin(${JSON.stringify(p.id)}, ${JSON.stringify(p.code)}, ${JSON.stringify(fname)})`);
        } catch (err) {
            reportGoatError(`Tool '${p.name || p.id}'`, err);
        }
    }
    renderGoatPanels();
}

function renderPluginList() {
    const listEl = document.getElementById("plugin-list");
    if (!listEl) return;
    listEl.innerHTML = "";
    for (const p of pluginCache) {
        const row = document.createElement("div");
        row.className = "plugin-row";
        const lbl = document.createElement("label");
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = Boolean(p.enabled);
        cb.addEventListener("change", async () => {
            p.enabled = cb.checked;
            await savePlugin(p);
            await syncGoatPlugins();
        });
        const span = document.createElement("span");
        span.textContent = p.name || p.id;
        lbl.appendChild(cb);
        lbl.appendChild(span);
        row.appendChild(lbl);

        const w = watchedTools.get(p.id);
        if (w) {
            const watchLbl = document.createElement("label");
            watchLbl.style.fontSize = "0.75rem";
            const watchCb = document.createElement("input");
            watchCb.type = "checkbox";
            watchCb.checked = w.watching;
            watchCb.addEventListener("change", () => {
                w.watching = watchCb.checked;
                ensureWatchLoop();
            });
            watchLbl.appendChild(watchCb);
            watchLbl.appendChild(document.createTextNode("Watch"));
            row.appendChild(watchLbl);
        }

        if (w || p.sourceUrl) {
            const relBtn = document.createElement("button");
            relBtn.type = "button";
            relBtn.className = "btn btn-sm btn-secondary";
            relBtn.textContent = "Reload";
            relBtn.addEventListener("click", () => reloadTool(p).catch((err) => showToastMsg(`Reload failed: ${err.message}`, true)));
            row.appendChild(relBtn);
        }

        if (!p.builtin) {
            const del = document.createElement("button");
            del.type = "button";
            del.className = "btn btn-sm btn-danger";
            del.textContent = "Remove";
            del.addEventListener("click", async () => {
                watchedTools.delete(p.id);
                ensureWatchLoop();
                await deletePlugin(p.id);
                pluginCache = await listPlugins();
                renderPluginList();
                await syncGoatPlugins();
            });
            row.appendChild(del);
        }
        listEl.appendChild(row);
    }
}

async function runGoatLayerHooks(layerCount) {
    if (!mp || !layerCount || !pluginCache.some((p) => p.enabled)) return;
    try {
        await mp.runPythonAsync(`import goat\ngoat._run_layer_hooks(${layerCount | 0})`);
    } catch (err) {
        reportGoatError("Layer hook", err);
    }
}

globalThis.__gslicerGoatHost = {
    loadTrianglesF32: (name, float32Arr, toolsArr = null) => {
        if (!exp) return -1;
        const nb = enc.encode(name || "script_mesh");
        if (toolsArr && toolsArr.byteLength > 0 && exp.gslicer_app_load_triangles_tools_f32) {
            return withBytes(nb, (np, nl) => withF32(float32Arr, (fp, fl) =>
                withBytes(toolsArr, (tp, tl) => exp.gslicer_app_load_triangles_tools_f32(np, nl, fp, fl, tp, tl))
            ));
        }
        return withBytes(nb, (np, nl) => withF32(float32Arr, (fp, fl) => exp.gslicer_app_load_triangles_f32(np, nl, fp, fl)));
    },
    layerCount: () => (exp ? exp.gslicer_app_layer_count() >>> 0 : 0),
    exportLayerJson: (idx) => {
        if (!exp || exp.gslicer_app_export_layer_json(idx) !== 0) return null;
        return str(exp.gslicer_app_result_ptr(), exp.gslicer_app_result_len());
    },
    importLayerJson: (idx, jsonStr) => {
        if (!exp) return -1;
        return callStr((p, n) => exp.gslicer_app_import_layer_json(idx, p, n), jsonStr);
    },
    repackage: () => (exp ? exp.gslicer_app_repackage() : -1),
    applySettingsJson: (jsonStr) => (exp ? callStr((p, n) => exp.gslicer_app_apply_settings_json(p, n), jsonStr) : -1),
    droolLevel: () => (exp?.gslicer_app_drool_level ? exp.gslicer_app_drool_level() : 0.85),
    uiRegister: (schemaJson) => {
        try {
            goatPanels = JSON.parse(schemaJson || "[]");
            renderGoatPanels();
            return 0;
        } catch (_) {
            return -1;
        }
    },
    uiGetValuesJson: () => JSON.stringify(getAllPluginValues()),
    storeGet: (key) => {
        try { return localStorage.getItem(`gslicer_goat_kv:${key}`); } catch (_) { return null; }
    },
    storeSet: (key, val) => {
        try { localStorage.setItem(`gslicer_goat_kv:${key}`, val); return 0; } catch (_) { return -1; }
    },
    toast: (msg, isError) => showToastMsg(msg, isError),
};

const env = {
    host_dom_set_text: (ip, il, tp, tl) => { const e = byId(ip, il); if (e) e.textContent = str(tp, tl); },
    host_dom_set_html: (ip, il, hp, hl) => { const e = byId(ip, il); if (e) e.innerHTML = str(hp, hl); },
    host_dom_set_value: (ip, il, vp, vl) => { const e = byId(ip, il); if (e) e.value = str(vp, vl); },
    host_dom_set_disabled: (ip, il, d) => { const e = byId(ip, il); if (e) e.disabled = d !== 0; },
    host_dom_set_class: (ip, il, cp, cl, present) => {
        const e = byId(ip, il); if (!e) return;
        const c = str(cp, cl);
        if (present < 0) e.className = c; else e.classList.toggle(c, present !== 0);
    },
    host_dom_set_style: (ip, il, pp, pl, vp, vl) => {
        const e = byId(ip, il); if (!e) return;
        const p = str(pp, pl), v = str(vp, vl);
        if (v) e.style.setProperty(p, v); else e.style.removeProperty(p);
    },
    host_dom_set_attr: (ip, il, ap, al, vp, vl) => { const e = byId(ip, il); if (e) e.setAttribute(str(ap, al), str(vp, vl)); },
    host_dom_get_value: (ip, il, op, oc) => {
        const e = byId(ip, il), b = enc.encode(e ? String(e.value ?? "") : ""), n = Math.min(b.byteLength, oc);
        if (n) new Uint8Array(exp.memory.buffer, op, n).set(b.subarray(0, n));
        return n;
    },
    host_dom_get_checked: (ip, il) => { const e = byId(ip, il); return e && e.checked ? 1 : 0; },
    host_now_ms: () => performance.now(),
    host_request_frame: () => { if (!rafPending) { rafPending = true; requestAnimationFrame(() => { rafPending = false; exp.gslicer_app_frame(); }); } },
    host_set_timeout: (tag, ms) => setTimeout(() => exp.gslicer_app_timeout(tag), Math.max(0, ms)),
    host_download_bytes: (np, nl, dp, dl) => {
        const bytes = new Uint8Array(exp.memory.buffer, dp, dl).slice();
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
        a.download = str(np, nl); document.body.appendChild(a); a.click(); a.remove(); URL.revokeObjectURL(a.href);
    },
    host_has_proxy: () => (proxyWsUrl ? 1 : 0),
    host_goat_notify_sliced: (layerCount) => queueMicrotask(() => runGoatLayerHooks(layerCount)),
    host_ws_connect: () => {
        if (!proxyWsUrl) return;
        if (ws && (ws.readyState === 0 || ws.readyState === 1)) return;
        const sock = new WebSocket(proxyWsUrl);
        sock.binaryType = "arraybuffer"; ws = sock;
        sock.onopen = () => {
            if (ws === sock) {
                exp.gslicer_app_ws_open();
                const directUnit = unitCodeFromProxyUrl();
                if (directUnit) void ensureWebrtcPeer(directUnit);
                for (const u of accountOnlineUnits) void ensureWebrtcPeer(u);
            }
        };
        sock.onclose = () => {
            if (ws === sock) {
                closeAllWebrtcPeers();
                exp.gslicer_app_ws_close();
            }
        };
        sock.onmessage = (ev) => {
            if (ws !== sock) return;
            if (ev.data instanceof ArrayBuffer) {
                const inner = new Uint8Array(ev.data);
                logFfFrame("rx", inner);
                withBytes(inner, (p, n) => exp.gslicer_app_ws_binary(p, n));
                return;
            }
            const txt = String(ev.data);
            try {
                const msg = JSON.parse(txt);
                if (msg?.type?.startsWith("webrtc_")) {
                    void handleWebrtcSignal(msg);
                    return;
                }
                const fallbackUnit = unitCodeFromProxyUrl();
                if (msg?.type === "printers_snapshot" && Array.isArray(msg.printers)) {
                    const liveUnits = new Set();
                    for (const p of msg.printers) {
                        const u = p?.unit_code || fallbackUnit;
                        if (p?.id && u) printerUnit.set(p.id, u);
                        const offline = p?.phase?.state === "error" && String(p?.phase?.message || "").toLowerCase().includes("offline");
                        if (u && !offline) liveUnits.add(u);
                    }
                    for (const u of liveUnits) void ensureWebrtcPeer(u);
                } else if (msg?.type === "printer_status" && msg.printer?.id) {
                    const u = msg.printer.unit_code || fallbackUnit;
                    if (u) {
                        printerUnit.set(msg.printer.id, u);
                        const offline = msg.printer?.phase?.state === "error" && String(msg.printer?.phase?.message || "").toLowerCase().includes("offline");
                        if (!offline) void ensureWebrtcPeer(u);
                    }
                } else if ((msg?.type === "channel_closed" || msg?.type === "channel_error") && msg.channel_id !== undefined) {
                    channelRoute.delete(msg.channel_id);
                }
            } catch (_) {}
            callStr((p, n) => exp.gslicer_app_ws_text(p, n), txt);
        };
    },
    host_ws_send_text: (p, n) => {
        if (!ws || ws.readyState !== 1) return 0;
        const txt = str(p, n);
        let msg = null;
        try { msg = JSON.parse(txt); } catch (_) {}
        let sentViaDc = false;
        if (msg?.type === "open_channel") {
            const unit = printerUnit.get(msg.printer_id) || unitCodeFromProxyUrl();
            const peer = unit ? webrtcPeers.get(unit) : null;
            if (peer?.dc?.readyState === "open") {
                try {
                    sendDcJson(peer.dc, txt);
                    channelRoute.set(msg.channel_id, peer);
                    sentViaDc = true;
                } catch (_) {
                    teardownWebrtcPeer(unit, peer, true);
                }
            }
            if (!sentViaDc && unit) void ensureWebrtcPeer(unit);
        } else if (msg?.type === "close_channel") {
            const peer = channelRoute.get(msg.channel_id);
            if (peer?.dc?.readyState === "open") {
                try {
                    sendDcJson(peer.dc, txt);
                    sentViaDc = true;
                } catch (_) {}
            }
        }
        if (!sentViaDc) ws.send(txt);
        if (accountSignedIn && msg && msg.type === "open_channel" && msg.purpose === "upload") {
            const printerId = msg.printer_id;
            const filename = msg.filename || "print.gx";
            queueMicrotask(() => {
                const grams = exp?.gslicer_app_last_filament_grams ? exp.gslicer_app_last_filament_grams() : 0;
                fetch("/api/queue", {
                    method: "POST",
                    credentials: "same-origin",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify({
                        printer_id: printerId,
                        filename,
                        filament_grams: grams,
                        status: "printing",
                    }),
                }).then(() => refreshQueueAndFilament()).catch(() => {});
            });
        }
        return 1;
    },
    host_ws_send_binary: (p, n, blockPtr, blockLen) => {
        const bytes = new Uint8Array(exp.memory.buffer, p, n);
        logFfFrame("tx", bytes);
        if (bytes.byteLength >= 2) {
            const cid = (bytes[0] << 8) | bytes[1];
            const peer = channelRoute.get(cid);
            if (peer) {
                if (peer.dc?.readyState === "open") {
                    try {
                        sendDcBinary(peer, bytes, blockPtr, blockLen);
                        return 1;
                    } catch (_) {}
                }
                return 0;
            }
        }
        if (!ws || ws.readyState !== 1) return 0;
        ws.send(bytes.slice().buffer);
        return 1;
    },
    host_ws_buffered_amount: () => {
        if (channelRoute.size > 0) {
            let maxBuf = 0;
            for (const peer of channelRoute.values()) {
                if (peer?.dc?.readyState === "open") {
                    maxBuf = Math.max(maxBuf, peer.dc.bufferedAmount >>> 0);
                }
            }
            return maxBuf;
        }
        return ws ? ws.bufferedAmount >>> 0 : 0;
    },
    host_gl_upload_buffer: (slot, dp, fl, dyn) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, bufs[slot]);
        gl.bufferData(gl.ARRAY_BUFFER, fl ? new Float32Array(exp.memory.buffer, dp, fl) : new Float32Array(0), dyn ? gl.DYNAMIC_DRAW : gl.STATIC_DRAW);
    },
    host_gl_append_toolpath: (fp, fl, off, dlen, cap, realloc) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, bufs[3]);
        if (realloc) {
            const tmp = new Float32Array(cap);
            if (fl) tmp.set(new Float32Array(exp.memory.buffer, fp, fl), 0);
            gl.bufferData(gl.ARRAY_BUFFER, tmp, gl.DYNAMIC_DRAW);
        } else if (dlen) {
            gl.bufferSubData(gl.ARRAY_BUFFER, off * 4, new Float32Array(exp.memory.buffer, fp + off * 4, dlen));
        }
    },
    host_gl_canvas_aspect: () => { syncSize(); return canvas.width / Math.max(1, canvas.height); },
    host_gl_render: (mvpPtr, below, showMesh, ghostMesh, bedV, plateV, meshV, tpV) => {
        syncSize(); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        const mvp = new Float32Array(exp.memory.buffer, mvpPtr, 16).slice();
        const drawMesh = (buf, cnt, col, a, ghost) => {
            gl.useProgram(meshProg); gl.uniformMatrix4fv(mLoc.mvp, false, mvp);
            gl.uniform3f(mLoc.col, col[0], col[1], col[2]); gl.uniform1f(mLoc.alpha, a);
            if (ghost) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
            gl.bindBuffer(gl.ARRAY_BUFFER, buf);
            gl.enableVertexAttribArray(mLoc.pos); gl.vertexAttribPointer(mLoc.pos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(mLoc.norm); gl.vertexAttribPointer(mLoc.norm, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.TRIANGLES, 0, cnt);
            if (ghost) { gl.depthMask(true); gl.disable(gl.BLEND); }
        };
        const drawColoredMesh = (buf, cnt, a, ghost) => {
            gl.useProgram(cmProg); gl.uniformMatrix4fv(cmLoc.mvp, false, mvp);
            gl.uniform1f(cmLoc.alpha, a);
            if (ghost) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
            gl.bindBuffer(gl.ARRAY_BUFFER, buf);
            gl.enableVertexAttribArray(cmLoc.pos); gl.vertexAttribPointer(cmLoc.pos, 3, gl.FLOAT, false, 36, 0);
            gl.enableVertexAttribArray(cmLoc.norm); gl.vertexAttribPointer(cmLoc.norm, 3, gl.FLOAT, false, 36, 12);
            gl.enableVertexAttribArray(cmLoc.col); gl.vertexAttribPointer(cmLoc.col, 3, gl.FLOAT, false, 36, 24);
            gl.drawArrays(gl.TRIANGLES, 0, cnt);
            gl.disableVertexAttribArray(cmLoc.col);
            if (ghost) { gl.depthMask(true); gl.disable(gl.BLEND); }
        };
        const drawLines = (buf, cnt, a, blend) => {
            gl.useProgram(lineProg); gl.uniformMatrix4fv(lLoc.mvp, false, mvp); gl.uniform1f(lLoc.alpha, a);
            if (blend) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
            gl.bindBuffer(gl.ARRAY_BUFFER, buf);
            gl.enableVertexAttribArray(lLoc.pos); gl.vertexAttribPointer(lLoc.pos, 3, gl.FLOAT, false, 24, 0);
            gl.enableVertexAttribArray(lLoc.col); gl.vertexAttribPointer(lLoc.col, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.LINES, 0, cnt);
            if (blend) { gl.depthMask(true); gl.disable(gl.BLEND); }
        };
        if (!below && plateV > 0) drawMesh(bufs[1], plateV, [0.10, 0.125, 0.175], 1.0, false);
        if (bedV > 0) drawLines(bufs[0], bedV, below ? 0.28 : 1.0, Boolean(below));
        if (tpV > 0) drawLines(bufs[3], tpV, 1.0, false);
        if (showMesh && meshV > 0) drawColoredMesh(bufs[2], meshV, ghostMesh ? 0.28 : 1.0, Boolean(ghostMesh));
    },
};

async function loadGslicerWasm() {
    const wasmUrl = `${assetBase}/gslicer.wasm`;
    if (typeof WebAssembly.instantiateStreaming === "function") {
        try { return await WebAssembly.instantiateStreaming(fetch(wasmUrl), { env }); }
        catch (_) { return await WebAssembly.instantiate(await (await fetch(wasmUrl)).arrayBuffer(), { env }); }
    }
    return WebAssembly.instantiate(await (await fetch(wasmUrl)).arrayBuffer(), { env });
}

async function loadMicroPythonWasm() {
    const mod = await import(`${assetBase}/micropython.mjs`);
    return mod.loadMicroPython({
        url: `${assetBase}/micropython.wasm`,
        heapsize: 128 * 1024 * 1024,
        stdout: (line) => { console.log("[mpy]", line); appendPyLog(line, false); },
        stderr: (line) => { console.error("[mpy]", line); appendPyLog(line, true); },
    });
}

async function handleModelFile(file) {
    showToastMsg(`Loading ${file.name}...`, false);
    await new Promise((r) => requestAnimationFrame(r));
    const ab = await file.arrayBuffer();
    const bytes = new Uint8Array(ab);
    const low = file.name.toLowerCase();
    const isNativeFmt = low.endsWith(".stl") || low.endsWith(".3mf");
    const vals = getAllPluginValues();
    const multiPlate = Boolean(vals?.model_loader?.multi_plate);
    const otherImportersEnabled = pluginCache.some(
        (p) => p.enabled && p.id !== "model_loader" && /\bregister_importer\s*\(/.test(p.code || "")
    );
    if (mp && (!isNativeFmt || multiPlate || otherImportersEnabled)) {
        try {
            const g = mp.pyimport("goat");
            if (g._has_importer(file.name)) {
                globalThis.__gslicerGoatHost._pendingFile = bytes;
                await mp.runPythonAsync(`import goat\ngoat._run_importer(${JSON.stringify(file.name)})`);
                return;
            }
        } catch (err) {
            reportGoatError(`Importer '${file.name}'`, err);
            return;
        }
    }
    withBytes(enc.encode(file.name), (np, nl) => withBytes(bytes, (bp, bl) => exp.gslicer_app_load_stl(np, nl, bp, bl)));
}

async function refreshQueueAndFilament() {
    if (!accountSignedIn) return;
    try {
        const resp = await fetch("/api/queue", { credentials: "same-origin" });
        if (!resp.ok) return;
        const data = await resp.json();
        const f = data.filament || {};
        const pill = document.getElementById("account-filament");
        if (pill) {
            pill.textContent = `Filament: ${f.grams_used ?? 0} g (${f.kg_pct ?? 0}% of 1 kg · $${Number(f.suggested_usd ?? 0).toFixed(2)})`;
        }
        const qEl = document.getElementById("printer-queue");
        if (!qEl) return;
        const jobs = data.jobs || [];
        if (!jobs.length) {
            qEl.innerHTML = '<div class="empty-state">No queued prints.</div>';
            return;
        }
        qEl.innerHTML = "";
        for (const j of jobs) {
            const row = document.createElement("div");
            row.className = "printer-card";
            const info = document.createElement("div");
            info.style.cssText = "display:flex;justify-content:space-between;align-items:center;gap:0.5rem;";
            const title = document.createElement("span");
            title.textContent = `${j.filename} (${j.filament_grams} g) · @${j.user_handle} · ${j.status}`;
            info.appendChild(title);
            if (j.mine && (j.status === "queued" || j.status === "printing")) {
                const cancelBtn = document.createElement("button");
                cancelBtn.type = "button";
                cancelBtn.className = "btn btn-sm btn-danger";
                cancelBtn.textContent = "Cancel";
                cancelBtn.addEventListener("click", async () => {
                    await fetch(`/api/queue/${j.id}/cancel`, { method: "POST", credentials: "same-origin" });
                    await refreshQueueAndFilament();
                });
                info.appendChild(cancelBtn);
            }
            row.appendChild(info);
            qEl.appendChild(row);
        }
    } catch (_) {}
}

async function start() {
    if (!proxyWsUrl) {
        try {
            const resp = await fetch("/api/units", { credentials: "same-origin" });
            if (resp.ok) {
                accountSignedIn = true;
                proxyWsUrl = `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws/account`;
                const units = await resp.json().catch(() => []);
                if (Array.isArray(units)) {
                    for (const u of units) {
                        if (u?.code && u.online) accountOnlineUnits.add(u.code);
                        if (Array.isArray(u?.printers)) {
                            for (const p of u.printers) {
                                if (p?.id && u?.code) printerUnit.set(p.id, u.code);
                            }
                        }
                    }
                }
            }
        } catch (_) {}
    }
    const [gsRes, mpInst, plugins] = await Promise.all([
        loadGslicerWasm(),
        loadMicroPythonWasm(),
        seedStarterPlugins(assetBase),
    ]);
    exp = gsRes.instance.exports;
    mp = mpInst;
    pluginCache = plugins;

    const gsAbi = exp.gslicer_abi_version();
    const mpAbi = mp.pyimport("goat").abi_version();
    if (gsAbi !== mpAbi) {
        throw new Error(`ABI version mismatch: gslicer.wasm=${gsAbi}, micropython.wasm=${mpAbi}`);
    }

    document.addEventListener("click", (e) => {
        const actBtn = e.target.closest("#printer-list button[data-action]");
        if (actBtn) { e.stopPropagation(); callStr((pa, la, pi, li) => exp.gslicer_app_printer_action(pa, la, pi, li), actBtn.dataset.action, actBtn.dataset.id || ""); return; }
        const card = e.target.closest("#printer-list .printer-card[data-printer-id]");
        if (card) { callStr((pa, la, pi, li) => exp.gslicer_app_printer_action(pa, la, pi, li), "select", card.dataset.printerId || ""); return; }
        const btn = e.target.closest("button[id]");
        if (btn) callStr((p, n) => exp.gslicer_app_click(p, n), btn.id);
    });
    const onField = (e) => { if (e.target?.id) callStr((p, n) => exp.gslicer_app_input(p, n), e.target.id); };
    document.addEventListener("input", onField);
    document.addEventListener("change", async (e) => {
        if (e.target?.id === "stl-input") {
            const f = e.target.files?.[0];
            if (f) await handleModelFile(f);
            e.target.value = "";
        } else if (e.target?.id === "plugin-file-input") {
            const f = e.target.files?.[0];
            if (f) {
                const code = await f.text();
                const id = f.name.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_") || "tool";
                await installToolCode({ id, name: f.name, code });
                showToastMsg(`Loaded ${f.name}`);
            }
            e.target.value = "";
        } else onField(e);
    });
    document.getElementById("btn-load-tool")?.addEventListener("click", () => pickToolFile());
    document.getElementById("btn-install-plugin-url")?.addEventListener("click", async () => {
        const inp = document.getElementById("plugin-url-input");
        const url = inp?.value.trim();
        if (!url) return;
        try {
            await installPluginFromUrl(url);
            inp.value = "";
        } catch (err) {
            showToastMsg(`Load failed: ${err.message}`, true);
        }
    });
    document.getElementById("btn-copy-console")?.addEventListener("click", async () => {
        const c = document.getElementById("plugin-console");
        const text = lastToolError || c?.textContent?.trim() || "";
        if (!text) return;
        try {
            await navigator.clipboard.writeText(text);
            showToastMsg("Copied error to clipboard");
        } catch (_) {
            showToastMsg("Clipboard copy blocked by browser", true);
        }
    });
    document.getElementById("btn-clear-console")?.addEventListener("click", () => {
        lastToolError = "";
        const c = document.getElementById("plugin-console");
        if (c) c.textContent = "";
    });
    document.getElementById("add-printer-form").addEventListener("submit", (e) => { e.preventDefault(); exp.gslicer_app_submit_add_printer(); });
    document.getElementById("btn-queue-print")?.addEventListener("click", async () => {
        if (!accountSignedIn) {
            showToastMsg("Sign in at /account/ to use the shared print queue", true);
            return;
        }
        const sel = document.querySelector("#printer-list .printer-card.selected") || document.querySelector("#printer-list .printer-card[data-printer-id]");
        const pid = sel?.dataset?.printerId;
        if (!pid) {
            showToastMsg("Select a printer first", true);
            return;
        }
        const grams = exp.gslicer_app_last_filament_grams ? exp.gslicer_app_last_filament_grams() : 0;
        const modelText = document.getElementById("hud-model")?.textContent || "print";
        const filename = `${modelText.replace(/[^a-zA-Z0-9._-]+/g, "_").slice(0, 48) || "print"}.gx`;
        const resp = await fetch("/api/queue", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ printer_id: pid, filename, filament_grams: grams, status: "queued" }),
        });
        if (resp.ok) {
            showToastMsg(`Queued ${filename} (${grams.toFixed(1)} g)`);
            await refreshQueueAndFilament();
        } else {
            showToastMsg("Failed to queue print", true);
        }
    });

    const wrap = document.getElementById("viewport-wrap"), drop = document.getElementById("drop-overlay");
    let dragDepth = 0;
    wrap.addEventListener("dragenter", (e) => { e.preventDefault(); dragDepth += 1; drop.classList.remove("hidden"); });
    wrap.addEventListener("dragover", (e) => e.preventDefault());
    wrap.addEventListener("dragleave", (e) => { e.preventDefault(); dragDepth = Math.max(0, dragDepth - 1); if (!dragDepth) drop.classList.add("hidden"); });
    wrap.addEventListener("drop", async (e) => {
        e.preventDefault(); dragDepth = 0; drop.classList.add("hidden");
        const files = Array.from(e.dataTransfer?.files || []);
        const f = files.find((x) => /\.(stl|3mf)$/i.test(x.name)) || files[0];
        if (f) await handleModelFile(f);
    });

    let activePid = null;
    canvas.addEventListener("pointerdown", (e) => { if (activePid !== null) return; activePid = e.pointerId; canvas.setPointerCapture(e.pointerId); exp.gslicer_app_pointer(0, e.clientX, e.clientY, e.button, e.shiftKey ? 1 : 0); });
    canvas.addEventListener("pointermove", (e) => { if (e.pointerId === activePid) exp.gslicer_app_pointer(1, e.clientX, e.clientY, e.button, e.shiftKey ? 1 : 0); });
    const up = (e) => { if (e.pointerId !== activePid) return; if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId); activePid = null; exp.gslicer_app_pointer(2, e.clientX, e.clientY, e.button, 0); };
    canvas.addEventListener("pointerup", up); canvas.addEventListener("pointercancel", up);
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    canvas.addEventListener("wheel", (e) => { e.preventDefault(); exp.gslicer_app_pointer(3, 0, e.deltaY, 0, 0); }, { passive: false });
    if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => exp.gslicer_app_resize()).observe(canvas);

    exp.gslicer_app_init();
    renderPluginList();
    await syncGoatPlugins();
    await refreshQueueAndFilament();
}

start().catch((err) => {
    const p = document.getElementById("wasm-status"); if (p) { p.textContent = "WASM: Error"; p.className = "pill pill-err"; }
    showToastMsg(`Failed to load WASM: ${err.message}`, true);
});

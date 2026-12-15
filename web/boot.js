import { deletePlugin, listPlugins, savePlugin, seedStarterPlugins } from "./plugin_store.js";

const dec = new TextDecoder("utf-8"), enc = new TextEncoder();
const canvas = document.getElementById("viewport-canvas");
const gl = canvas.getContext("webgl2", { antialias: true, alpha: false }) || canvas.getContext("webgl", { antialias: true, alpha: false });
if (!gl) throw new Error("WebGL is not supported by this browser.");

const MESH_VS = "attribute vec3 a_pos;attribute vec3 a_normal;uniform mat4 u_mvp;varying vec3 v_normal;void main(){v_normal=a_normal;gl_Position=u_mvp*vec4(a_pos,1.0);}";
const MESH_FS = "precision mediump float;varying vec3 v_normal;uniform vec3 u_color;uniform float u_alpha;void main(){float nl=length(v_normal);vec3 n=nl>0.0001?v_normal/nl:vec3(0.0,0.0,1.0);vec3 l1=normalize(vec3(0.45,-0.55,0.70));vec3 l2=normalize(vec3(-0.40,0.55,0.35));float s=clamp(0.26+max(dot(n,l1),0.0)*0.68+max(dot(n,l2),0.0)*0.45+max(dot(-n,l1),0.0)*0.20,0.0,1.0);gl_FragColor=vec4(u_color*s,u_alpha);}";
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

const meshProg = mkProg(MESH_VS, MESH_FS), lineProg = mkProg(LINE_VS, LINE_FS);
const mLoc = { pos: gl.getAttribLocation(meshProg, "a_pos"), norm: gl.getAttribLocation(meshProg, "a_normal"), mvp: gl.getUniformLocation(meshProg, "u_mvp"), col: gl.getUniformLocation(meshProg, "u_color"), alpha: gl.getUniformLocation(meshProg, "u_alpha") };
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
let pluginCache = [], goatPanels = [], editingPluginId = null;

function appendPyLog(line, isErr = false) {
    const el = document.getElementById("plugin-console");
    if (!el) return;
    const prefix = isErr ? "[err] " : "";
    el.textContent += `${prefix}${line}\n`;
    el.scrollTop = el.scrollHeight;
}

function toRawPluginUrl(url) {
    const m = url.trim().match(/^https?:\/\/github\.com\/([^/]+)\/([^/]+)\/blob\/(.+)$/);
    if (m) return `https://raw.githubusercontent.com/${m[1]}/${m[2]}/${m[3]}`;
    return url.trim();
}

async function installPluginFromUrl(rawUrl) {
    const url = toRawPluginUrl(rawUrl);
    if (!url) return;
    if (url.startsWith("file:") && location.protocol !== "file:") {
        showToastMsg("Browsers block file:// fetch from https:// — use 'Install .py' to pick local files", true);
        document.getElementById("plugin-file-input")?.click();
        return;
    }
    const resp = await fetch(url);
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const code = await resp.text();
    const file = url.split("/").pop() || "plugin.py";
    const id = file.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_");
    await savePlugin({ id, name: file, code, enabled: true, values: {}, builtin: false, sourceUrl: url });
    pluginCache = await listPlugins();
    renderPluginList();
    await syncGoatPlugins();
    showToastMsg(`Installed plugin ${file}`);
}

async function browsePluginRepo() {
    const listEl = document.getElementById("plugin-repo-list");
    const repoInp = document.getElementById("set-plugin-repo");
    if (!listEl || !repoInp) return;
    const repoUrl = (repoInp.value || "https://github.com/goat-coop/plugins").trim().replace(/\/+$/, "");
    try { localStorage.setItem("gslicer_plugin_repo_url", repoUrl); } catch (_) {}
    if (repoUrl.startsWith("file:") && location.protocol !== "file:") {
        listEl.classList.remove("hidden");
        listEl.innerHTML = '<div class="empty-state">Browsers block reading file:// directories from https://. Use "Install .py" above to load local scripts.</div>';
        return;
    }
    listEl.classList.remove("hidden");
    listEl.innerHTML = '<div class="empty-state">Loading repository...</div>';
    try {
        const gh = repoUrl.match(/^https?:\/\/github\.com\/([^/]+)\/([^/]+?)(?:\.git)?$/);
        let items = [];
        if (gh) {
            const apiUrl = `https://api.github.com/repos/${gh[1]}/${gh[2]}/contents/`;
            const resp = await fetch(apiUrl);
            if (!resp.ok) throw new Error(`GitHub API HTTP ${resp.status}`);
            const data = await resp.json();
            items = (Array.isArray(data) ? data : [])
                .filter((x) => x && x.type === "file" && x.name && x.name.endsWith(".py") && x.download_url)
                .map((x) => ({ name: x.name, url: x.download_url }));
        } else {
            const resp = await fetch(repoUrl);
            if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
            const text = await resp.text();
            try {
                const parsed = JSON.parse(text);
                if (Array.isArray(parsed)) {
                    items = parsed.map((x) => typeof x === "string"
                        ? { name: x.split("/").pop(), url: new URL(x, repoUrl + "/").href }
                        : { name: x.name || "plugin.py", url: x.download_url || x.url });
                }
            } catch (_) {
                if (repoUrl.endsWith(".py")) items = [{ name: repoUrl.split("/").pop(), url: repoUrl }];
            }
        }
        if (!items.length) {
            listEl.innerHTML = '<div class="empty-state">No .py plugins found at this URL.</div>';
            return;
        }
        listEl.innerHTML = "";
        for (const it of items) {
            const row = document.createElement("div");
            row.className = "plugin-row";
            const nameSpan = document.createElement("span");
            nameSpan.textContent = it.name;
            const btn = document.createElement("button");
            btn.type = "button";
            btn.className = "btn btn-sm btn-primary";
            btn.textContent = "Install";
            btn.addEventListener("click", async () => {
                try { await installPluginFromUrl(it.url); }
                catch (err) { showToastMsg(`Install failed: ${err.message}`, true); }
            });
            row.appendChild(nameSpan);
            row.appendChild(btn);
            listEl.appendChild(row);
        }
    } catch (err) {
        listEl.innerHTML = `<div class="empty-state">Repo load failed: ${err.message}</div>`;
    }
}

function openPluginEditor(plugin) {
    const wrap = document.getElementById("plugin-editor-wrap");
    const nameEl = document.getElementById("plugin-edit-name");
    const codeEl = document.getElementById("plugin-edit-code");
    if (!wrap || !nameEl || !codeEl) return;
    editingPluginId = plugin ? plugin.id : null;
    nameEl.value = plugin ? (plugin.name || `${plugin.id}.py`) : "my_plugin.py";
    codeEl.value = plugin ? plugin.code : (
        'import goat\n\n@goat.ui.action("run", label="Run")\ndef run(_vals):\n' +
        '    print("Hello from GOAT!")\n    goat.toast("Hello from GOAT!")\n\n' +
        'goat.ui.panel("my_plugin", "My Plugin", [{"id": "run", "type": "button", "label": "Run"}])\n'
    );
    wrap.classList.remove("hidden");
    codeEl.focus();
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
                btn.addEventListener("click", () => {
                    if (!mp) return;
                    const g = mp.pyimport("goat");
                    g._trigger_action(panel.plugin, c.id);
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
            g._exec_plugin(p.id, p.code);
        } catch (err) {
            const msg = `Plugin '${p.name}' error: ${err.message || err}`;
            appendPyLog(msg, true);
            showToastMsg(msg, true);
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

        const editBtn = document.createElement("button");
        editBtn.type = "button";
        editBtn.className = "btn btn-sm btn-secondary";
        editBtn.textContent = "Edit";
        editBtn.addEventListener("click", () => openPluginEditor(p));
        row.appendChild(editBtn);

        if (!p.builtin) {
            const del = document.createElement("button");
            del.type = "button";
            del.className = "btn btn-sm btn-danger";
            del.textContent = "Remove";
            del.addEventListener("click", async () => {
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

function runGoatLayerHooks(layerCount) {
    if (!mp || !layerCount || !pluginCache.some((p) => p.enabled)) return;
    try {
        const g = mp.pyimport("goat");
        g._run_layer_hooks(layerCount);
    } catch (err) {
        const msg = `Goat layer hook error: ${err.message || err}`;
        appendPyLog(msg, true);
        showToastMsg(msg, true);
    }
}

globalThis.__gslicerGoatHost = {
    loadTrianglesF32: (name, float32Arr) => {
        if (!exp) return -1;
        const nb = enc.encode(name || "script_mesh");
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
        sock.onopen = () => { if (ws === sock) exp.gslicer_app_ws_open(); };
        sock.onclose = () => { if (ws === sock) exp.gslicer_app_ws_close(); };
        sock.onmessage = (ev) => {
            if (ws !== sock) return;
            if (ev.data instanceof ArrayBuffer) withBytes(new Uint8Array(ev.data), (p, n) => exp.gslicer_app_ws_binary(p, n));
            else callStr((p, n) => exp.gslicer_app_ws_text(p, n), String(ev.data));
        };
    },
    host_ws_send_text: (p, n) => {
        if (!ws || ws.readyState !== 1) return 0;
        const txt = str(p, n);
        ws.send(txt);
        if (accountSignedIn) {
            try {
                const msg = JSON.parse(txt);
                if (msg && msg.type === "open_channel" && msg.purpose === "upload") {
                    const grams = exp.gslicer_app_last_filament_grams ? exp.gslicer_app_last_filament_grams() : 0;
                    fetch("/api/queue", {
                        method: "POST",
                        credentials: "same-origin",
                        headers: { "Content-Type": "application/json" },
                        body: JSON.stringify({
                            printer_id: msg.printer_id,
                            filename: msg.filename || "print.gx",
                            filament_grams: grams,
                            status: "printing",
                        }),
                    }).then(() => refreshQueueAndFilament()).catch(() => {});
                }
            } catch (_) {}
        }
        return 1;
    },
    host_ws_send_binary: (p, n) => { if (!ws || ws.readyState !== 1) return 0; ws.send(new Uint8Array(exp.memory.buffer, p, n).slice().buffer); return 1; },
    host_ws_buffered_amount: () => (ws ? ws.bufferedAmount >>> 0 : 0),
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
        if (showMesh && meshV > 0) drawMesh(bufs[2], meshV, [0.30, 0.65, 0.90], ghostMesh ? 0.28 : 1.0, Boolean(ghostMesh));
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
        stdout: (line) => { console.log("[mpy]", line); appendPyLog(line, false); },
        stderr: (line) => { console.error("[mpy]", line); appendPyLog(line, true); },
    });
}

function handleModelFile(file) {
    return file.arrayBuffer().then((ab) => {
        const bytes = new Uint8Array(ab);
        if (mp) {
            try {
                const g = mp.pyimport("goat");
                if (g._has_importer(file.name)) {
                    globalThis.__gslicerGoatHost._pendingFile = bytes;
                    g._run_importer(file.name);
                    return;
                }
            } catch (err) {
                showToastMsg(`Plugin loader error: ${err.message || err}`, true);
                return;
            }
        }
        withBytes(enc.encode(file.name), (np, nl) => withBytes(bytes, (bp, bl) => exp.gslicer_app_load_stl(np, nl, bp, bl)));
    });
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
                const id = f.name.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_");
                await savePlugin({ id, name: f.name, code, enabled: true, values: {}, builtin: false });
                pluginCache = await listPlugins();
                renderPluginList();
                await syncGoatPlugins();
                showToastMsg(`Installed plugin ${f.name}`);
            }
            e.target.value = "";
        } else onField(e);
    });
    document.getElementById("btn-install-plugin-url")?.addEventListener("click", async () => {
        const inp = document.getElementById("plugin-url-input");
        const url = inp?.value.trim();
        if (!url) return;
        try {
            await installPluginFromUrl(url);
            inp.value = "";
        } catch (err) {
            showToastMsg(`Install failed: ${err.message}`, true);
        }
    });
    const repoInp = document.getElementById("set-plugin-repo");
    if (repoInp) {
        try {
            const savedRepo = localStorage.getItem("gslicer_plugin_repo_url");
            if (savedRepo) repoInp.value = savedRepo;
        } catch (_) {}
        repoInp.addEventListener("change", () => browsePluginRepo());
    }
    document.getElementById("btn-refresh-repo")?.addEventListener("click", () => browsePluginRepo());
    document.getElementById("btn-new-plugin")?.addEventListener("click", () => openPluginEditor(null));
    document.getElementById("btn-close-editor")?.addEventListener("click", () => {
        document.getElementById("plugin-editor-wrap")?.classList.add("hidden");
    });
    document.getElementById("btn-clear-console")?.addEventListener("click", () => {
        const c = document.getElementById("plugin-console");
        if (c) c.textContent = "";
    });
    const saveAndRunEditor = async () => {
        const name = (document.getElementById("plugin-edit-name")?.value || "my_plugin.py").trim();
        const code = document.getElementById("plugin-edit-code")?.value || "";
        const id = editingPluginId || name.replace(/\.py$/i, "").replace(/[^a-zA-Z0-9_-]/g, "_") || "my_plugin";
        editingPluginId = id;
        const existing = pluginCache.find((p) => p.id === id);
        await savePlugin({ id, name, code, enabled: true, values: existing?.values || {}, builtin: false });
        pluginCache = await listPlugins();
        renderPluginList();
        await syncGoatPlugins();
        showToastMsg(`Saved & ran ${name}`);
    };
    document.getElementById("btn-save-run-plugin")?.addEventListener("click", saveAndRunEditor);
    document.getElementById("plugin-edit-code")?.addEventListener("keydown", (e) => {
        if (e.key === "Tab") {
            e.preventDefault();
            const ta = e.target;
            const s = ta.selectionStart, end = ta.selectionEnd;
            ta.value = ta.value.substring(0, s) + "    " + ta.value.substring(end);
            ta.selectionStart = ta.selectionEnd = s + 4;
        } else if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
            e.preventDefault();
            saveAndRunEditor();
        }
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
        const files = Array.from(e.dataTransfer?.files || []), f = files.find((x) => x.name.toLowerCase().endsWith(".stl")) || files[0];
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

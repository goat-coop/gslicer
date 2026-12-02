import { Viewport3D } from "/viewport.js";
import { GslicerWasm } from "/wasm_bridge.js";

const POLL_INTERVAL_MS = 4000;

const dom = {
    wasmStatus: document.getElementById("wasm-status"),
    wsStatus: document.getElementById("ws-status"),
    stlInput: document.getElementById("stl-input"),
    btnDemoCube: document.getElementById("btn-demo-cube"),
    btnSlice: document.getElementById("btn-slice"),
    btnDownload: document.getElementById("btn-download"),
    btnUploadPrint: document.getElementById("btn-upload-print"),
    btnUploadOnly: document.getElementById("btn-upload-only"),

    viewportWrap: document.getElementById("viewport-wrap"),
    canvas: document.getElementById("viewport-canvas"),
    dropOverlay: document.getElementById("drop-overlay"),
    hudBed: document.getElementById("hud-bed"),
    hudModel: document.getElementById("hud-model"),
    chkShowMesh: document.getElementById("chk-show-mesh"),
    btnResetCam: document.getElementById("btn-reset-cam"),
    hudLayers: document.getElementById("hud-layers"),
    hudFilament: document.getElementById("hud-filament"),
    hudTime: document.getElementById("hud-time"),
    layerSlider: document.getElementById("layer-slider"),
    layerLabel: document.getElementById("layer-label"),
    toastBar: document.getElementById("toast-bar"),

    btnToggleAdd: document.getElementById("btn-toggle-add"),
    addPrinterForm: document.getElementById("add-printer-form"),
    addModel: document.getElementById("add-model"),
    addName: document.getElementById("add-name"),
    addHost: document.getElementById("add-host"),
    addPort: document.getElementById("add-port"),
    btnCancelAdd: document.getElementById("btn-cancel-add"),
    printerList: document.getElementById("printer-list"),
    btnPollStatus: document.getElementById("btn-poll-status"),
    btnPause: document.getElementById("btn-pause"),
    btnResume: document.getElementById("btn-resume"),
    btnCancelPrint: document.getElementById("btn-cancel-print"),
    btnRemovePrinter: document.getElementById("btn-remove-printer"),

    setLayerHeight: document.getElementById("set-layer-height"),
    setFirstLayer: document.getElementById("set-first-layer"),
    setPerimeters: document.getElementById("set-perimeters"),
    setInfill: document.getElementById("set-infill"),
    setPrintSpeed: document.getElementById("set-print-speed"),
    setTravelSpeed: document.getElementById("set-travel-speed"),
    setHotendTemp: document.getElementById("set-hotend-temp"),
    setBedTemp: document.getElementById("set-bed-temp"),
};

const state = {
    wasm: null,
    viewport: null,
    models: [],
    activeProfile: null,
    activeProfileKey: "",
    meshLoaded: false,
    meshName: "model",
    slicedLayers: 0,
    slicedSettings: null,
    lastPackage: null,
    slicing: false,

    ws: null,
    wsConnected: false,
    reconnectTimer: null,
    pollTimer: null,
    printers: [],
    selectedPrinterId: null,

    nextChannelId: 1,
    channels: new Map(),
    busyPrinters: new Set(),
    toastTimer: null,
};

function showToast(message, isError = false, durationMs = 3500) {
    if (state.toastTimer) {
        clearTimeout(state.toastTimer);
        state.toastTimer = null;
    }
    dom.toastBar.textContent = message;
    dom.toastBar.classList.toggle("toast-error", isError);
    dom.toastBar.classList.remove("hidden");
    if (durationMs > 0) {
        state.toastTimer = setTimeout(() => {
            dom.toastBar.classList.add("hidden");
            state.toastTimer = null;
        }, durationMs);
    }
}

function setPill(el, text, cls) {
    el.textContent = text;
    el.className = `pill ${cls}`;
}

function formatDuration(totalSec) {
    const sec = Math.max(0, Math.round(Number(totalSec) || 0));
    const h = Math.floor(sec / 3600);
    const m = Math.floor((sec % 3600) / 60);
    const s = sec % 60;
    if (h > 0) return `${h}h ${m}m`;
    if (m > 0) return `${m}m ${s}s`;
    return `${s}s`;
}

function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
    if (n >= 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${n} B`;
}

function escapeHtml(text) {
    return String(text ?? "")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

function getSliceSettings() {
    return {
        layer_height: Math.max(0.05, Number(dom.setLayerHeight.value) || 0.2),
        first_layer_height: Math.max(0.05, Number(dom.setFirstLayer.value) || 0.2),
        perimeters: Math.max(1, Math.round(Number(dom.setPerimeters.value) || 2)),
        infill_percent: Math.min(100, Math.max(0, Math.round(Number(dom.setInfill.value) || 20))),
        print_speed: Math.max(5, Number(dom.setPrintSpeed.value) || 50),
        travel_speed: Math.max(10, Number(dom.setTravelSpeed.value) || 120),
        extrusion_width: 0.42,
        retract_length: 0.8,
        retract_speed: 35.0,
    };
}

function getMeshOpts(extra = {}) {
    const prof = state.activeProfile;
    return {
        bed_width: prof ? prof.bed_width : 150,
        bed_depth: prof ? prof.bed_depth : 150,
        center_origin: prof ? prof.origin_mode === "center" : false,
        ...extra,
    };
}

function getSelectedPrinter() {
    if (!state.selectedPrinterId) return null;
    return state.printers.find((p) => p.id === state.selectedPrinterId) || null;
}

function syncControls() {
    const wasmReady = Boolean(state.wasm);
    const printer = getSelectedPrinter();
    const hasNetworkFlashForge =
        Boolean(printer) &&
        printer.driver_id === "flashforge" &&
        Boolean(printer.host) &&
        Number(printer.port) > 0;
    const isBusy = printer ? state.busyPrinters.has(printer.id) : false;
    const isPrinting = printer?.phase?.state === "printing";
    const isUploading = printer?.phase?.state === "uploading";
    const needsClear = printer?.phase?.state === "done_needs_clear";
    const hasError = printer?.phase?.state === "error";

    dom.btnDemoCube.disabled = !wasmReady || state.slicing;
    dom.btnSlice.disabled = !wasmReady || !state.meshLoaded || state.slicing;
    dom.btnDownload.disabled = !wasmReady || state.slicedLayers === 0 || state.slicing;

    const canUpload =
        wasmReady &&
        state.slicedLayers > 0 &&
        !state.slicing &&
        state.wsConnected &&
        hasNetworkFlashForge &&
        !isBusy &&
        !isUploading &&
        !isPrinting &&
        !needsClear &&
        !hasError;

    dom.btnUploadPrint.disabled = !canUpload;
    dom.btnUploadOnly.disabled = !canUpload;

    const canControl = state.wsConnected && hasNetworkFlashForge && !isBusy;
    dom.btnPollStatus.disabled = !canControl;
    dom.btnPause.disabled = !canControl;
    dom.btnResume.disabled = !canControl;
    dom.btnCancelPrint.disabled = !canControl;
    dom.btnRemovePrinter.disabled = !state.wsConnected || !printer || isBusy;
}

function applyProfile(profile) {
    if (!profile) return;
    state.activeProfile = profile;
    const origin = profile.origin_mode === "center" ? "center" : "corner";
    const originLabel = origin === "center" ? "Center" : "Corner";
    dom.hudBed.textContent = `Bed: ${profile.bed_width} × ${profile.bed_depth} × ${profile.bed_height} mm · ${originLabel}`;

    if (state.viewport) {
        state.viewport.setBed(profile.bed_width, profile.bed_depth, profile.bed_height, origin);
    }

    if (state.wasm && state.meshLoaded) {
        try {
            const { meshFloats } = state.wasm.recenterMesh(getMeshOpts());
            state.viewport.setMeshFloats(meshFloats);
        } catch (err) {
            showToast(`Recenter failed: ${err.message}`, true);
        }
    }
}

function syncActiveProfileFromPrinter(printer) {
    if (!state.wasm) return;
    let targetModel = printer?.model || "";
    const key = printer
        ? `${printer.id}|${printer.model}|${printer.driver_id}|${printer.host}|${printer.port}`
        : "default";

    if (key === state.activeProfileKey && state.activeProfile) {
        return;
    }

    const findFallbackModel = () => {
        if (printer?.driver_id) {
            const byDriver = state.models.find((m) => m.driver_id === printer.driver_id);
            if (byDriver) return byDriver.model_id;
        }
        const adv3 = state.models.find((m) => m.model_id === "flashforge-adventurer-3-lite");
        return adv3 ? adv3.model_id : state.models[0]?.model_id || "reprap-generic";
    };

    if (!targetModel || !state.models.some((m) => m.model_id === targetModel)) {
        targetModel = findFallbackModel();
    }

    try {
        const profile = state.wasm.createProfile({
            model_id: targetModel,
            id: printer?.id || "local",
            name: printer?.name || "",
            host: printer?.host || "",
            port: printer?.port || 0,
        });
        state.activeProfileKey = key;
        applyProfile(profile);
    } catch (err) {
        showToast(`Profile error: ${err.message}`, true);
    }
}

function clearSlicePreview() {
    state.slicedLayers = 0;
    state.slicedSettings = null;
    state.lastPackage = null;
    state.viewport?.setToolpathFloats(null);
    dom.layerSlider.min = "1";
    dom.layerSlider.max = "1";
    dom.layerSlider.value = "1";
    dom.layerSlider.disabled = true;
    dom.layerLabel.textContent = "— / —";
    dom.hudLayers.textContent = "Layers: —";
    dom.hudFilament.textContent = "Filament: —";
    dom.hudTime.textContent = "Est. Time: —";
    syncControls();
}

function updateMeshHud(stats) {
    state.meshLoaded = true;
    state.meshName = stats.name || "model";
    const sizeX = (stats.bounds.max[0] - stats.bounds.min[0]).toFixed(1);
    const sizeY = (stats.bounds.max[1] - stats.bounds.min[1]).toFixed(1);
    const sizeZ = (stats.bounds.max[2] - stats.bounds.min[2]).toFixed(1);
    dom.hudModel.textContent = `${state.meshName} · ${stats.triangle_count.toLocaleString()} tris · ${sizeX}×${sizeY}×${sizeZ} mm`;
    dom.hudModel.classList.remove("muted");
}

async function handleStlFile(file) {
    if (!state.wasm || !file) return;
    try {
        const buf = await file.arrayBuffer();
        const { stats, meshFloats } = state.wasm.loadStl(
            new Uint8Array(buf),
            getMeshOpts({ name: file.name })
        );
        state.viewport.setMeshFloats(meshFloats);
        updateMeshHud(stats);
        clearSlicePreview();
    } catch (err) {
        showToast(`Failed to load STL: ${err.message}`, true);
    }
}

function handleDemoCube() {
    if (!state.wasm) return;
    try {
        const { stats, meshFloats } = state.wasm.loadDemoCube(
            getMeshOpts({ name: "demo_cube", size: 20.0 })
        );
        state.viewport.setMeshFloats(meshFloats);
        updateMeshHud(stats);
        clearSlicePreview();
    } catch (err) {
        showToast(`Failed to build demo cube: ${err.message}`, true);
    }
}

function buildPackagingProfile() {
    const base = state.activeProfile
        ? { ...state.activeProfile }
        : state.wasm.createProfile({ model_id: "flashforge-adventurer-3-lite" });
    const hotend = Number(dom.setHotendTemp.value);
    const bed = Number(dom.setBedTemp.value);
    if (Number.isFinite(hotend)) base.hotend_temp = Math.round(hotend);
    if (Number.isFinite(bed)) base.bed_temp = Math.round(bed);
    return base;
}

async function handleSlice() {
    if (!state.wasm || !state.meshLoaded || state.slicing) return;
    state.slicing = true;
    syncControls();
    const prevLabel = dom.btnSlice.textContent;

    try {
        const settings = getSliceSettings();
        const begin = state.wasm.sliceBegin(settings);
        const total = Math.max(1, begin.total_layers || 0);

        while (true) {
            const step = state.wasm.sliceStep(16);
            dom.btnSlice.textContent = `Slicing ${step.completed_layers}/${total}`;
            if (step.finished) break;
            await new Promise((r) => setTimeout(r, 0));
        }

        const tp = state.wasm.getToolpath(-1);
        state.viewport.setToolpathFloats(tp.floats);
        state.slicedLayers = tp.layer_count;
        state.slicedSettings = settings;

        if (tp.layer_count > 0) {
            dom.layerSlider.min = "1";
            dom.layerSlider.max = String(tp.layer_count);
            dom.layerSlider.value = String(tp.layer_count);
            dom.layerSlider.disabled = false;
            dom.layerLabel.textContent = `${tp.layer_count} / ${tp.layer_count}`;
        }

        const pkg = state.wasm.packageJob(buildPackagingProfile(), settings, state.meshName);
        state.lastPackage = pkg;

        dom.hudLayers.textContent = `Layers: ${pkg.layers}`;
        dom.hudFilament.textContent = `Filament: ${pkg.filament_mm.toFixed(1)} mm`;
        dom.hudTime.textContent = `Est. Time: ${formatDuration(pkg.print_time_sec)}`;
    } catch (err) {
        showToast(`Slicing error: ${err.message}`, true);
    } finally {
        state.slicing = false;
        dom.btnSlice.textContent = prevLabel;
        syncControls();
    }
}

function handleLayerScrub() {
    if (!state.wasm || state.slicedLayers === 0) return;
    const layerNum = Math.max(1, Math.min(state.slicedLayers, Number(dom.layerSlider.value) || 1));
    try {
        const tp = state.wasm.getToolpath(layerNum - 1);
        state.viewport.setToolpathFloats(tp.floats);
        dom.layerLabel.textContent = `${layerNum} / ${state.slicedLayers}`;
    } catch (err) {
        showToast(`Toolpath error: ${err.message}`, true);
    }
}

function ensureFreshPackage() {
    if (!state.wasm || state.slicedLayers === 0) {
        throw new Error("Slice the model first");
    }
    const settings = state.slicedSettings || getSliceSettings();
    const pkg = state.wasm.packageJob(buildPackagingProfile(), settings, state.meshName);
    state.lastPackage = pkg;
    return pkg;
}

function handleDownload() {
    try {
        const pkg = ensureFreshPackage();
        const blob = new Blob([pkg.bytes], { type: "application/octet-stream" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = pkg.filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
    } catch (err) {
        showToast(`Download error: ${err.message}`, true);
    }
}

// --- WebSocket & Multiplexed Binary Channels ---

function sendJson(obj) {
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
        throw new Error("Proxy WebSocket is not connected");
    }
    state.ws.send(JSON.stringify(obj));
}

function sendChannelBytes(channelId, bytes) {
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) {
        throw new Error("Proxy WebSocket disconnected");
    }
    const frame = new Uint8Array(2 + bytes.byteLength);
    frame[0] = (channelId >>> 8) & 0xff;
    frame[1] = channelId & 0xff;
    frame.set(bytes, 2);
    state.ws.send(frame.buffer);
}

function allocChannelId() {
    for (let i = 0; i < 65535; i++) {
        const cid = state.nextChannelId;
        state.nextChannelId = state.nextChannelId >= 65535 ? 1 : state.nextChannelId + 1;
        if (!state.channels.has(cid)) {
            return cid;
        }
    }
    throw new Error("Exhausted WebSocket channel IDs");
}

function openProxyChannel(printerId, purpose, filename = "", totalBytes = 0) {
    const channelId = allocChannelId();
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
            const ch = state.channels.get(channelId);
            if (ch && ch.openReject) {
                state.channels.delete(channelId);
                reject(new Error("Timed out opening printer channel"));
            }
        }, 10000);

        state.channels.set(channelId, {
            printerId,
            rxQueue: [],
            openResolve: () => {
                clearTimeout(timer);
                resolve(channelId);
            },
            openReject: (err) => {
                clearTimeout(timer);
                reject(err);
            },
            inputResolve: null,
            inputReject: null,
        });

        try {
            sendJson({
                type: "open_channel",
                channel_id: channelId,
                printer_id: printerId,
                purpose,
                filename,
                total_bytes: totalBytes,
            });
        } catch (err) {
            clearTimeout(timer);
            state.channels.delete(channelId);
            reject(err);
        }
    });
}

function waitForChannelInput(channelId, timeoutMs = 20000) {
    const ch = state.channels.get(channelId);
    if (!ch) {
        return Promise.reject(new Error("Printer channel closed"));
    }
    if (ch.rxQueue.length > 0) {
        return Promise.resolve(ch.rxQueue.shift());
    }
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
            if (ch.inputReject) {
                ch.inputResolve = null;
                ch.inputReject = null;
                reject(new Error("Timed out waiting for printer response"));
            }
        }, timeoutMs);

        ch.inputResolve = (bytes) => {
            clearTimeout(timer);
            ch.inputResolve = null;
            ch.inputReject = null;
            resolve(bytes);
        };
        ch.inputReject = (err) => {
            clearTimeout(timer);
            ch.inputResolve = null;
            ch.inputReject = null;
            reject(err);
        };
    });
}

function closeProxyChannel(channelId) {
    const ch = state.channels.get(channelId);
    if (!ch) return;
    state.channels.delete(channelId);
    if (state.ws && state.ws.readyState === WebSocket.OPEN) {
        try {
            sendJson({ type: "close_channel", channel_id: channelId });
        } catch (_ignored) {}
    }
}

function rejectAllChannels(reason) {
    for (const ch of state.channels.values()) {
        if (ch.openReject) ch.openReject(new Error(reason));
        if (ch.inputReject) ch.inputReject(new Error(reason));
    }
    state.channels.clear();
}

function reportStatusToProxy(printerId, s, extra = {}) {
    if (!state.ws || state.ws.readyState !== WebSocket.OPEN) return;
    sendJson({
        type: "report_status",
        printer_id: printerId,
        machine_status: s?.machine_status || "",
        current_file: s?.current_file || "",
        nozzle_temp: s?.nozzle_temp || 0,
        nozzle_target: s?.nozzle_target || 0,
        bed_temp: s?.bed_temp || 0,
        bed_target: s?.bed_target || 0,
        progress_bytes: s?.progress_bytes || 0,
        total_bytes: s?.total_bytes || 0,
        ...extra,
    });
}

async function runPrinterSession(printer, op, options = {}) {
    if (!state.wasm || !state.wsConnected) {
        throw new Error("WASM or proxy WebSocket unavailable");
    }
    if (state.busyPrinters.has(printer.id)) {
        throw new Error(`Printer '${printer.name}' is busy with another command`);
    }

    state.busyPrinters.add(printer.id);
    syncControls();

    const purpose = op === "upload_last_package" ? "upload" : "control";
    let channelId = null;
    let sessionHandle = null;

    try {
        channelId = await openProxyChannel(
            printer.id,
            purpose,
            options.filename || "",
            options.totalBytes || 0
        );

        sessionHandle = state.wasm.sessionCreate({
            driver_id: printer.driver_id,
            op,
            filename: options.filename || "",
            start_after: Boolean(options.startAfter),
        });

        let sendCounter = 0;
        while (true) {
            const action = state.wasm.sessionPoll(sessionHandle);
            if (action.type === "send_bytes") {
                sendChannelBytes(channelId, action.bytes);
                sendCounter += 1;
                if (state.ws.bufferedAmount > 262144 || sendCounter % 8 === 0) {
                    await new Promise((r) => setTimeout(r, 0));
                }
            } else if (action.type === "need_input") {
                const timeoutMs = purpose === "upload" ? 30000 : 12000;
                const chunk = await waitForChannelInput(channelId, timeoutMs);
                state.wasm.sessionFeed(sessionHandle, chunk);
            } else if (action.type === "progress") {
                // Proxy also tracks upload byte frames; nothing extra needed unless local hook provided.
            } else if (action.type === "status") {
                reportStatusToProxy(printer.id, action.status);
            } else if (action.type === "info") {
                showToast(`${printer.name}: ${action.info?.machine_type || "Connected"}`);
            } else if (action.type === "files") {
                showToast(`${printer.name}: ${action.files?.length || 0} files on storage`);
            } else if (action.type === "done") {
                return action;
            } else if (action.type === "error") {
                if (!options.silentErrorReport) {
                    reportStatusToProxy(printer.id, null, { error: action.message });
                }
                throw new Error(action.message || "Driver session error");
            }
        }
    } catch (err) {
        if (!options.silentErrorReport && state.wsConnected) {
            try {
                reportStatusToProxy(printer.id, null, { error: err.message });
            } catch (_ignored) {}
        }
        throw err;
    } finally {
        if (sessionHandle !== null) {
            state.wasm.sessionClose(sessionHandle);
        }
        if (channelId !== null) {
            closeProxyChannel(channelId);
        }
        state.busyPrinters.delete(printer.id);
        syncControls();
    }
}

async function handleUpload(startAfter) {
    const printer = getSelectedPrinter();
    if (!printer) {
        showToast("Select a printer first", true);
        return;
    }
    try {
        const pkg = ensureFreshPackage();
        const done = await runPrinterSession(printer, "upload_last_package", {
            filename: pkg.filename,
            totalBytes: pkg.bytes.byteLength,
            startAfter,
        });
        showToast(done?.message || `Uploaded ${pkg.filename}`);
        if (startAfter) {
            // Poll shortly after starting print so shared status reflects Printing immediately.
            setTimeout(() => {
                const current = getSelectedPrinter();
                if (current && current.id === printer.id && !state.busyPrinters.has(current.id)) {
                    runPrinterSession(current, "fetch_status", { silentErrorReport: true }).catch(() => {});
                }
            }, 600);
        }
    } catch (err) {
        showToast(`Upload failed: ${err.message}`, true);
    }
}

async function handleControlOp(op, label) {
    const printer = getSelectedPrinter();
    if (!printer) return;
    try {
        const done = await runPrinterSession(printer, op);
        if (op !== "fetch_status") {
            showToast(done?.message || `${label} sent`);
            await runPrinterSession(printer, "fetch_status", { silentErrorReport: true }).catch(() => {});
        }
    } catch (err) {
        showToast(`${label} failed: ${err.message}`, true);
    }
}

function handleWsMessage(event) {
    if (event.data instanceof ArrayBuffer) {
        const view = new Uint8Array(event.data);
        if (view.byteLength < 2) return;
        const cid = (view[0] << 8) | view[1];
        const payload = view.slice(2);
        const ch = state.channels.get(cid);
        if (!ch) return;
        if (ch.inputResolve) {
            ch.inputResolve(payload);
        } else {
            ch.rxQueue.push(payload);
        }
        return;
    }

    let msg;
    try {
        msg = JSON.parse(event.data);
    } catch (_err) {
        return;
    }

    switch (msg.type) {
        case "printers_snapshot": {
            state.printers = Array.isArray(msg.printers) ? msg.printers : [];
            if (!state.printers.some((p) => p.id === state.selectedPrinterId)) {
                state.selectedPrinterId = state.printers[0]?.id || null;
            }
            syncActiveProfileFromPrinter(getSelectedPrinter());
            renderPrinters();
            syncControls();
            break;
        }
        case "printer_status": {
            if (!msg.printer) break;
            const idx = state.printers.findIndex((p) => p.id === msg.printer.id);
            if (idx >= 0) {
                state.printers[idx] = msg.printer;
            } else {
                state.printers.push(msg.printer);
            }
            if (!state.selectedPrinterId) {
                state.selectedPrinterId = msg.printer.id;
            }
            if (msg.printer.id === state.selectedPrinterId) {
                syncActiveProfileFromPrinter(msg.printer);
            }
            renderPrinters();
            syncControls();
            break;
        }
        case "channel_opened": {
            const ch = state.channels.get(msg.channel_id);
            if (ch && ch.openResolve) {
                ch.openResolve();
                ch.openResolve = null;
                ch.openReject = null;
            }
            break;
        }
        case "channel_closed": {
            const ch = state.channels.get(msg.channel_id);
            if (ch) {
                const reason = msg.reason || "Channel closed";
                if (ch.openReject) ch.openReject(new Error(reason));
                if (ch.inputReject) ch.inputReject(new Error(reason));
                state.channels.delete(msg.channel_id);
            }
            break;
        }
        case "channel_error": {
            const ch = state.channels.get(msg.channel_id);
            if (ch) {
                const err = new Error(msg.message || "Channel error");
                if (ch.openReject) ch.openReject(err);
                if (ch.inputReject) ch.inputReject(err);
                state.channels.delete(msg.channel_id);
            } else if (msg.message) {
                showToast(msg.message, true);
            }
            break;
        }
        case "error": {
            if (msg.message) {
                showToast(msg.message, true);
            }
            break;
        }
    }
}

function connectWebSocket() {
    if (state.reconnectTimer) {
        clearTimeout(state.reconnectTimer);
        state.reconnectTimer = null;
    }

    const proto = location.protocol === "https:" ? "wss" : "ws";
    const url = `${proto}://${location.host}/ws`;
    setPill(dom.wsStatus, "Proxy: Connecting", "pill-warn");

    const ws = new WebSocket(url);
    ws.binaryType = "arraybuffer";
    state.ws = ws;

    ws.onopen = () => {
        state.wsConnected = true;
        setPill(dom.wsStatus, "Proxy: Connected", "pill-ok");
        sendJson({ type: "list_printers" });
        syncControls();
    };

    ws.onmessage = handleWsMessage;

    ws.onclose = () => {
        if (state.ws !== ws) return;
        state.wsConnected = false;
        setPill(dom.wsStatus, "Proxy: Offline", "pill-err");
        rejectAllChannels("WebSocket disconnected");
        syncControls();
        state.reconnectTimer = setTimeout(connectWebSocket, 2500);
    };

    ws.onerror = () => {
        // onclose handles state transition and reconnect
    };
}

function startBackgroundPolling() {
    if (state.pollTimer) clearInterval(state.pollTimer);
    state.pollTimer = setInterval(() => {
        if (!state.wasm || !state.wsConnected) return;
        const printer = getSelectedPrinter();
        if (!printer) return;
        if (printer.driver_id !== "flashforge" || !printer.host || !printer.port) return;
        if (state.busyPrinters.has(printer.id)) return;
        const phaseState = printer.phase?.state;
        if (phaseState === "uploading" || phaseState === "error") return;

        runPrinterSession(printer, "fetch_status", { silentErrorReport: true }).catch(() => {
            // Gentle background poll avoids overwriting UI with transient timeouts.
        });
    }, POLL_INTERVAL_MS);
}

// --- Printer List Rendering ---

function renderPrinters() {
    if (state.printers.length === 0) {
        dom.printerList.innerHTML =
            '<div class="empty-state">No printers registered. Click <strong>+ Add</strong> to register one.</div>';
        return;
    }

    const html = state.printers
        .map((p) => {
            const selected = p.id === state.selectedPrinterId ? " selected" : "";
            const phase = p.phase || { state: "ready" };
            const endpoint = p.host && p.port ? `${p.host}:${p.port}` : "local / no TCP";
            const temps = `Nozzle: ${p.nozzle_temp}/${p.nozzle_target}°C · Bed: ${p.bed_temp}/${p.bed_target}°C`;

            let badgeClass = "badge-ready";
            let badgeText = "READY";
            let bodyHtml = "";

            if (phase.state === "uploading") {
                badgeClass = "badge-uploading";
                badgeText = `UPLOADING ${phase.percent ?? 0}%`;
                bodyHtml = `
                    <div class="progress-track">
                        <div class="progress-fill uploading" style="width:${phase.percent ?? 0}%"></div>
                    </div>
                    <div class="printer-detail">
                        <span>${escapeHtml(phase.filename || p.active_file || "job")}</span>
                        <span>${formatBytes(phase.bytes_sent)} / ${formatBytes(phase.total_bytes)}</span>
                    </div>
                `;
            } else if (phase.state === "printing") {
                badgeClass = "badge-printing";
                badgeText = `PRINTING ${phase.percent ?? 0}%`;
                bodyHtml = `
                    <div class="progress-track">
                        <div class="progress-fill printing" style="width:${phase.percent ?? 0}%"></div>
                    </div>
                    <div class="printer-detail">
                        <span>${escapeHtml(phase.filename || p.active_file || "printing")}</span>
                        <span>${temps}</span>
                    </div>
                `;
            } else if (phase.state === "done_needs_clear") {
                badgeClass = "badge-done";
                badgeText = "DONE — CLEAR BED";
                bodyHtml = `
                    <div class="printer-detail">
                        <span>Finished: ${escapeHtml(phase.filename || p.active_file || "print")}</span>
                        <span>${temps}</span>
                    </div>
                    <button class="btn btn-clear-bed" type="button" data-action="clear-bed" data-id="${escapeHtml(p.id)}">Clear Bed</button>
                `;
            } else if (phase.state === "error") {
                badgeClass = "badge-error";
                badgeText = "ERROR";
                bodyHtml = `
                    <div class="printer-error-msg">${escapeHtml(phase.message || "Printer error")}</div>
                    <button class="btn btn-clear-err" type="button" data-action="clear-error" data-id="${escapeHtml(p.id)}">Clear Error</button>
                `;
            } else if (p.nozzle_temp > 0 || p.bed_temp > 0 || p.nozzle_target > 0 || p.bed_target > 0) {
                bodyHtml = `<div class="printer-detail"><span>${temps}</span></div>`;
            }

            return `
                <div class="printer-card${selected}" data-printer-id="${escapeHtml(p.id)}">
                    <div class="printer-card-top">
                        <div>
                            <div class="printer-name">${escapeHtml(p.name)}</div>
                            <div class="printer-meta">${escapeHtml(p.model)} · ${escapeHtml(endpoint)}</div>
                        </div>
                        <span class="status-badge ${badgeClass}">${badgeText}</span>
                    </div>
                    ${bodyHtml}
                </div>
            `;
        })
        .join("");

    dom.printerList.innerHTML = html;
}

function populateModelsDropdown() {
    dom.addModel.innerHTML = state.models
        .map(
            (m) =>
                `<option value="${escapeHtml(m.model_id)}">${escapeHtml(m.manufacturer)} — ${escapeHtml(m.display_name)}</option>`
        )
        .join("");

    const defaultModel =
        state.models.find((m) => m.model_id === "flashforge-adventurer-3-lite") || state.models[0];
    if (defaultModel) {
        dom.addModel.value = defaultModel.model_id;
        dom.addPort.value = String(defaultModel.default_port ?? 0);
    }
}

function bindEvents() {
    dom.stlInput.addEventListener("change", async (e) => {
        const file = e.target.files?.[0];
        if (file) {
            await handleStlFile(file);
        }
        dom.stlInput.value = "";
    });

    dom.btnDemoCube.addEventListener("click", handleDemoCube);
    dom.btnSlice.addEventListener("click", handleSlice);
    dom.btnDownload.addEventListener("click", handleDownload);
    dom.btnUploadPrint.addEventListener("click", () => handleUpload(true));
    dom.btnUploadOnly.addEventListener("click", () => handleUpload(false));

    dom.chkShowMesh.addEventListener("change", () => {
        state.viewport?.setShowMesh(dom.chkShowMesh.checked);
    });
    dom.btnResetCam.addEventListener("click", () => {
        state.viewport?.resetCamera();
    });
    dom.layerSlider.addEventListener("input", handleLayerScrub);

    // Drag & drop STL onto viewport
    let dragDepth = 0;
    dom.viewportWrap.addEventListener("dragenter", (e) => {
        e.preventDefault();
        dragDepth += 1;
        dom.dropOverlay.classList.remove("hidden");
    });
    dom.viewportWrap.addEventListener("dragover", (e) => {
        e.preventDefault();
    });
    dom.viewportWrap.addEventListener("dragleave", (e) => {
        e.preventDefault();
        dragDepth = Math.max(0, dragDepth - 1);
        if (dragDepth === 0) {
            dom.dropOverlay.classList.add("hidden");
        }
    });
    dom.viewportWrap.addEventListener("drop", async (e) => {
        e.preventDefault();
        dragDepth = 0;
        dom.dropOverlay.classList.add("hidden");
        const files = Array.from(e.dataTransfer?.files || []);
        const stl = files.find((f) => f.name.toLowerCase().endsWith(".stl")) || files[0];
        if (stl) {
            await handleStlFile(stl);
        }
    });

    // Add Printer form
    dom.btnToggleAdd.addEventListener("click", () => {
        dom.addPrinterForm.classList.toggle("hidden");
    });
    dom.btnCancelAdd.addEventListener("click", () => {
        dom.addPrinterForm.classList.add("hidden");
    });
    dom.addModel.addEventListener("change", () => {
        const model = state.models.find((m) => m.model_id === dom.addModel.value);
        if (model) {
            dom.addPort.value = String(model.default_port ?? 0);
        }
    });
    dom.addPrinterForm.addEventListener("submit", (e) => {
        e.preventDefault();
        if (!state.wsConnected) {
            showToast("Cannot register printer while proxy is offline", true);
            return;
        }
        const model = state.models.find((m) => m.model_id === dom.addModel.value);
        const name = dom.addName.value.trim();
        const host = dom.addHost.value.trim();
        const port = Math.max(0, Math.min(65535, Number(dom.addPort.value) || 0));
        if (!model || !name) return;

        const slug = name
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, "-")
            .replace(/^-|-$/g, "") || "printer";
        const id = `${slug}-${Date.now().toString(36).slice(-4)}`;

        sendJson({
            type: "register_printer",
            printer: {
                id,
                name,
                model: model.model_id,
                driver_id: model.driver_id,
                host,
                port,
            },
        });
        state.selectedPrinterId = id;
        dom.addName.value = "";
        dom.addHost.value = "";
        dom.addPrinterForm.classList.add("hidden");
    });

    // Printer list selection & Clear Bed / Clear Error buttons
    dom.printerList.addEventListener("click", (e) => {
        const btn = e.target.closest("button[data-action]");
        if (btn) {
            e.stopPropagation();
            const action = btn.dataset.action;
            const id = btn.dataset.id;
            if (!state.wsConnected || !id) {
                showToast("Proxy WebSocket is not connected", true);
                return;
            }
            if (action === "clear-bed") {
                sendJson({ type: "clear_bed", printer_id: id });
            } else if (action === "clear-error") {
                sendJson({ type: "clear_error", printer_id: id });
            }
            return;
        }

        const card = e.target.closest(".printer-card[data-printer-id]");
        if (card) {
            state.selectedPrinterId = card.dataset.printerId;
            syncActiveProfileFromPrinter(getSelectedPrinter());
            renderPrinters();
            syncControls();
        }
    });

    dom.btnPollStatus.addEventListener("click", () => handleControlOp("fetch_status", "Poll Status"));
    dom.btnPause.addEventListener("click", () => handleControlOp("pause", "Pause"));
    dom.btnResume.addEventListener("click", () => handleControlOp("resume", "Resume"));
    dom.btnCancelPrint.addEventListener("click", () => handleControlOp("cancel", "Cancel"));
    dom.btnRemovePrinter.addEventListener("click", () => {
        const printer = getSelectedPrinter();
        if (!printer || !state.wsConnected) return;
        sendJson({ type: "remove_printer", printer_id: printer.id });
    });
}

async function init() {
    try {
        state.viewport = new Viewport3D(dom.canvas);
    } catch (err) {
        showToast(err.message, true, 0);
    }

    bindEvents();
    connectWebSocket();

    try {
        state.wasm = await GslicerWasm.load("/gslicer.wasm");
        setPill(dom.wasmStatus, "WASM: Ready", "pill-ok");
        state.models = state.wasm.listModels();
        populateModelsDropdown();
        syncActiveProfileFromPrinter(null);
        startBackgroundPolling();
    } catch (err) {
        setPill(dom.wasmStatus, "WASM: Error", "pill-err");
        showToast(`Failed to load WASM: ${err.message}`, true, 0);
    }

    syncControls();
}

init();

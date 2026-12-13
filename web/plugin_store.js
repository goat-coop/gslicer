const DB_NAME = "gslicer_goat_v1";
const STORE_NAME = "plugins";
const FALLBACK_KEY = "gslicer_goat_plugins_v1";

export const STARTER_PLUGINS = [
    { id: "painted_fur", name: "Painted Fur", file: "painted_fur.py", enabled: false },
    { id: "doll_hair", name: "Doll Hair Painter", file: "doll_hair.py", enabled: false },
    { id: "meshy_ai", name: "Meshy AI & .OBJ Loader", file: "meshy_ai.py", enabled: false },
    { id: "multi_filament", name: "Multi-Filament Controller", file: "multi_filament.py", enabled: false },
    { id: "parametric_cad", name: "Parametric CAD", file: "parametric_cad.py", enabled: false },
    { id: "fuzzy_waves", name: "Fuzzy Waves", file: "fuzzy_waves.py", enabled: false },
    { id: "cmyk_gradient", name: "CMYK Z-Gradient", file: "cmyk_gradient.py", enabled: false },
    { id: "stl_loader", name: "Python STL Loader", file: "stl_loader.py", enabled: false },
];

function openDb() {
    if (typeof indexedDB === "undefined") return Promise.resolve(null);
    return new Promise((resolve) => {
        try {
            const req = indexedDB.open(DB_NAME, 1);
            req.onupgradeneeded = () => {
                const db = req.result;
                if (!db.objectStoreNames.contains(STORE_NAME)) {
                    db.createObjectStore(STORE_NAME, { keyPath: "id" });
                }
            };
            req.onsuccess = () => resolve(req.result);
            req.onerror = () => resolve(null);
        } catch (_) {
            resolve(null);
        }
    });
}

function readFallback() {
    try {
        const raw = localStorage.getItem(FALLBACK_KEY);
        return raw ? JSON.parse(raw) : [];
    } catch (_) {
        return [];
    }
}

function writeFallback(items) {
    try {
        localStorage.setItem(FALLBACK_KEY, JSON.stringify(items));
    } catch (_) {}
}

export async function listPlugins() {
    const db = await openDb();
    if (!db) return readFallback();
    return new Promise((resolve) => {
        const tx = db.transaction(STORE_NAME, "readonly");
        const req = tx.objectStore(STORE_NAME).getAll();
        req.onsuccess = () => resolve(req.result || []);
        req.onerror = () => resolve(readFallback());
    });
}

export async function savePlugin(plugin) {
    const record = {
        id: plugin.id,
        name: plugin.name || plugin.id,
        code: plugin.code || "",
        enabled: Boolean(plugin.enabled),
        values: plugin.values || {},
        builtin: Boolean(plugin.builtin),
        sourceUrl: plugin.sourceUrl || "",
    };
    const db = await openDb();
    if (!db) {
        const list = readFallback().filter((p) => p.id !== record.id);
        list.push(record);
        writeFallback(list);
        return record;
    }
    return new Promise((resolve) => {
        const tx = db.transaction(STORE_NAME, "readwrite");
        tx.objectStore(STORE_NAME).put(record);
        tx.oncomplete = () => resolve(record);
        tx.onerror = () => resolve(record);
    });
}

export async function deletePlugin(id) {
    const db = await openDb();
    if (!db) {
        writeFallback(readFallback().filter((p) => p.id !== id));
        return;
    }
    return new Promise((resolve) => {
        const tx = db.transaction(STORE_NAME, "readwrite");
        tx.objectStore(STORE_NAME).delete(id);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
    });
}

export async function seedStarterPlugins(assetBase) {
    const existing = await listPlugins();
    const byId = new Map(existing.map((p) => [p.id, p]));
    let changed = false;
    for (const meta of STARTER_PLUGINS) {
        if (byId.has(meta.id)) continue;
        try {
            const resp = await fetch(`${assetBase}/plugins/${meta.file}`);
            if (!resp.ok) continue;
            const code = await resp.text();
            await savePlugin({
                id: meta.id,
                name: meta.name,
                code,
                enabled: meta.enabled,
                values: {},
                builtin: true,
            });
            changed = true;
        } catch (_) {}
    }
    return changed ? listPlugins() : existing;
}

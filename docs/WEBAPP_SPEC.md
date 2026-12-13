# GSlicer Webapp & User Account Service Specification

This document defines the HTTP/JSON/CORS contract required from the separate GSlicer webapp and user-account hosting service (`gslicer-webapp`, hosted remotely on `gslicer.org` or self-hosted). **This server is a separate project and is not implemented in this repository.**

By serving the large static WASM modules and user plugin/key storage remotely, `gprint` (the ESP32-C6 / host gateway in `../gprint`) stays focused strictly on physical printing (WebSocket `/ws` binary forwarding, printer status, and discovery).

---

## 1. Static Asset Hosting & Proxy Handoff

### Served Files & MIME Types
The webapp host serves the compiled bundle from `target/web/` (or CDN):

| Path | Content-Type | Notes |
| :--- | :--- | :--- |
| `/` or `/index.html` | `text/html; charset=utf-8` | Minimal progressive shell |
| `/style.css` | `text/css; charset=utf-8` | Touch-friendly mobile + desktop UI |
| `/boot.js`, `/plugin_store.js` | `application/javascript; charset=utf-8` | ES modules; parallel WASM loader |
| `/gslicer.wasm` | `application/wasm` | Rust slicer, WebGL, printer drivers (~250 KB gz) |
| `/micropython.mjs` | `application/javascript; charset=utf-8` | Emscripten loader for MicroPython |
| `/micropython.wasm` | `application/wasm` | MicroPython + compiled-in `goat` module (~250 KB gz) |
| `/plugins/*.py` | `text/x-python; charset=utf-8` | Starter `goat` plugins |
| `/assets/goat.svg` | `image/svg+xml` | Brand logo |
| `/manifest.json` | `application/json` | Lockstep WASM ABI & asset version manifest |

### Lockstep Manifest (`/manifest.json`)
`gslicer.wasm` and `micropython.wasm` share a lockstep `ABI_VERSION`. Both modules are downloaded in parallel by `boot.js`. Serving `/manifest.json` lets clients verify cache coherence before booting:

```json
{
  "abi_version": 1,
  "gslicer_wasm": "gslicer.wasm",
  "micropython_wasm": "micropython.wasm",
  "micropython_mjs": "micropython.mjs"
}
```

### Proxy Launch Handoff & Headers
When a user visits a local `gprint` bridge on their LAN (e.g., `http://192.168.1.42/`), `gprint` loads the remote GSlicer assets over CORS (`GSLICER_CONFIG.assetBase`) while keeping `window.location` on HTTP for same-origin `/ws`, or redirects to a tunneled client URL:

```text
https://goat.coop/?proxy=wss://goat.coop/ws/client/<UNIT_CODE>
```

Required response headers on static assets:
- `Content-Encoding: gzip` (or `br`) for `.wasm`, `.js`, `.css`, `.html`.
- `Access-Control-Allow-Origin: *` on `/manifest.json`, `/gslicer.wasm`, `/micropython.wasm`, `/micropython.mjs`, and `/plugins/*` so alternate origins (`GSLICER_CONFIG.assetBase`) can load them cleanly.
- `Cache-Control: public, max-age=31536000, immutable` when content-hashed, or `no-cache` with `ETag` for unhashed filenames.

---

## 2. User Accounts & Device Pairing

A GSlicer "user" owns a portable workspace of Python `goat` scripts, UI parameter values, paired `gprint` endpoints, and scoped API keys usable from any phone, desktop browser, or bridge.

### Session Auth
- `POST /auth/login` — Authenticate (passkey / OAuth / email-password) and return `{ "token": "<bearer>", "user_id": "..." }`.
- `POST /auth/logout` — Revoke current bearer token.
- `GET /auth/me` — Return `{ "user_id": "...", "handle": "..." }`.

### Short-Code Device Pairing (Phones & Proxies)
Allows headless `gprint` devices and mobile browsers to link without typing full credentials:
1. `POST /auth/device-pair` (unauthenticated) -> `{ "device_code": "...", "user_code": "GOAT-4821", "expires_in": 300 }`.
2. Signed-in browser submits `POST /auth/device-claim` with `{ "user_code": "GOAT-4821", "label": "Shop Bench C6" }`.
3. Device polls `POST /auth/device-token` with `{ "device_code": "..." }` -> `{ "token": "<device-bearer>" }`.

---

## 3. Per-User Storage API

All `/api/*` endpoints require `Authorization: Bearer <token>`.

### Python Plugins & UI Preferences
- `GET /api/scripts` — List all user scripts:
  ```json
  [
    {
      "id": "fuzzy_waves",
      "name": "Fuzzy Waves",
      "version": "0.1.0",
      "enabled": true,
      "updated_at": "2026-12-11T12:00:00Z",
      "sha256": "..."
    }
  ]
  ```
- `GET /api/scripts/:id` — Returns `{ "id", "name", "enabled", "code", "values" }` where `code` is the `.py` source and `values` is the persisted `goat.ui` key-value JSON map.
- `PUT /api/scripts/:id` — Create/update script source, enabled state, or `values`.
- `DELETE /api/scripts/:id` — Remove script from account storage.

### Paired Proxies & Printers
- `GET /api/devices` — List saved `gprint` URLs, LAN hints, and printer profiles.
- `PUT /api/devices/:id` — Register or update a proxy/printer configuration (`{ "name", "ws_url", "printer_model", "host", "port" }`).
- `DELETE /api/devices/:id` — Remove a saved device.

### Scoped API Key Vault
Users can store third-party API keys (for remote math/CSG servers, AI model generators, etc.) in their account without embedding raw keys inside shared `.py` scripts.

- `GET /api/secrets` — List secret names and allowed host/service scopes (never returns raw key values).
- `PUT /api/secrets/:name` — Store/rotate an encrypted secret `{ "value": "sk-...", "allowed_services": ["remote_math", "ai_mesh"] }`.
- `DELETE /api/secrets/:name` — Delete a secret.

---

## 4. Remote Math / AI Forwarding Contract (`goat.net`)

To prevent untrusted Python scripts from exfiltrating raw API keys, scripts invoke named remote services through a server-side proxy rather than reading secret strings directly:

- **Endpoint:** `POST /api/remote/:service`
- **Headers:** `Authorization: Bearer <user-token>`, `Content-Type: application/json` (or `application/octet-stream` for binary inputs).
- **Behavior:** The webapp server looks up the user's configured URL and secret for `:service`, attaches the provider `Authorization` header server-side, forwards the payload, and streams the result back to `goat.net`.

### Standard Mesh / Geometry Response Format
Remote compute (`numpy`, OpenSCAD/CSG, image-to-Lego-minifig AI) returns one of:
1. **`application/octet-stream` (`f32` triangles):** Tightly packed little-endian `float32` array (`9 * N` floats: `[x0, y0, z0, x1, y1, z1, x2, y2, z2, ...]`), passed directly to `goat.mesh.load_triangles_f32(name, buf)`.
2. **`model/stl`:** Raw binary or ASCII STL bytes passed to a `goat.mesh` importer or `gslicer_app_load_stl`.
3. **`application/json`:** Layer/toolpath overrides matching `gslicer_import_layer_json` (`{ "index", "z", "height", "toolpaths": [...] }`).

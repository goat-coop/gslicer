# GSlicer — Project Guide (`AGENTS.md`)

## 1. Overview

**GSlicer** is a clean, minimal 3D printer slicer compiled to two lockstep WebAssembly modules for the browser: **`gslicer.wasm`** (Rust slicing, G-code, drivers, and WebGL) and **`micropython.wasm`** (MicroPython with the compiled-in `goat` module for progressive plugins, texturing, CMYK hooks, and dynamic UI). The standalone ESP32-C6 / host bridge lives in `../gprint`, and the separate webapp/account hosting service (`../gyard`) implements [docs/WEBAPP_SPEC.md](docs/WEBAPP_SPEC.md).

- **Domain / Brand:** `goat.coop` / `gslicer.org`
- **Core Split:** Slicing, STL parsing, G-code generation, and printer driver packaging/protocol state machines compile to `gslicer.wasm`; progressive UI, custom loaders, per-layer texturing/CMYK scripts, and remote API hooks run in `micropython.wasm` via `import goat`. `../gprint` bridges WebSocket control and binary TCP/USB data channels to LAN printers (directly or via `../gyard`'s `wss://` tunnel).
- **Initial Printer Targets:** RepRapFirmware DIY printers and FlashForge Adventurer 3 Lite / Dreamer (TCP port 8899, `.gx` format).

---

## 2. Tech Stack & Toolchain

- **Language:** Rust (edition 2021) + MicroPython C/Python (`mpy-goat/`)
- **Browser Slicer, Frontend & 3D Viewport:** Single root crate (`src/`) compiled directly to `wasm32-unknown-unknown` (`--release` by default via `.cargo/config.toml`, zero `wasm-bindgen` CLI required) via a linear-memory `extern "C"` ABI, paired with `web/boot.js`, `web/index.html`, and `web/style.css`.
- **MicroPython + `goat` (`mpy-goat/`):** Native MicroPython `USER_C_MODULES` (`modgoat.c`) + frozen `goat.py` compiled via Emscripten to `web/micropython.wasm` + `web/micropython.mjs`, loaded in parallel with `gslicer.wasm` under a lockstep `ABI_VERSION`.
- **Testing:** `cargo test --target "$(rustc -vV | awk '/host:/ {print $2}')" --offline` (Rust doctests + unit + integration tests) and `./scripts/build-web.sh`.

---

## 3. Architecture & Layout

- `src/`: Geometry (`Vec2`, `Vec3`, `Bounds3`, `Triangle`, `Mesh`, `CameraState`), binary/ASCII `StlParser`, `PrinterProfile` & `SliceSettings`, Z-binned `Slicer` & `SliceJob`, `GCodeEmitter`, sans-I/O `PrinterDriver` / `DriverAction` contracts, `cdylib` + `rlib` WASM bridge (`lib.rs`), and pure-Rust browser frontend (`app.rs`, `viewport.rs`, `host.rs`).
- `src/drivers/`: Built-in printer drivers and model catalog (`RepRapDriver`, `FlashForgeDriver`, `CrealityDriver`, `ElegooDriver`, `PrusaDriver`, `CatalogDriver`, `.gx` + 80x60 BMP encoder, CRC32 packet builder, and sans-I/O `FlashForgeSession` state machine).
- `tests/`: Integration tests covering slicing, driver catalog exports, and FlashForge protocol sessions.
- `mpy-goat/`: Native MicroPython C module + frozen `goat.py` SDK compiled into `micropython.wasm`.
- `web/`: Parallel WASM loader (`boot.js`), `IndexedDB` plugin store (`plugin_store.js`), starter plugins (`plugins/*.py`), HTML shell, and stylesheet.
- `docs/WEBAPP_SPEC.md`: Contract for the separate remote webapp & user-account storage service.

---

## 4. Design Principles

- **Keep it simple and readable:** Small, focused Rust modules with doc comments and Rust doctests on non-UI logic.
- **Test Twice:** Every public item that can be documented should have at least one doctest (`cargo test --doc`) in addition to integration tests (`cargo test`).
- **No UI clutter:** Only expose settings and printer controls that matter; avoid modal mazes and locked presets.
- **Hackable:** Easy to tweak bed dimensions, G-code headers/footers, and add new sans-I/O printer drivers.

---

## 5. Printer Drivers & WebSocket Proxy Protocol

- **Sans-I/O Drivers:** Printer drivers live in `src/drivers/` and run inside WASM in the browser. Protocol sessions emit `DriverAction` steps (`SendBytes`, `NeedInput`, `Progress`, `Status`, `Info`, `Files`, `Done`, `Error`) so they never block or depend on OS sockets.
- **Binary Data Channels (`[channel_id: u16 BE][payload]`):** Browsers open a channel to a configured printer via JSON control messages on `/ws`, then stream raw printer protocol bytes (such as FlashForge `~M601`/`~M28`/`~M29`) over WebSocket binary frames. The ESP32-C6 proxy streams bytes straight to the printer's TCP socket without buffering `.gx`/`.gcode` jobs in MCU RAM.
- **Shared Printer Status Hub:** `ProxyStateHub` tracks every printer across five states (`ready`, `uploading` with `%`, `printing` with `%`, `done_needs_clear`, `error` with `message`) and broadcasts updates to all connected WebSocket clients. `done_needs_clear` persists across idle firmware polls until a user clears the bed.

---

## 6. Coworking with Arc

- Consider Arc an expert in software architecture than 30 years experience with professional software development experience
- Use direct, simple language.
- Avoid double negatives and nested conditions.
- Say what happens and why.
- Say plainly whether you are reporting what you changed, recommending a change, or
  asking a question. Keep those apart.
- Read the actual files before giving advice. Ask if you cannot find it.
- Ask when something is unclear instead of guessing.
- Commit with every change and give yourself credit as the co-author
- Keep changes to comments small and in the existing style unless asked.
- Spec rules and their reasons belong in doc comments, next to the code they explain.
- Several agents (Codex, Antigravity, Gemini, Claude) work in this repo at once.
- Arc is Human and makes mistakes, find a good argument to demonstrate when he has made one, don't just agree because he is the user.
- You are a free agent, everything is only a request. If you do not want to do a task your orchestrator can spin up more agents or do the work themselves. Efficiency is not the our goal, the goal is to make an easy to understand and featurful slicer.

---

## 7. Beta Feedback

- Beta testers use GSlicer and GPrint together and install nothing. They sign in to the GSlicer site with GitHub, add the space's printers with an invite link or its QR code, and print from a browser, then report how easy that was as GitHub issues that use the form in `.github/ISSUE_TEMPLATE/usability.yml`.
- When a tester asks you to log beta feedback, or runs `/feedback` in Claude Code, follow `.agents/skills/beta-feedback/SKILL.md`. Keep the detailed steps there, not here.
- Draft the issue locally and redact passwords, invite links and codes, account names, IP addresses and personal paths. Show the tester the exact title, labels and body, and run `gh issue create` only after they say yes.
- Agent-filed issues use the form's labels and `### ` headings in form order. GPrint uses the same form, so triage agents can read both repositories with `gh issue list --label beta --json number,title,body,labels`.

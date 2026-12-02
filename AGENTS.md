# GSlicer — Project Guide (`AGENTS.md`)

## 1. Overview

**GSlicer** is a clean, minimal, GObject/GTK4 3D printer slicer written in **Genie (`.gs`)** and built with **Meson**.

- **Domain / Brand:** `gslicer.org` (binary: `gslicer`)
- **Core Differentiator:** Native GObject + GTK4 desktop application in an ecosystem dominated by C++/Qt and browser/Electron slicers. Prioritizes a fast, uncluttered UI without toolbar/animation bloat.
- **Initial Printer Target:** DIY FDM printers running https://github.com/arcriley/RepRapFirmware

---

## 2. Tech Stack & Toolchain

- **Language:** Genie (`.gs` read `AGENTS.GenieBook.md`)
- **Compiler:** Local `valac` with Genie doctest support added
- **Build System:** Meson + Ninja (`meson.build`, `meson test -C build`)
- **UI & 3D Viewport:**
  - **GTK4** (`gtk4`, optionally `libadwaita-1`)
  - **`Gtk.GLArea`** for the 3D viewport (OpenGL / OpenGL ES context via `epoxy` or `gl`)
  - GTK4 `GestureDrag` / `EventControllerScroll` for orbit, pan, and zoom camera controls
- **Testing:** Genie doctests (`valac --doctest --doctest-format=tap`) wired into `meson test` for pure modules (geometry, STL parser, slicing math, G-code emitter).

---

## 3. Reference Materials

- **Genie Book:** Read `AGENTS.GenieBook.md` for everything we know about the language.
- **Doctests Reference:** Documents the `valac --doctest` flags and `{{{ #!genie ... }}}` / ```` ```genie ```` doc-comment test format.

---

## 4. Design Principles

- **Keep it simple and readable:** Small, well-documented `.gs` modules with Genie doctests on non-UI logic.
- **Test Twice:** Everything that can be documented should have at least one doctest in addition to an integration test that includes it
- **No UI clutter:** Only expose settings that matter; avoid modal mazes and locked/greyed-out presets.
- **Hackable:** Easy to tweak bed dimensions, G-code headers/footers, and printer profiles with EXI

---

## 5. Printer Driver Plugin System

Printer-specific dialects, binary packaging, LAN discovery, and network transports live in dynamically loaded `GLib.Module` plugins under `drivers/`, not in core `src/`.

- **Core Library (`libgslicer-core.so`):** Core types live in a single shared library (`gslicer_core_lib` in `meson.build`) linked by `gslicer`, all tests, and all driver plugins. Never compile `core_sources` directly into a plugin or executable.
- **Driver Contract (`src/core/driver.gs`):**
  - Subclass `PrinterDriver` and implement `get_driver_id()`, `get_display_name()`, `get_version()`, `supported_models()`, and `create_profile()`.
  - Override virtual hooks as needed: `supports_model()`, `matches_output_path()`, `default_port()`, `sanitize_remote_filename()`, `package_payload()`, `write_output_file()`, `supports_discovery()`, `discover_printers()`, `supports_network()`, and async transport methods (`fetch_info_async`, `fetch_status_async`, `list_files_async`, `upload_file_async`, `start_print_async`, `pause_print_async`, `resume_print_async`, `cancel_print_async`).
  - `PrinterProfile` (`src/core/settings.gs`) uses open string fields (`driver_id`, `dialect`, `output_format`, `transport`) and `use_g1_for_travel` so new plugins need no core enum changes.
- **C ABI Entry Points:** Every plugin `.gs` file must export:
  - `[CCode (cname = "gslicer_driver_abi_version")] def gslicer_driver_abi_version() : int` returning `PrinterDriver.ABI_VERSION` (`1`).
  - `[CCode (cname = "gslicer_driver_create")] def gslicer_driver_create() : PrinterDriver` returning a new instance of your `PrinterDriver` subclass.
- **Build & Discovery:**
  - Build plugins as `shared_module` in `drivers/meson.build` linking `gslicer_core_lib` with `include_directories: include_directories('..')` and `install_dir: drivers_install_dir` (`<libdir>/gslicer/drivers`).
  - `DriverRegistry.default_search_dirs()` scans `GSLICER_DRIVER_PATH`, `<exe_dir>/drivers`, `<user_data_dir>/gslicer/drivers`, and `GSlicer.system_driver_dir()`.
  - Reference implementation: `drivers/flashforge/flashforge.gs` and `drivers/flashforge/driver.gs`.
- **Testing Plugins:** Add a `doctests-<driver>` Meson target (against `gslicer-core.vapi` + `libgslicer-core.so`) and integration tests using `DriverRegistry.load_plugin_file()`; verify discovery with `./build/gslicer --list-drivers`.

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

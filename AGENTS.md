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

## 4. Phased Roadmap

### Phase 1: Project Scaffold & Build Verification
- Initialize `/home/arc/work/gslicer` with `meson.build`, `src/main.gs`, and a `test()` target running `valac --doctest --doctest-format=tap`.
- Verify `meson setup build && meson compile -C build && meson test -C build`.

### Phase 2: Minimal GTK4 GUI + `Gtk.GLArea` 3D Viewport
- Create the main `Gtk.Application` / `Gtk.ApplicationWindow` with a clean header bar and minimal sidebar (printer bed size, layer height, infill, export button).
- Implement a `Gtk.GLArea` subclass (`src/viewport.gs` or similar) rendering a 3D build plate grid (default 150×150 mm) with smooth orbit/pan/zoom camera controls.

### Phase 3: Model Loading (STL / 3MF)
- Implement a binary + ASCII STL parser in Genie with doctests covering triangle parsing, bounds calculation, and centering on the build plate.
- Render loaded meshes in `Gtk.GLArea` with basic shading/normals.

### Phase 4: Slicing & G-Code Export
- Implement horizontal plane-mesh intersection (contour extraction per Z layer), perimeter/infill generation, and G-code emission (supporting configurable start/end macros and `.gcode` / `.gx` output).
- Add a layer-preview slider in the viewport to inspect toolpaths before exporting.

---

## 5. Design Principles

- **Keep it simple and readable:** Small, well-documented `.gs` modules with Genie doctests on non-UI logic.
- **Test Twice:** Everything that can be documented should have at least one doctest in addition to an integration test that includes it
- **No UI clutter:** Only expose settings that matter; avoid modal mazes and locked/greyed-out presets.
- **Hackable:** Easy to tweak bed dimensions, G-code headers/footers, and printer profiles with EXI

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

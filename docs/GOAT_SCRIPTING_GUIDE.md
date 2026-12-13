# GSlicer `goat` Python Scripting Guide (Humans & AI)

> **Self-contained reference — no `git clone` required.**
> Everything you (or your AI assistant) need to write, install, and share Python plugins for GSlicer is in this document and the starter scripts served at `/plugins/*.py`.

---

## 1. Quick Start (10 Seconds)

GSlicer runs **MicroPython** inside the browser (`micropython.wasm`) with the built-in **`goat`** module (`import goat`).

1. Open GSlicer in your browser and go to **Settings → Plugins**.
2. Toggle on any built-in example plugin (such as **Painted Fur**, **Doll Hair Painter**, **Meshy AI & .OBJ Loader**, **Multi-Filament Controller**, or **Parametric CAD**).
3. To install your own `.py` script:
   - Click **Install .py** and select a local file, **or**
   - Paste a raw `.py` URL and click **Install URL**.
4. Plugins are saved in your browser's `IndexedDB` and run automatically after slicing.

---

## 2. Minimal Plugin Anatomy

```python
import goat

goat.plugin("my_plugin", "My Plugin", "0.1.0", "Short description")

goat.ui.slider("size", "Box Size (mm)", 5.0, 50.0, 1.0, 20.0)

def build(vals):
    s = float(vals.get("size", 20.0))
    mesh = goat.mesh.Mesh.box(s, s, s, "my_box")
    goat.mesh.submit(mesh, "my_box")
    goat.toast("Built " + str(s) + " mm box")

goat.ui.button("btn_build", "Build Box", build)

def on_layer(layer_obj, all_vals):
    vals = all_vals.get("my_plugin", {})
    # Optional: inspect or modify layer_obj["toolpaths"]
    return layer_obj

goat.layer.register_hook(on_layer)
```

---

## 3. Complete `import goat` API Reference

### Plugin Registration & Feedback
- `goat.plugin(plugin_id, name, version="0.1.0", description="")`
  Registers metadata and sets the active plugin ID for subsequent `goat.ui.*` calls.
- `goat.toast(message, is_error=False)`
  Displays a status banner at the bottom of the 3D viewport.
- `goat.abi_version() -> int`
  Returns the lockstep ABI version (`1`).
- `goat.apply_settings(overrides_dict)`
  Applies a JSON object of slicer setting overrides.

### Dynamic UI (`goat.ui`)
Controls appear automatically in **Settings → Plugins** and persist their values in `IndexedDB`.
- `goat.ui.slider(ctrl_id, label, min_val=0.0, max_val=1.0, step=0.1, default=0.5, panel_id=None)`
- `goat.ui.number(ctrl_id, label, min_val=0.0, max_val=100.0, step=0.1, default=0.0, panel_id=None)`
- `goat.ui.toggle(ctrl_id, label, default=False, panel_id=None)`
- `goat.ui.select(ctrl_id, label, options, default=None, panel_id=None)`
- `goat.ui.color(ctrl_id, label, default="#00ffff", panel_id=None)`
- `goat.ui.button(ctrl_id, label, on_click, panel_id=None)`
  `on_click(vals)` receives the dictionary of this plugin's current control values (`{ctrl_id: value, ...}`).
- `goat.ui.values(plugin_id=None) -> dict`
  Returns `{ctrl_id: value}` for `plugin_id`, or `{plugin_id: {...}}` for all plugins when `None`.

### Procedural CAD & Custom Importers (`goat.mesh`)
Coordinates are in **millimeters** with **`+Z` up**. Build models resting at `z = 0` centered around `(0, 0)`—GSlicer automatically places them on the active printer's build plate (whether corner-origin or center-origin).

**Triangle winding rule:** Vertices of each triangle must be in **counter-clockwise (CCW) order when viewed from outside the solid** so surface normals point outward and slicing stays watertight.

- `mesh = goat.mesh.Mesh(name="script_mesh")`
  - `mesh.add_triangle(p0, p1, p2)` — Appends one triangle (`p0, p1, p2` are `(x, y, z)` tuples).
  - `mesh.add_quad(a, b, c, d)` — Splits a CCW quad `(a, b, c, d)` into two triangles `(a, b, c)` and `(a, c, d)`.
  - `goat.mesh.Mesh.box(sx=20.0, sy=20.0, sz=20.0, name="cube")`
  - `goat.mesh.Mesh.cylinder(radius=10.0, height=20.0, segments=32, name="cylinder")`
  - `goat.mesh.Mesh.parse_binary_stl(data_bytes, name="stl_mesh")`
  - `goat.mesh.Mesh.parse_ascii_stl(text, name="stl_mesh")`
  - `mesh.triangle_count() -> int`
  - `mesh.to_f32_array() -> array.array('f')`
- `goat.mesh.submit(mesh_obj, name=None)`
  Uploads the mesh into GSlicer's 3D viewport and readies it for slicing.
- `goat.mesh.register_importer(ext, fn)`
  Registers `fn(filename, data_bytes)` to handle dropped or opened files ending with `ext` (e.g. `".obj"` or `".stl"`).

### Per-Layer Toolpath & Multi-Filament Hooks (`goat.layer`)
- `goat.layer.register_hook(fn)`
  Registers `fn(layer_obj, all_vals) -> layer_obj`. Called in Z order for every sliced layer (`0..layer_count - 1`), after which GSlicer automatically refreshes the 3D preview and re-packages `.gcode`/`.gx`.
- **Move kind constants:**
  - `goat.layer.TRAVEL` (`0`)
  - `goat.layer.SKIRT` (`1`)
  - `goat.layer.PERIMETER` (`2`)
  - `goat.layer.OUTER_PERIMETER` (`3`)
  - `goat.layer.INFILL` (`4`)
  - `goat.layer.SOLID_INFILL` (`5`)
  - `goat.layer.SUPPORT` (`6`)
  - `goat.layer.PRIME_TOWER` (`7`)
- **`layer_obj` JSON schema:**
  ```python
  {
      "index": 12,        # 0-based layer index
      "z": 2.6,           # layer height in mm above build plate
      "height": 0.2,      # slice thickness of this layer in mm
      "toolpaths": [
          {
              "x0": 10.0, "y0": 12.0,   # start XY (bed coordinates in mm)
              "x1": 18.0, "y1": 12.0,   # end XY (bed coordinates in mm)
              "kind": 3,                # MoveKind constant (0..7)
              "tool": 0,                # extruder index 0..7 (T0..T7)
              "speed_override": None,   # optional float mm/s (> 0)
              "cmyk_mix": None,         # optional [c, m, y, k] floats 0.0..1.0
          },
          ...
      ]
  }
  ```
  > **Bed origin tip:** `x0, y0, x1, y1` are in **bed coordinates** (centered at `(0, 0)` on center-origin printers like FlashForge, or `(bed_width/2, bed_depth/2)` on corner-origin printers). To aim brushes relative to the model on *any* printer, compute the XY midpoint `(cx, cy)` of printed segments in `layer_obj["toolpaths"]`!
- **Helpers:**
  - `goat.layer.subdivide_outer(layer_obj, point_dist, displace_fn) -> layer_obj`
    Splits `OUTER_PERIMETER` segments into ~`point_dist` mm steps and offsets each intermediate point along its outward 2D normal `(nx, ny)` by `displace_fn(layer_idx, z, seg_idx, k, bx, by, nx, ny)`.
  - `goat.layer.cmyk_from_rgb(r, g, b) -> [c, m, y, k]` (`0..255` inputs -> `0.0..1.0`)
  - `goat.layer.hex_to_cmyk("#rrggbb") -> [c, m, y, k]`

### Persistent Key-Value Store (`goat.store`)
- `goat.store.get(key, default=None) -> str | None`
- `goat.store.set(key, value)` — Stores string `value` in `localStorage` under `gslicer_goat_kv:<key>` (use `json.dumps` / `json.loads` for lists/dicts like brush strokes).

---

## 4. MicroPython Environment Notes (Important!)

`goat` runs inside **MicroPython**, not full desktop CPython:
- **Available stdlib modules:** `math`, `json`, `struct`, `array`.
- **Avoid CPython-only packages:** No `numpy`, `scipy`, `random`, `urllib`, `requests`, or `dataclasses`. (For deterministic noise, use `math.sin(...)` hashing as shown in `painted_fur.py`.)
- **Performance:** Keep triangle counts reasonable (a few hundred to a few thousand triangles for interactive CAD) and return early in `on_layer` when a layer is outside your active Z range.

---

## 5. Starter Scripts Included in GSlicer

Every script below is live in `/plugins/` on the web server—read them directly or fork them as starting points:

| Script | URL | What it demonstrates |
| :--- | :--- | :--- |
| **Painted Fur** | `/plugins/painted_fur.py` | Interactive 3D brush shapes, persistent strokes via `goat.store`, cosine edge feathering, `subdivide_outer` fur bristles, procedural creature mesh |
| **Doll Hair Painter** | `/plugins/doll_hair.py` | Polar-angle + Z hair zones, variable strand thicknesses (fine bangs, medium locks, thick braids, bald eraser), optional multi-tool hair coloring |
| **Meshy AI & .OBJ Loader** | `/plugins/meshy_ai.py` | Custom `.obj` importer via `goat.mesh.register_importer`, Y-up -> Z-up conversion, auto-height scaling, `gyard` `/api/remote/meshy` secret-vault pattern |
| **Multi-Filament Controller** | `/plugins/multi_filament.py` | `T0..T7` Z-bands, dedicated `SUPPORT` or `OUTER_PERIMETER` toolheads, per-tool `speed_override`, and `cmyk_mix` gradients |
| **Parametric CAD** | `/plugins/parametric_cad.py` | Watertight CAD primitives (`add_box`, `add_arc_ring`, `add_prism_wedge`) building an L-bracket, spool bushing, enclosure box, and cable clip |
| **Fuzzy Waves** | `/plugins/fuzzy_waves.py` | Minimal sinusoidal `subdivide_outer` wave displacement + demo cube |
| **CMYK Z-Gradient** | `/plugins/cmyk_gradient.py` | Minimal Z-interpolated `cmyk_mix` color gradient |
| **Python STL Loader** | `/plugins/stl_loader.py` | Minimal binary/ASCII STL importer override |

---

## 6. Copy-Paste AI Prompt Cheat Sheet

Paste this block into any AI assistant when asking it to write a new GSlicer `goat` plugin:

```text
Write a MicroPython plugin for GSlicer using `import goat` (ABI v1).
Constraints:
- Only import MicroPython built-ins (`goat`, `math`, `json`, `struct`, `array`). No `random`, `numpy`, or `requests`.
- Register metadata with `goat.plugin(id, name, version, desc)` and UI controls with `goat.ui.{slider,number,toggle,select,color,button}`.
- Button callbacks take `(vals)` where `vals` is `{ctrl_id: value}`.
- Build 3D geometry with `goat.mesh.Mesh(name)` (`add_triangle` / `add_quad` in CCW outward order, Z >= 0, XY centered near 0,0) and submit with `goat.mesh.submit(mesh, name)`.
- Modify sliced toolpaths with `goat.layer.register_hook(on_layer)` where `on_layer(layer_obj, all_vals)` mutates or calls `goat.layer.subdivide_outer(layer_obj, spacing, displace_fn)` and returns `layer_obj`.
- Note that `layer_obj["toolpaths"]` segments use bed coordinates; compute the XY midpoint of printed segments (`kind` in 2..5) to locate the model center on both corner-origin and center-origin printers.
- Segment fields: `x0, y0, x1, y1, kind (0..7), tool (0..7), speed_override (float|None), cmyk_mix ([c,m,y,k]|None)`.
```

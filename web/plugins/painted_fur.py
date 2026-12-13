"""Painted Fur — Selective 3D Fuzzy Skin for GSlicer (`import goat`).

WHAT THIS PLUGIN DOES
--------------------
Lets you "paint" fuzzy fur onto specific areas of any 3D model instead of
applying uniform fuzzy skin to the whole print. Painted brush strokes are
saved persistently in ``goat.store`` so you can stamp several patches (for
example: furry mane + furry tail, smooth face + paws), then click **Slice**.

HOW TO USE IT IN GSLICER
------------------------
1. Enable **Painted Fur** in `Settings -> Plugins`.
2. Load any STL (or click **Generate Demo Creature**).
3. Aim the 3D brush with `Brush Shape`, `Brush X/Y/Z`, and `Brush Radius`.
   Coordinates are relative to the model's XY center (0, 0) and build plate
   bottom (Z = 0), so strokes work identically on corner-origin and
   center-origin printers.
4. Click **Stamp Fur Brush** to add that patch to the painted fur map (repeat
   for as many patches as you like, or use **Live Preview** without stamping).
5. Click **Slice** in the top toolbar to see the fur toolpaths in 3D.

HOW IT WORKS UNDER THE HOOD
---------------------------
* ``goat.layer.register_hook(on_layer)`` runs once per sliced layer before G-code
  packaging.
* ``goat.layer.subdivide_outer(layer_obj, spacing, displace_fn)`` splits every
  outer perimeter segment into short sub-segments and moves each vertex along
  the outward surface normal ``(nx, ny)`` by ``displace_fn(...)`` millimeters.
* Smooth radial feathering blends fur length from 100% at the brush center down
  to 0% at the brush edge so fur transitions naturally into smooth skin.
"""

import json
import math
import goat

PLUGIN_ID = "painted_fur"
STORE_KEY = "painted_fur:strokes_v1"

goat.plugin(
    PLUGIN_ID,
    "Painted Fur",
    "1.0.0",
    "Paint selective fuzzy fur patches onto any model",
)

# ---------------------------------------------------------------------------
# UI Controls (rendered automatically in Settings -> Plugins)
# ---------------------------------------------------------------------------
goat.ui.select(
    "brush_shape",
    "Brush Shape",
    ["Sphere", "Z-Band", "Front Half", "Back Half", "Top Cap", "All Over"],
    "Sphere",
)
goat.ui.slider("brush_x", "Brush X (mm from center)", -40.0, 40.0, 1.0, 0.0)
goat.ui.slider("brush_y", "Brush Y (mm from center)", -40.0, 40.0, 1.0, 0.0)
goat.ui.slider("brush_z", "Brush Z (mm above bed)", 0.0, 80.0, 1.0, 18.0)
goat.ui.slider("brush_radius", "Brush Radius (mm)", 3.0, 60.0, 1.0, 14.0)
goat.ui.slider("feather", "Edge Feather (mm)", 0.0, 15.0, 0.5, 4.0)

goat.ui.slider("fur_length", "Fur Length (mm)", 0.05, 1.8, 0.05, 0.55)
goat.ui.slider("strand_spacing", "Strand Spacing (mm)", 0.25, 2.0, 0.05, 0.50)
goat.ui.slider("curl", "Strand Curl / Shag", 0.0, 1.0, 0.05, 0.45)
goat.ui.slider("grain_slope", "Downward Grain Bias", -0.5, 0.8, 0.05, 0.20)
goat.ui.toggle("live_brush", "Include Active Brush Preview", True)


# ---------------------------------------------------------------------------
# Persistent Brush Strokes (`goat.store` survives page reloads)
# ---------------------------------------------------------------------------
def _load_strokes():
    raw = goat.store.get(STORE_KEY, "[]")
    try:
        data = json.loads(raw)
        return data if isinstance(data, list) else []
    except Exception:
        return []


def _save_strokes(strokes):
    goat.store.set(STORE_KEY, json.dumps(strokes))


def _stroke_from_vals(vals):
    return {
        "shape": str(vals.get("brush_shape", "Sphere")),
        "x": float(vals.get("brush_x", 0.0)),
        "y": float(vals.get("brush_y", 0.0)),
        "z": float(vals.get("brush_z", 18.0)),
        "r": max(1.0, float(vals.get("brush_radius", 14.0))),
        "feather": max(0.0, float(vals.get("feather", 4.0))),
        "len": max(0.0, float(vals.get("fur_length", 0.55))),
        "curl": max(0.0, min(1.0, float(vals.get("curl", 0.45)))),
        "grain": float(vals.get("grain_slope", 0.20)),
    }


def stamp_brush(vals):
    """Save the current brush settings as a permanent fur patch."""
    strokes = _load_strokes()
    strokes.append(_stroke_from_vals(vals))
    _save_strokes(strokes)
    goat.toast("Stamped fur patch #" + str(len(strokes)) + " — click Slice to apply")


def clear_strokes(_vals):
    """Erase all stamped fur patches."""
    _save_strokes([])
    goat.toast("Cleared all stamped fur patches")


def _add_ellipsoid(mesh, cx, cy, cz, rx, ry, rz, segs=24, rings=14):
    """Build a watertight UV ellipsoid for demo testing without an external STL."""
    pts = []
    for r in range(rings + 1):
        v = r / rings
        phi = math.pi * v
        sin_p = math.sin(phi)
        cos_p = math.cos(phi)
        row = []
        for s in range(segs):
            theta = (2.0 * math.pi * s) / segs
            x = cx + rx * sin_p * math.cos(theta)
            y = cy + ry * sin_p * math.sin(theta)
            z = cz + rz * cos_p
            row.append((x, y, z))
        pts.append(row)

    for r in range(rings):
        for s in range(segs):
            sn = (s + 1) % segs
            p00 = pts[r][s]
            p01 = pts[r][sn]
            p10 = pts[r + 1][s]
            p11 = pts[r + 1][sn]
            # Outward winding (top pole is r=0, bottom pole is r=rings).
            if r > 0:
                mesh.add_triangle(p00, p10, p01)
            if r < rings - 1:
                mesh.add_triangle(p01, p10, p11)


def make_demo_creature(_vals):
    """Generate a smooth bunny/bear torso + head so testers can paint fur right away."""
    m = goat.mesh.Mesh("furry_creature")
    # Flat-bottomed torso (center at z=12, rz=12 -> sits cleanly at z=0)
    _add_ellipsoid(m, 0.0, 0.0, 12.0, 14.0, 12.0, 12.0, segs=28, rings=14)
    # Head on top (z=26)
    _add_ellipsoid(m, 0.0, 1.5, 27.0, 9.5, 9.5, 9.0, segs=24, rings=12)
    # Two ears
    _add_ellipsoid(m, -4.8, 0.5, 37.5, 2.4, 2.0, 5.5, segs=14, rings=8)
    _add_ellipsoid(m, 4.8, 0.5, 37.5, 2.4, 2.0, 5.5, segs=14, rings=8)
    goat.mesh.submit(m, "furry_creature")
    goat.toast("Loaded demo creature — paint fur patches, then click Slice")


goat.ui.button("btn_stamp_fur", "Stamp Fur Brush", stamp_brush)
goat.ui.button("btn_clear_fur", "Clear Painted Fur", clear_strokes)
goat.ui.button("btn_demo_fur_body", "Generate Demo Creature", make_demo_creature)


# ---------------------------------------------------------------------------
# Layer Hook: Evaluate Brush Falloff & Displace Outer Perimeters
# ---------------------------------------------------------------------------
_MODEL_CENTER_CACHE = [0.0, 0.0]


def _layer_model_center(layer_obj):
    """Compute XY center of printed geometry so brushes work on any bed origin."""
    min_x = 1e9
    max_x = -1e9
    min_y = 1e9
    max_y = -1e9
    found = False
    for seg in layer_obj.get("toolpaths", []):
        kind = seg.get("kind")
        if kind in (
            goat.layer.PERIMETER,
            goat.layer.OUTER_PERIMETER,
            goat.layer.INFILL,
            goat.layer.SOLID_INFILL,
        ):
            found = True
            for x, y in ((seg["x0"], seg["y0"]), (seg["x1"], seg["y1"])):
                if x < min_x:
                    min_x = x
                if x > max_x:
                    max_x = x
                if y < min_y:
                    min_y = y
                if y > max_y:
                    max_y = y
    if found:
        _MODEL_CENTER_CACHE[0] = 0.5 * (min_x + max_x)
        _MODEL_CENTER_CACHE[1] = 0.5 * (min_y + max_y)
    return _MODEL_CENTER_CACHE[0], _MODEL_CENTER_CACHE[1]


def _brush_weight(stroke, lx, ly, z):
    """Return 0.0..1.0 fur strength at model-local coordinates (lx, ly, z)."""
    shape = stroke["shape"]
    r = stroke["r"]
    f = stroke["feather"]
    if shape == "All Over":
        return 1.0
    if shape == "Z-Band":
        d = abs(z - stroke["z"])
    elif shape == "Front Half":
        # Front = -Y (facing the viewer in GSlicer's default camera)
        d = max(0.0, ly - stroke["y"])
    elif shape == "Back Half":
        d = max(0.0, stroke["y"] - ly)
    elif shape == "Top Cap":
        d = max(0.0, stroke["z"] - z)
    else:
        dx = lx - stroke["x"]
        dy = ly - stroke["y"]
        dz = z - stroke["z"]
        d = math.sqrt(dx * dx + dy * dy + dz * dz)

    if d <= r:
        return 1.0
    if f <= 0.0 or d >= r + f:
        return 0.0
    # Smooth cosine falloff across the feather band
    t = (d - r) / f
    return 0.5 * (1.0 + math.cos(math.pi * t))


def _hash01(a, b, c):
    """Fast deterministic pseudo-random value in [-1.0, 1.0] (no `random` module needed)."""
    s = math.sin(a * 12.9898 + b * 78.233 + c * 37.719) * 43758.5453
    frac = s - math.floor(s)
    return frac * 2.0 - 1.0


def on_layer(layer_obj, all_vals):
    vals = all_vals.get(PLUGIN_ID, {})
    strokes = _load_strokes()
    if vals.get("live_brush", True):
        strokes.append(_stroke_from_vals(vals))
    if not strokes:
        return layer_obj

    spacing = max(0.2, float(vals.get("strand_spacing", 0.50)))
    cx, cy = _layer_model_center(layer_obj)

    def displace(layer_idx, z, seg_idx, k, bx, by, _nx, _ny):
        lx = bx - cx
        ly = by - cy
        best_amp = 0.0
        best_curl = 0.0
        best_grain = 0.0
        for s in strokes:
            w = _brush_weight(s, lx, ly, z)
            amp = w * s["len"]
            if amp > best_amp:
                best_amp = amp
                best_curl = s["curl"]
                best_grain = s["grain"]
        if best_amp <= 1e-4:
            return 0.0

        # Combine deterministic bristle spikes + gentle layered curl
        spike = _hash01(lx * 1.9 + k * 0.37, ly * 1.9 + seg_idx * 0.13, layer_idx * 0.71)
        wave = math.sin(z * 1.4 + lx * 0.8 - ly * 0.6 + k * 0.9)
        raw = (1.0 - best_curl) * spike + best_curl * (0.55 * spike + 0.45 * wave)
        # Keep average displacement positive on outward bristles + subtle layer sag
        return raw * best_amp + best_grain * best_amp * 0.35

    return goat.layer.subdivide_outer(layer_obj, spacing, displace)


goat.layer.register_hook(on_layer)

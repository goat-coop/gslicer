"""Doll Hair Painter — Multi-Thickness Hair Zones for GSlicer (`import goat`).

WHAT THIS PLUGIN DOES
--------------------
Lets you paint hair zones of **different thicknesses and styles** onto a doll
head or character figurine—for example:
  * Fine 0.35 mm bangs across the forehead (`0 deg`, `Z = 34..46 mm`)
  * Medium 0.75 mm side locks (`-90 deg` and `+90 deg`, `Z = 18..46 mm`)
  * Thick 1.30 mm braided ponytail down the back (`180 deg`, `Z = 10..44 mm`)
  * An optional **Bald / Eraser (0 mm)** brush to keep the face clean

Because each painted zone stores its own thickness, spacing, curl, and optional
toolhead (`T0..T7`), you can layer multiple hair textures and filament colors on
a single character!

HOW TO USE IT IN GSLICER
------------------------
1. Enable **Doll Hair Painter** in `Settings -> Plugins`.
2. Click **Generate Demo Doll Head** (or load any character/head STL).
3. Choose a **Style Preset** (or dial `Thickness`, `Spacing`, and `Curl`).
4. Aim around the head with `Azimuth (deg)` (`0` = front face, `-90` = left,
   `+90` = right, `180` = back) and `Z Min / Z Max (mm)`.
5. Click **Stamp Hair Zone** for each lock/bangs/braid, then click **Slice**.

HOW IT WORKS UNDER THE HOOD
---------------------------
* Uses ``goat.store`` to keep an ordered list of painted hair zones.
* Each zone filters outer perimeter points by polar angle ``atan2(lx, -ly)``
  around the model's XY center and Z height range, with smooth angular/Z
  feathering.
* Later zones in the stack override earlier zones (so stamping a ``Bald / Eraser``
  zone last cleanly clears the face/eyes!).
"""

import json
import math
import goat

PLUGIN_ID = "doll_hair"
STORE_KEY = "doll_hair:zones_v1"

PRESETS = {
    "Fine Bangs (0.35 mm)": (0.35, 0.40, 0.20),
    "Medium Locks (0.75 mm)": (0.75, 0.55, 0.50),
    "Thick Braids (1.30 mm)": (1.30, 0.90, 0.75),
    "Fluffy Crown (1.00 mm)": (1.00, 0.50, 0.85),
    "Bald / Eraser (0.00 mm)": (0.00, 0.60, 0.00),
}

goat.plugin(
    PLUGIN_ID,
    "Doll Hair Painter",
    "1.0.0",
    "Paint multi-thickness hair zones (bangs, locks, braids) onto dolls",
)

# ---------------------------------------------------------------------------
# UI Controls
# ---------------------------------------------------------------------------
goat.ui.select(
    "preset",
    "Hair Thickness Preset",
    list(PRESETS.keys()),
    "Medium Locks (0.75 mm)",
)
goat.ui.slider("azimuth_deg", "Head Angle (0=Front, 180=Back)", -180.0, 180.0, 5.0, 180.0)
goat.ui.slider("arc_deg", "Zone Width (deg)", 20.0, 360.0, 5.0, 160.0)
goat.ui.slider("z_min", "Hair Bottom Z (mm)", 0.0, 100.0, 1.0, 16.0)
goat.ui.slider("z_max", "Hair Top Z (mm)", 5.0, 120.0, 1.0, 54.0)

goat.ui.slider("thickness_mm", "Custom Strand Thickness (mm)", 0.0, 2.0, 0.05, 0.75)
goat.ui.slider("strand_spacing", "Strand Spacing (mm)", 0.25, 2.0, 0.05, 0.55)
goat.ui.slider("wave_curl", "Wave / Braid Curl", 0.0, 1.0, 0.05, 0.50)
goat.ui.select("hair_tool", "Hair Filament Tool", ["Keep Model Tool", "T0", "T1", "T2", "T3"], "Keep Model Tool")
goat.ui.toggle("use_preset_dims", "Use Preset Thickness/Curl", True)
goat.ui.toggle("live_preview", "Preview Active Brush Zone", True)


def _load_zones():
    raw = goat.store.get(STORE_KEY, "[]")
    try:
        data = json.loads(raw)
        return data if isinstance(data, list) else []
    except Exception:
        return []


def _save_zones(zones):
    goat.store.set(STORE_KEY, json.dumps(zones))


def _zone_from_vals(vals):
    preset_name = str(vals.get("preset", "Medium Locks (0.75 mm)"))
    p_thick, p_space, p_curl = PRESETS.get(preset_name, (0.75, 0.55, 0.50))
    use_preset = bool(vals.get("use_preset_dims", True))

    z0 = float(vals.get("z_min", 16.0))
    z1 = float(vals.get("z_max", 54.0))
    if z1 < z0:
        z0, z1 = z1, z0

    tool_str = str(vals.get("hair_tool", "Keep Model Tool"))
    tool = int(tool_str[1:]) if tool_str.startswith("T") and tool_str[1:].isdigit() else None

    return {
        "preset": preset_name,
        "az": float(vals.get("azimuth_deg", 180.0)),
        "arc": max(10.0, float(vals.get("arc_deg", 160.0))),
        "z_min": z0,
        "z_max": z1,
        "thick": p_thick if use_preset else max(0.0, float(vals.get("thickness_mm", 0.75))),
        "spacing": p_space if use_preset else max(0.2, float(vals.get("strand_spacing", 0.55))),
        "curl": p_curl if use_preset else max(0.0, min(1.0, float(vals.get("wave_curl", 0.50)))),
        "tool": tool,
    }


def stamp_hair_zone(vals):
    zones = _load_zones()
    z = _zone_from_vals(vals)
    zones.append(z)
    _save_zones(zones)
    goat.toast("Stamped " + z["preset"] + " (zone #" + str(len(zones)) + ")")


def apply_classic_hairdo(_vals):
    """One-click preset: fine front bangs + medium side locks + thick back braid."""
    zones = [
        {"preset": "Fine Bangs (0.35 mm)", "az": 0.0, "arc": 110.0, "z_min": 36.0, "z_max": 48.0, "thick": 0.35, "spacing": 0.40, "curl": 0.20, "tool": None},
        {"preset": "Medium Locks (0.75 mm)", "az": -95.0, "arc": 90.0, "z_min": 18.0, "z_max": 48.0, "thick": 0.75, "spacing": 0.55, "curl": 0.55, "tool": None},
        {"preset": "Medium Locks (0.75 mm)", "az": 95.0, "arc": 90.0, "z_min": 18.0, "z_max": 48.0, "thick": 0.75, "spacing": 0.55, "curl": 0.55, "tool": None},
        {"preset": "Thick Braids (1.30 mm)", "az": 180.0, "arc": 110.0, "z_min": 10.0, "z_max": 48.0, "thick": 1.30, "spacing": 0.85, "curl": 0.80, "tool": None},
        {"preset": "Bald / Eraser (0.00 mm)", "az": 0.0, "arc": 95.0, "z_min": 16.0, "z_max": 35.0, "thick": 0.00, "spacing": 0.60, "curl": 0.00, "tool": None},
    ]
    _save_zones(zones)
    goat.toast("Loaded 5-zone doll hairdo (bangs + side locks + thick braid + clean face)")


def clear_hair_zones(_vals):
    _save_zones([])
    goat.toast("Cleared all painted hair zones")


def _add_ellipsoid(mesh, cx, cy, cz, rx, ry, rz, segs=28, rings=16):
    pts = []
    for r in range(rings + 1):
        phi = math.pi * (r / rings)
        sp, cp = math.sin(phi), math.cos(phi)
        row = []
        for s in range(segs):
            th = (2.0 * math.pi * s) / segs
            row.append((cx + rx * sp * math.cos(th), cy + ry * sp * math.sin(th), cz + rz * cp))
        pts.append(row)
    for r in range(rings):
        for s in range(segs):
            sn = (s + 1) % segs
            p00, p01, p10, p11 = pts[r][s], pts[r][sn], pts[r + 1][s], pts[r + 1][sn]
            if r > 0:
                mesh.add_triangle(p00, p10, p01)
            if r < rings - 1:
                mesh.add_triangle(p01, p10, p11)


def make_doll_head(_vals):
    """Build a printable doll bust (shoulders + neck + head + nose) at z=0."""
    m = goat.mesh.Mesh("doll_head")
    # Shoulders pedestal (flat bottom at z=0)
    _add_ellipsoid(m, 0.0, 0.0, 5.0, 18.0, 11.0, 5.0, segs=28, rings=10)
    # Neck
    _add_ellipsoid(m, 0.0, 0.0, 14.0, 5.5, 5.5, 7.0, segs=20, rings=10)
    # Head (z=20..48, front face at -Y)
    _add_ellipsoid(m, 0.0, 0.0, 34.0, 13.5, 14.5, 15.0, segs=32, rings=18)
    # Subtle nose on -Y face (azimuth 0 deg) so front orientation is obvious
    _add_ellipsoid(m, 0.0, -14.2, 31.0, 2.0, 2.5, 2.8, segs=12, rings=8)
    goat.mesh.submit(m, "doll_head")
    goat.toast("Loaded Doll Head — stamp hair zones or click '3-Thickness Hairdo', then Slice")


goat.ui.button("btn_stamp_hair", "Stamp Hair Zone", stamp_hair_zone)
goat.ui.button("btn_classic_hair", "Preset: 3-Thickness Hairdo", apply_classic_hairdo)
goat.ui.button("btn_clear_hair", "Clear Hair Zones", clear_hair_zones)
goat.ui.button("btn_doll_head", "Generate Demo Doll Head", make_doll_head)


# ---------------------------------------------------------------------------
# Layer Hook
# ---------------------------------------------------------------------------
_CENTER = [0.0, 0.0]


def _model_center(layer_obj):
    min_x, max_x, min_y, max_y, found = 1e9, -1e9, 1e9, -1e9, False
    for seg in layer_obj.get("toolpaths", []):
        if seg.get("kind") in (
            goat.layer.PERIMETER,
            goat.layer.OUTER_PERIMETER,
            goat.layer.INFILL,
            goat.layer.SOLID_INFILL,
        ):
            found = True
            for x, y in ((seg["x0"], seg["y0"]), (seg["x1"], seg["y1"])):
                if x < min_x: min_x = x
                if x > max_x: max_x = x
                if y < min_y: min_y = y
                if y > max_y: max_y = y
    if found:
        _CENTER[0] = 0.5 * (min_x + max_x)
        _CENTER[1] = 0.5 * (min_y + max_y)
    return _CENTER[0], _CENTER[1]


def _angle_diff_deg(a, b):
    d = (a - b + 180.0) % 360.0 - 180.0
    return abs(d)


def _zone_weight(zone, lx, ly, z):
    if z < zone["z_min"] - 2.0 or z > zone["z_max"] + 2.0:
        return 0.0
    # Z feathering over 2 mm
    wz = 1.0
    if z < zone["z_min"]:
        wz = max(0.0, 1.0 - (zone["z_min"] - z) / 2.0)
    elif z > zone["z_max"]:
        wz = max(0.0, 1.0 - (z - zone["z_max"]) / 2.0)

    # Front = -Y (0 deg), +X = +90 deg, +Y = 180 deg, -X = -90 deg
    ang = math.degrees(math.atan2(lx, -ly))
    half_arc = zone["arc"] * 0.5
    da = _angle_diff_deg(ang, zone["az"])
    feather_deg = 12.0
    if da <= half_arc:
        wa = 1.0
    elif da < half_arc + feather_deg:
        wa = 0.5 * (1.0 + math.cos(math.pi * (da - half_arc) / feather_deg))
    else:
        wa = 0.0
    return wz * wa


def on_layer(layer_obj, all_vals):
    vals = all_vals.get(PLUGIN_ID, {})
    zones = _load_zones()
    if vals.get("live_preview", True):
        zones.append(_zone_from_vals(vals))
    if not zones:
        return layer_obj

    cx, cy = _model_center(layer_obj)
    z_val = float(layer_obj.get("z", 0.0))

    # Pick finest spacing needed by any zone active near this Z
    active_spacings = [z["spacing"] for z in zones if z["z_min"] - 2.0 <= z_val <= z["z_max"] + 2.0 and z["thick"] > 0.0]
    if not active_spacings:
        return layer_obj
    min_spacing = max(0.25, min(active_spacings))

    def displace(layer_idx, z, seg_idx, k, bx, by, _nx, _ny):
        lx = bx - cx
        ly = by - cy
        ang = math.degrees(math.atan2(lx, -ly))

        # Later zones override earlier zones (so Bald/Eraser zones cleanly clear faces)
        chosen_thick = 0.0
        chosen_curl = 0.0
        for zn in zones:
            w = _zone_weight(zn, lx, ly, z)
            if w > 0.05:
                chosen_thick = zn["thick"] * w
                chosen_curl = zn["curl"]

        if chosen_thick <= 1e-4:
            return 0.0

        # Vertical hair strands + sinusoidal braid/wave modulation across Z
        strand = math.sin(ang * 0.45 + seg_idx * 0.25 + k * 0.5)
        braid = math.sin(z * 0.75 + ang * 0.22) * math.cos(z * 0.35 - layer_idx * 0.4)
        wave = (1.0 - chosen_curl) * strand + chosen_curl * (0.4 * strand + 0.6 * braid)
        return wave * chosen_thick

    out_layer = goat.layer.subdivide_outer(layer_obj, min_spacing, displace)

    # Apply optional hair toolhead override on outer hair segments
    for seg in out_layer.get("toolpaths", []):
        if seg.get("kind") != goat.layer.OUTER_PERIMETER:
            continue
        mx = 0.5 * (seg["x0"] + seg["x1"]) - cx
        my = 0.5 * (seg["y0"] + seg["y1"]) - cy
        for zn in zones:
            if zn["tool"] is not None and zn["thick"] > 0.0 and _zone_weight(zn, mx, my, z_val) > 0.3:
                seg["tool"] = zn["tool"]
    return out_layer


goat.layer.register_hook(on_layer)

"""Multi-Filament & CMYK Mixer for GSlicer (`import goat`).

WHAT THIS PLUGIN DOES
--------------------
Demonstrates every multi-material control exposed to Python plugins in GSlicer:
  1. **Z-Band Toolhead Switching (`seg["tool"]` = 0..7):** Assign `T0`..`T7` by
     print height (for example: PLA base on `T0`, accent stripe on `T1`, top
     cap on `T2`).
  2. **Role-Based Toolhead Assignment (`seg["kind"]`):** Put soluble or
     breakaway supports (`goat.layer.SUPPORT`) on `T1`, or paint only the outer
     skin (`goat.layer.OUTER_PERIMETER`) in an accent filament while infill stays
     on `T0`.
  3. **Per-Tool Speed Override (`seg["speed_override"]`):** Slow down delicate
     or flexible filaments (TPU, PVA supports) on `T1`/`T2` without slowing
     the whole print.
  4. **CMYK Mixing Extruders (`seg["cmyk_mix"] = [c, m, y, k]`):** Blend 4-color
     filaments across Z height (RepRap `M567` / Marlin `M163`/`M164`).

HOW TO USE IT IN GSLICER
------------------------
1. Enable **Multi-Filament Controller** in `Settings -> Plugins`.
2. Select a dual- or multi-extruder printer (e.g. FlashForge Dreamer or
   Generic ToolChanger), or click **Generate Multi-Color Badge**.
3. Pick a **Multi-Filament Mode** (`Z-Bands (T0/T1/T2)`, `Support on T1`,
   `Accent Skin on T1`, or `CMYK Gradient Only`).
4. Optionally enable **CMYK Blend** and **Slow Support/Accent Speed**, then
   click **Slice**.

SEGMENT DICTIONARY SCHEMA (REFERENCE FOR AUTHORS & AI)
------------------------------------------------------
Inside ``on_layer(layer_obj, all_vals)``, each item in ``layer_obj["toolpaths"]``
is a dict::

    {
        "x0": 10.0, "y0": 12.0,
        "x1": 18.0, "y1": 12.0,
        "kind": goat.layer.OUTER_PERIMETER,  # 0=TRAVEL..7=PRIME_TOWER
        "tool": 0,                           # 0..7 -> T0..T7
        "speed_override": None,              # or float mm/s (e.g. 20.0)
        "cmyk_mix": None,                    # or [c, m, y, k] floats 0.0..1.0
    }
"""

import math
import goat

PLUGIN_ID = "multi_filament"

goat.plugin(
    PLUGIN_ID,
    "Multi-Filament Controller",
    "1.0.0",
    "Multi-extruder Z-bands, role tools, speed overrides, and CMYK blending",
)

goat.ui.select(
    "mode",
    "Multi-Filament Mode",
    ["Z-Bands (T0/T1/T2)", "Supports on T1", "Accent Outer Skin (T1)", "CMYK Only (T0)"],
    "Z-Bands (T0/T1/T2)",
)
goat.ui.slider("band1_z", "Band 1 -> T1 at Z (mm)", 1.0, 60.0, 0.5, 4.0)
goat.ui.slider("band2_z", "Band 2 -> T2 at Z (mm)", 2.0, 80.0, 0.5, 8.0)
goat.ui.select("num_tools", "Active Toolheads", ["2 (T0-T1)", "3 (T0-T2)", "4 (T0-T3)"], "2 (T0-T1)")

goat.ui.toggle("slow_secondary", "Slow T1+ Filaments", False)
goat.ui.slider("secondary_speed", "T1+ Speed Override (mm/s)", 5.0, 80.0, 5.0, 20.0)

goat.ui.toggle("enable_cmyk", "Also Apply CMYK Gradient", False)
goat.ui.color("cmyk_bottom", "Bottom CMYK Color", "#00aaff")
goat.ui.color("cmyk_top", "Top CMYK Color", "#ff3388")
goat.ui.slider("cmyk_height", "CMYK Blend Height (mm)", 2.0, 80.0, 1.0, 12.0)


def make_badge(_vals):
    """Build a stepped 3-tier calibration badge (12 mm tall) ideal for multi-filament tests."""
    m = goat.mesh.Mesh("multi_filament_badge")
    tiers = [
        (36.0, 24.0, 0.0, 4.0),   # Base tier: Z = 0..4 mm
        (28.0, 18.0, 4.0, 8.0),   # Mid tier:  Z = 4..8 mm
        (18.0, 12.0, 8.0, 12.0),  # Top tier:  Z = 8..12 mm
    ]
    for sx, sy, z0, z1 in tiers:
        hx, hy = sx * 0.5, sy * 0.5
        p000, p100, p110, p010 = (-hx, -hy, z0), (hx, -hy, z0), (hx, hy, z0), (-hx, hy, z0)
        p001, p101, p111, p011 = (-hx, -hy, z1), (hx, -hy, z1), (hx, hy, z1), (-hx, hy, z1)
        m.add_quad(p000, p010, p110, p100)
        m.add_quad(p001, p101, p111, p011)
        m.add_quad(p000, p100, p101, p001)
        m.add_quad(p100, p110, p111, p101)
        m.add_quad(p110, p010, p011, p111)
        m.add_quad(p010, p000, p001, p011)
    goat.mesh.submit(m, "multi_filament_badge")
    goat.toast("Loaded 12 mm 3-tier badge — click Slice to inspect tools")


goat.ui.button("btn_badge", "Generate Multi-Color Badge", make_badge)


def on_layer(layer_obj, all_vals):
    vals = all_vals.get(PLUGIN_ID, {})
    mode = str(vals.get("mode", "Z-Bands (T0/T1/T2)"))
    z = float(layer_obj.get("z", 0.0))
    b1 = float(vals.get("band1_z", 4.0))
    b2 = max(b1 + 0.5, float(vals.get("band2_z", 8.0)))
    max_tool = int(str(vals.get("num_tools", "2"))[0]) - 1  # 1, 2, or 3

    slow_sec = bool(vals.get("slow_secondary", False))
    sec_speed = max(5.0, float(vals.get("secondary_speed", 20.0)))

    use_cmyk = bool(vals.get("enable_cmyk", False)) or mode == "CMYK Only (T0)"
    mix = None
    if use_cmyk:
        c0 = goat.layer.hex_to_cmyk(vals.get("cmyk_bottom", "#00aaff"))
        c1 = goat.layer.hex_to_cmyk(vals.get("cmyk_top", "#ff3388"))
        max_z = max(1.0, float(vals.get("cmyk_height", 12.0)))
        t = min(1.0, max(0.0, z / max_z))
        mix = [c0[i] + (c1[i] - c0[i]) * t for i in range(4)]

    # Decide which tool Z-band falls in
    z_tool = 0
    if z >= b2 and max_tool >= 2:
        z_tool = 2
    elif z >= b1 and max_tool >= 1:
        z_tool = 1

    for seg in layer_obj.get("toolpaths", []):
        kind = seg.get("kind")
        if kind in (goat.layer.TRAVEL, goat.layer.PRIME_TOWER):
            continue

        if mode == "Z-Bands (T0/T1/T2)":
            tool = z_tool
        elif mode == "Supports on T1":
            tool = 1 if kind == goat.layer.SUPPORT else 0
        elif mode == "Accent Outer Skin (T1)":
            tool = 1 if kind == goat.layer.OUTER_PERIMETER else 0
        else:
            tool = 0

        seg["tool"] = min(max_tool, max(0, tool))
        if slow_sec and seg["tool"] > 0:
            seg["speed_override"] = sec_speed
        if mix is not None:
            seg["cmyk_mix"] = mix

    return layer_obj


goat.layer.register_hook(on_layer)

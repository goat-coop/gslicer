"""Meshy AI Bridge & Wavefront .OBJ Importer for GSlicer (`import goat`).

WHAT THIS PLUGIN DOES
--------------------
1. **Instant `.obj` Import (`goat.mesh.register_importer`):**
   Meshy AI (and Blender / ZBrush / TinkerCAD) often export Wavefront ``.obj``
   meshes. With this plugin enabled, you can drag-and-drop (or open) any
   ``.obj`` file straight onto GSlicer—Python parses vertices, normals, quads,
   and n-gons, scales the model to your chosen height, and loads it onto the
   build plate.
2. **Meshy AI Text-to-3D / Image-to-3D Workflow (via `gyard` vault):**
   For security, MicroPython plugins never embed raw Meshy API keys in client
   code. Instead, store your Meshy API key once in your ``gyard`` account
   (``PUT /api/secrets/meshy`` + ``PUT /api/services/meshy`` pointing to
   ``https://api.meshy.ai/openapi/v2/text-to-3d``) and forward prompts through
   ``POST /api/remote/meshy``. See the **Meshy AI Setup** notes below and
   ``docs/GOAT_SCRIPTING_GUIDE.md``.
3. **Offline Demo Figurine:**
   Click **Generate Demo AI Figurine** to test scaling, bed placement, and
   slicing immediately without a Meshy account or external file.

MESHY AI REMOTE SERVICE SETUP (ON GYARD / GOAT.COOP)
----------------------------------------------------
* Store secret: ``PUT /api/secrets/meshy`` with
  ``{"value": "msy_...", "allowed_services": ["meshy"]}``
* Store service: ``PUT /api/services/meshy`` with
  ``{"url": "https://api.meshy.ai/openapi/v2/text-to-3d", "secret": "meshy"}``
* Fetch generated ``.obj``/``.stl`` URL from Meshy's ``model_urls.obj`` or
  ``model_urls.stl`` field and drop it straight onto GSlicer!
"""

import math
import goat

PLUGIN_ID = "meshy_ai"

goat.plugin(
    PLUGIN_ID,
    "Meshy AI & .OBJ Loader",
    "1.0.0",
    "Import Meshy AI .obj meshes with auto-scaling + AI workflow presets",
)

goat.ui.slider("target_height", "Auto-Scale Height (mm, 0=keep)", 0.0, 140.0, 5.0, 45.0)
goat.ui.select(
    "meshy_style",
    "Meshy Art Style Preset",
    ["realistic", "sculpture", "pbr", "cartoon", "low-poly"],
    "sculpture",
)
goat.ui.select("meshy_polycount", "Target Polycount", ["5000", "15000", "30000"], "15000")
goat.ui.toggle("auto_rotate_z_up", "Convert Y-Up (.obj) -> Z-Up", True)


def _parse_obj_bytes(filename, data_bytes, vals):
    """Pure-Python Wavefront .OBJ parser supporting v/vt/vn faces and n-gons."""
    text = bytes(data_bytes).decode("utf-8", errors="replace")
    verts = []
    faces = []
    y_up = bool(vals.get("auto_rotate_z_up", True))

    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        tag = parts[0]
        if tag == "v" and len(parts) >= 4:
            x = float(parts[1])
            y = float(parts[2])
            z = float(parts[3])
            if y_up:
                # Standard .obj exports from Meshy / web tools use +Y up; convert to +Z up.
                verts.append((x, -z, y))
            else:
                verts.append((x, y, z))
        elif tag == "f" and len(parts) >= 4:
            idxs = []
            for tok in parts[1:]:
                vi_str = tok.split("/")[0]
                if not vi_str:
                    continue
                vi = int(vi_str)
                # .obj indices are 1-based (or negative from current vertex count)
                idx = (vi - 1) if vi > 0 else (len(verts) + vi)
                if 0 <= idx < len(verts):
                    idxs.append(idx)
            for k in range(1, len(idxs) - 1):
                faces.append((idxs[0], idxs[k], idxs[k + 1]))

    if not faces:
        raise ValueError("No faces found in .obj file: " + filename)

    # Optional uniform scale to target_height (mm) and drop Z min to 0
    min_x = min(v[0] for v in verts)
    max_x = max(v[0] for v in verts)
    min_y = min(v[1] for v in verts)
    max_y = max(v[1] for v in verts)
    min_z = min(v[2] for v in verts)
    max_z = max(v[2] for v in verts)

    cur_h = max(1e-5, max_z - min_z)
    target_h = float(vals.get("target_height", 45.0))
    scale = (target_h / cur_h) if target_h > 0.0 else 1.0
    cx = 0.5 * (min_x + max_x)
    cy = 0.5 * (min_y + max_y)

    mesh = goat.mesh.Mesh(filename)
    for i0, i1, i2 in faces:
        p0 = verts[i0]
        p1 = verts[i1]
        p2 = verts[i2]
        mesh.add_triangle(
            ((p0[0] - cx) * scale, (p0[1] - cy) * scale, (p0[2] - min_z) * scale),
            ((p1[0] - cx) * scale, (p1[1] - cy) * scale, (p1[2] - min_z) * scale),
            ((p2[0] - cx) * scale, (p2[1] - cy) * scale, (p2[2] - min_z) * scale),
        )
    return mesh


def import_obj(filename, data_bytes):
    vals = goat.ui.values(PLUGIN_ID)
    mesh = _parse_obj_bytes(filename, data_bytes, vals)
    goat.mesh.submit(mesh, filename)
    goat.toast("Imported Meshy .obj (" + str(mesh.triangle_count()) + " tris)")


goat.mesh.register_importer(".obj", import_obj)


def _sample_obj_text():
    """Tiny procedural crystal totem in Wavefront .obj format for instant testing."""
    lines = ["# Procedural crystal totem (.obj)"]
    rings = [
        (0.0, 10.0),
        (8.0, 12.0),
        (24.0, 9.5),
        (36.0, 11.0),
        (45.0, 1.5),
    ]
    segs = 8
    for y, r in rings:
        for s in range(segs):
            a = (2.0 * math.pi * s) / segs + (0.2 if y > 10 else 0.0)
            lines.append("v {:.4f} {:.4f} {:.4f}".format(r * math.cos(a), y, r * math.sin(a)))
    # Bottom center & top apex
    lines.append("v 0.0 0.0 0.0")
    lines.append("v 0.0 48.0 0.0")
    bot_c = len(rings) * segs + 1
    top_c = bot_c + 1
    # Bottom cap
    for s in range(segs):
        sn = (s + 1) % segs
        lines.append("f {} {} {}".format(bot_c, 1 + sn, 1 + s))
    # Side quads
    for ri in range(len(rings) - 1):
        b0 = ri * segs + 1
        b1 = (ri + 1) * segs + 1
        for s in range(segs):
            sn = (s + 1) % segs
            lines.append("f {} {} {} {}".format(b0 + s, b0 + sn, b1 + sn, b1 + s))
    # Top cap
    top_ring = (len(rings) - 1) * segs + 1
    for s in range(segs):
        sn = (s + 1) % segs
        lines.append("f {} {} {}".format(top_ring + s, top_ring + sn, top_c))
    return "\n".join(lines)


def build_demo_meshy_obj(vals):
    """Parse a sample .obj through the exact same Meshy importer pipeline."""
    obj_bytes = _sample_obj_text().encode("utf-8")
    mesh = _parse_obj_bytes("meshy_totem.obj", obj_bytes, vals)
    goat.mesh.submit(mesh, "meshy_totem.obj")
    goat.toast("Loaded demo .obj (" + str(mesh.triangle_count()) + " tris) — style=" + str(vals.get("meshy_style", "sculpture")))


def copy_meshy_payload(vals):
    """Log the ready-to-send gyard /api/remote/meshy JSON payload to browser console."""
    payload = {
        "mode": "preview",
        "prompt": "cute low-poly articulated desk goat figurine, clean manifold mesh",
        "art_style": str(vals.get("meshy_style", "sculpture")),
        "target_polycount": int(vals.get("meshy_polycount", "15000")),
        "topology": "triangle",
    }
    print("[meshy_ai] POST /api/remote/meshy payload:", payload)
    goat.toast("Logged Meshy v2 API payload to browser console (F12)")


goat.ui.button("btn_demo_meshy", "Generate Demo .OBJ Mesh", build_demo_meshy_obj)
goat.ui.button("btn_meshy_payload", "Log Meshy API Payload", copy_meshy_payload)

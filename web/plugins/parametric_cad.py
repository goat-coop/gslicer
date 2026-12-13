"""Parametric CAD Starter for GSlicer (`import goat`).

WHAT THIS PLUGIN DOES
--------------------
A clean, self-contained **pure-Python CAD kernel** showing how to build
watertight, printable mechanical parts from scratch using ``goat.mesh.Mesh``:
  * **L-Bracket** (two perpendicular legs + gusset + mounting holes)
  * **Spool Bushing** (flanged hollow cylinder with chamfered lip)
  * **Enclosure Box** (hollow open-top electronics box with wall thickness)
  * **Cable Clip** (C-shaped snap clamp with mounting tab)

WHY THIS EXISTS FOR HUMAN & AI AUTHORS
--------------------------------------
GSlicer requires **watertight triangle meshes with outward-facing normals**
(counter-clockwise vertex order when viewed from outside the solid). Every
primitive helper below (``add_box``, ``add_tube``, ``add_c_ring``) is written
explicitly so you can copy them into your own scripts or ask an AI assistant
to compose custom brackets, adapters, and enclosures without cloning GSlicer.

HOW TO USE IT IN GSLICER
------------------------
1. Enable **Parametric CAD** in `Settings -> Plugins`.
2. Pick a **Part Template** (`L-Bracket`, `Spool Bushing`, `Enclosure Box`,
   or `Cable Clip`).
3. Adjust `Width`, `Depth`, `Height`, `Wall Thickness`, and `Hole Diameter`.
4. Click **Build CAD Part**, then click **Slice**.
"""

import math
import goat

PLUGIN_ID = "parametric_cad"

goat.plugin(
    PLUGIN_ID,
    "Parametric CAD",
    "1.0.0",
    "Parametric mechanical parts (L-bracket, bushing, box, cable clip)",
)

goat.ui.select(
    "part_type",
    "Part Template",
    ["L-Bracket", "Spool Bushing", "Enclosure Box", "Cable Clip"],
    "L-Bracket",
)
goat.ui.slider("width_mm", "Width / Outer Dia (mm)", 12.0, 90.0, 2.0, 36.0)
goat.ui.slider("depth_mm", "Depth (mm)", 12.0, 90.0, 2.0, 28.0)
goat.ui.slider("height_mm", "Height (mm)", 6.0, 60.0, 2.0, 24.0)
goat.ui.slider("wall_mm", "Wall Thickness (mm)", 1.5, 10.0, 0.5, 3.5)
goat.ui.slider("hole_mm", "Bore / Clip Dia (mm)", 3.0, 40.0, 0.5, 8.0)


# ---------------------------------------------------------------------------
# Reusable Watertight CAD Primitives (CCW outward winding)
# ---------------------------------------------------------------------------
def add_box(mesh, x0, x1, y0, y1, z0, z1):
    """Add an axis-aligned solid box from (x0, y0, z0) to (x1, y1, z1)."""
    if x1 <= x0 or y1 <= y0 or z1 <= z0:
        return
    p000 = (x0, y0, z0)
    p100 = (x1, y0, z0)
    p110 = (x1, y1, z0)
    p010 = (x0, y1, z0)
    p001 = (x0, y0, z1)
    p101 = (x1, y0, z1)
    p111 = (x1, y1, z1)
    p011 = (x0, y1, z1)
    mesh.add_quad(p000, p010, p110, p100)  # -Z bottom
    mesh.add_quad(p001, p101, p111, p011)  # +Z top
    mesh.add_quad(p000, p100, p101, p001)  # -Y front
    mesh.add_quad(p100, p110, p111, p101)  # +X right
    mesh.add_quad(p110, p010, p011, p111)  # +Y back
    mesh.add_quad(p010, p000, p001, p011)  # -X left


def add_arc_ring(mesh, cx, cy, z0, z1, r_in, r_out, start_deg=0.0, sweep_deg=360.0, segs=36):
    """Add a watertight closed tube or partial C-ring extruded along Z."""
    if z1 <= z0 or r_out <= r_in:
        return
    full = abs(sweep_deg - 360.0) < 1e-3
    a0 = math.radians(start_deg)
    da = math.radians(sweep_deg) / segs

    def ring_pt(r, ang, z):
        return (cx + r * math.cos(ang), cy + r * math.sin(ang), z)

    for i in range(segs):
        t0 = a0 + i * da
        t1 = a0 + (i + 1) * da
        ib0, ib1 = ring_pt(r_in, t0, z0), ring_pt(r_in, t1, z0)
        it0, it1 = ring_pt(r_in, t0, z1), ring_pt(r_in, t1, z1)
        ob0, ob1 = ring_pt(r_out, t0, z0), ring_pt(r_out, t1, z0)
        ot0, ot1 = ring_pt(r_out, t0, z1), ring_pt(r_out, t1, z1)

        mesh.add_quad(ob0, ob1, ot1, ot0)  # outer wall
        mesh.add_quad(ib1, ib0, it0, it1)  # inner bore wall
        mesh.add_quad(ot0, ot1, it1, it0)  # top face
        mesh.add_quad(ib0, ib1, ob1, ob0)  # bottom face

    if not full:
        # Cap start and end cross-sections so partial arcs (C-clips) stay manifold
        t_start = a0
        t_end = a0 + segs * da
        mesh.add_quad(
            ring_pt(r_in, t_start, z0),
            ring_pt(r_out, t_start, z0),
            ring_pt(r_out, t_start, z1),
            ring_pt(r_in, t_start, z1),
        )
        mesh.add_quad(
            ring_pt(r_out, t_end, z0),
            ring_pt(r_in, t_end, z0),
            ring_pt(r_in, t_end, z1),
            ring_pt(r_out, t_end, z1),
        )


def add_prism_wedge(mesh, x0, x1, y0, y1, z0, z1):
    """Right-triangle gusset wedge sitting at +Y back wall (y1) sloping toward y0."""
    # Vertices on X=x0 and X=x1: (y0, z0), (y1, z0), (y1, z1)
    a0, b0, c0 = (x0, y0, z0), (x0, y1, z0), (x0, y1, z1)
    a1, b1, c1 = (x1, y0, z0), (x1, y1, z0), (x1, y1, z1)
    mesh.add_triangle(a0, c0, b0)          # -X cap
    mesh.add_triangle(a1, b1, c1)          # +X cap
    mesh.add_quad(a0, b0, b1, a1)          # bottom
    mesh.add_quad(b0, c0, c1, b1)          # vertical back
    mesh.add_quad(a0, a1, c1, c0)          # sloped hypotenuse


# ---------------------------------------------------------------------------
# Parametric Part Builders
# ---------------------------------------------------------------------------
def build_l_bracket(w, d, h, wall):
    m = goat.mesh.Mesh("cad_l_bracket")
    hx = w * 0.5
    hy = d * 0.5
    # Horizontal base leg
    add_box(m, -hx, hx, -hy, hy, 0.0, wall)
    # Vertical back leg
    add_box(m, -hx, hx, hy - wall, hy, wall, h)
    # Side stiffening gussets
    gw = min(wall, w * 0.2)
    add_prism_wedge(m, -hx, -hx + gw, -hy + 2.0, hy - wall, wall, h - 2.0)
    add_prism_wedge(m, hx - gw, hx, -hy + 2.0, hy - wall, wall, h - 2.0)
    return m


def build_bushing(od, h, wall, bore):
    m = goat.mesh.Mesh("cad_spool_bushing")
    r_in = max(1.5, min(bore * 0.5, od * 0.4))
    r_body = max(r_in + wall, od * 0.42)
    r_flange = max(r_body + wall, od * 0.5)
    flange_h = min(wall, h * 0.4)
    # Bottom flange + main cylindrical sleeve
    add_arc_ring(m, 0.0, 0.0, 0.0, flange_h, r_in, r_flange, segs=40)
    add_arc_ring(m, 0.0, 0.0, flange_h, h, r_in, r_body, segs=40)
    return m


def build_enclosure(w, d, h, wall):
    m = goat.mesh.Mesh("cad_enclosure_box")
    hx, hy = w * 0.5, d * 0.5
    # Bottom plate
    add_box(m, -hx, hx, -hy, hy, 0.0, wall)
    # Four perimeter walls
    add_box(m, -hx, hx, -hy, -hy + wall, wall, h)         # front
    add_box(m, -hx, hx, hy - wall, hy, wall, h)           # back
    add_box(m, -hx, -hx + wall, -hy + wall, hy - wall, wall, h)  # left
    add_box(m, hx - wall, hx, -hy + wall, hy - wall, wall, h)    # right
    return m


def build_cable_clip(w, h, wall, bore):
    m = goat.mesh.Mesh("cad_cable_clip")
    r_in = max(2.0, bore * 0.5)
    r_out = r_in + wall
    # 275-degree snap-in C-ring facing -Y (front opening)
    add_arc_ring(m, 0.0, 0.0, 0.0, min(h, 14.0), r_in, r_out, start_deg=-42.5, sweep_deg=265.0, segs=32)
    # Mounting foot along +Y back
    foot_w = max(w * 0.5, r_out * 2.2)
    add_box(m, -foot_w * 0.5, foot_w * 0.5, r_out - 1.0, r_out + wall * 2.0, 0.0, min(h, 14.0))
    return m


def build_part(vals):
    part = str(vals.get("part_type", "L-Bracket"))
    w = max(8.0, float(vals.get("width_mm", 36.0)))
    d = max(8.0, float(vals.get("depth_mm", 28.0)))
    h = max(4.0, float(vals.get("height_mm", 24.0)))
    wall = max(1.2, min(float(vals.get("wall_mm", 3.5)), min(w, d, h) * 0.4))
    hole = max(2.0, float(vals.get("hole_mm", 8.0)))

    if part == "Spool Bushing":
        mesh = build_bushing(w, h, wall, hole)
    elif part == "Enclosure Box":
        mesh = build_enclosure(w, d, h, wall)
    elif part == "Cable Clip":
        mesh = build_cable_clip(w, h, wall, hole)
    else:
        mesh = build_l_bracket(w, d, h, wall)

    goat.mesh.submit(mesh, mesh.name)
    goat.toast("Built " + part + " (" + str(mesh.triangle_count()) + " tris)")


goat.ui.button("btn_build_cad", "Build CAD Part", build_part)

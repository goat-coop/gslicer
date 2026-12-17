"""GSlicer MicroPython SDK (`import goat`).

Compiled into `micropython.wasm` and paired in lockstep with `gslicer.wasm`.
"""

import array
import io
import json
import math
import struct
import sys
import _goat_c


def abi_version():
    return _goat_c.abi_version()


def toast(message, is_error=False):
    _goat_c.toast(str(message), bool(is_error))


def apply_settings(overrides):
    if overrides is None:
        return _goat_c.apply_settings_json("{}")
    return _goat_c.apply_settings_json(json.dumps(overrides))


def drool():
    """Return active material drool tendency in [0.0, 1.0] (e.g. PET-G=0.85, PLA=0.35)."""
    return float(_goat_c.drool_level())


def max_unwiped_travel_mm():
    """Return max open-air travel distance (mm) before a wipe is recommended."""
    d = min(0.95, max(0.0, drool()))
    return max(2.0, (1.0 - d) * 20.0)


class _Registry:
    def __init__(self):
        self.reset()

    def reset(self):
        self.plugins = {}
        self.active_plugin = "default"
        self.panels = []
        self.actions = {}
        self.importers = {}
        self.layer_hooks = []
        self.sources = {}

    def ensure_panel(self, pid, title=None):
        for p in self.panels:
            if p["id"] == pid:
                return p
        p = {"id": pid, "plugin": self.active_plugin, "title": title or pid, "controls": []}
        self.panels.append(p)
        return p


_REG = _Registry()


def plugin(plugin_id, name, version="0.1.0", description=""):
    _REG.active_plugin = plugin_id
    _REG.plugins[plugin_id] = {
        "id": plugin_id,
        "name": name,
        "version": version,
        "description": description,
    }


class _UiApi:
    def _panel_for(self, panel_id):
        pid = panel_id or _REG.active_plugin
        meta = _REG.plugins.get(pid)
        title = meta["name"] if meta else pid
        return _REG.ensure_panel(pid, title)

    def panel(self, panel_id, title=None):
        return _REG.ensure_panel(panel_id, title)

    def slider(self, ctrl_id, label, min_val=0.0, max_val=1.0, step=0.1, default=0.5, panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "slider",
            "id": ctrl_id,
            "label": label,
            "min": min_val,
            "max": max_val,
            "step": step,
            "default": default,
        })

    def number(self, ctrl_id, label, min_val=0.0, max_val=100.0, step=0.1, default=0.0, panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "number",
            "id": ctrl_id,
            "label": label,
            "min": min_val,
            "max": max_val,
            "step": step,
            "default": default,
        })

    def toggle(self, ctrl_id, label, default=False, panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "toggle",
            "id": ctrl_id,
            "label": label,
            "default": bool(default),
        })

    def select(self, ctrl_id, label, options, default=None, panel_id=None):
        p = self._panel_for(panel_id)
        opts = [str(o) for o in options]
        p["controls"].append({
            "type": "select",
            "id": ctrl_id,
            "label": label,
            "options": opts,
            "default": default if default is not None else (opts[0] if opts else ""),
        })

    def color(self, ctrl_id, label, default="#00ffff", panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "color",
            "id": ctrl_id,
            "label": label,
            "default": default,
        })

    def file(self, ctrl_id, label, accept="*/*", panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "file",
            "id": ctrl_id,
            "label": label,
            "accept": accept,
        })

    def button(self, ctrl_id, label, on_click, panel_id=None):
        p = self._panel_for(panel_id)
        p["controls"].append({
            "type": "button",
            "id": ctrl_id,
            "label": label,
        })
        _REG.actions[(p["plugin"], ctrl_id)] = on_click

    def flush(self):
        return _goat_c.ui_register(json.dumps(_REG.panels))

    def values(self, plugin_id=None):
        raw = _goat_c.ui_get_values_json()
        data = json.loads(raw) if raw else {}
        if plugin_id is None:
            return data
        return data.get(plugin_id, {})


ui = _UiApi()


class Mesh:
    def __init__(self, name="script_mesh"):
        self.name = name
        self._floats = array.array("f")

    def add_triangle(self, p0, p1, p2):
        f = self._floats
        f.append(float(p0[0])); f.append(float(p0[1])); f.append(float(p0[2]))
        f.append(float(p1[0])); f.append(float(p1[1])); f.append(float(p1[2]))
        f.append(float(p2[0])); f.append(float(p2[1])); f.append(float(p2[2]))
        return self

    def add_quad(self, a, b, c, d):
        self.add_triangle(a, b, c)
        self.add_triangle(a, c, d)
        return self

    @classmethod
    def box(cls, sx=20.0, sy=20.0, sz=20.0, name="cube"):
        m = cls(name)
        hx = sx * 0.5
        hy = sy * 0.5
        p000 = (-hx, -hy, 0.0)
        p100 = (hx, -hy, 0.0)
        p110 = (hx, hy, 0.0)
        p010 = (-hx, hy, 0.0)
        p001 = (-hx, -hy, sz)
        p101 = (hx, -hy, sz)
        p111 = (hx, hy, sz)
        p011 = (-hx, hy, sz)
        m.add_quad(p000, p010, p110, p100)  # bottom
        m.add_quad(p001, p101, p111, p011)  # top
        m.add_quad(p000, p100, p101, p001)  # front
        m.add_quad(p100, p110, p111, p101)  # right
        m.add_quad(p110, p010, p011, p111)  # back
        m.add_quad(p010, p000, p001, p011)  # left
        return m

    @classmethod
    def cylinder(cls, radius=10.0, height=20.0, segments=32, name="cylinder"):
        m = cls(name)
        step = (2.0 * math.pi) / max(3, segments)
        bc = (0.0, 0.0, 0.0)
        tc = (0.0, 0.0, height)
        for i in range(max(3, segments)):
            a0 = i * step
            a1 = (i + 1) * step
            b0 = (radius * math.cos(a0), radius * math.sin(a0), 0.0)
            b1 = (radius * math.cos(a1), radius * math.sin(a1), 0.0)
            t0 = (b0[0], b0[1], height)
            t1 = (b1[0], b1[1], height)
            m.add_triangle(bc, b1, b0)
            m.add_triangle(tc, t0, t1)
            m.add_quad(b0, b1, t1, t0)
        return m

    @classmethod
    def parse_binary_stl(cls, data, name="stl_mesh"):
        if len(data) < 84:
            raise ValueError("STL too short")
        count = struct.unpack_from("<I", data, 80)[0]
        expected = 84 + count * 50
        if len(data) < expected:
            raise ValueError("Truncated binary STL")
        m = cls(name)
        off = 84
        for _ in range(count):
            vals = struct.unpack_from("<12f", data, off)
            m.add_triangle(vals[3:6], vals[6:9], vals[9:12])
            off += 50
        return m

    @classmethod
    def parse_ascii_stl(cls, text, name="stl_mesh"):
        m = cls(name)
        verts = []
        for line in text.splitlines():
            s = line.strip()
            if s.startswith("vertex "):
                parts = s.split()
                if len(parts) >= 4:
                    verts.append((float(parts[1]), float(parts[2]), float(parts[3])))
                    if len(verts) == 3:
                        m.add_triangle(verts[0], verts[1], verts[2])
                        verts.clear()
        if not m._floats:
            raise ValueError("No vertices found in ASCII STL")
        return m

    def triangle_count(self):
        return len(self._floats) // 9

    def to_f32_array(self):
        return self._floats


class _MeshApi:
    Mesh = Mesh

    def submit(self, mesh_obj, name=None, tools=None):
        arr = mesh_obj.to_f32_array() if isinstance(mesh_obj, Mesh) else mesh_obj
        mname = name or getattr(mesh_obj, "name", "script_mesh")
        if tools is not None:
            rc = _goat_c.load_triangles_tools_f32(mname, arr, tools)
        else:
            rc = _goat_c.load_triangles_f32(mname, arr)
        if rc != 0:
            raise RuntimeError("gslicer failed to load script triangles")
        return rc

    def register_importer(self, ext, fn):
        norm = ext.lower()
        if not norm.startswith("."):
            norm = "." + norm
        _REG.importers[norm] = fn


mesh = _MeshApi()


class _LayerApi:
    TRAVEL = 0
    SKIRT = 1
    PERIMETER = 2
    OUTER_PERIMETER = 3
    INFILL = 4
    SOLID_INFILL = 5
    SUPPORT = 6
    PRIME_TOWER = 7

    def register_hook(self, fn):
        _REG.layer_hooks.append(fn)

    def cmyk_from_rgb(self, r, g, b):
        rf = max(0.0, min(1.0, r / 255.0))
        gf = max(0.0, min(1.0, g / 255.0))
        bf = max(0.0, min(1.0, b / 255.0))
        k = 1.0 - max(rf, gf, bf)
        if k >= 0.9999:
            return [0.0, 0.0, 0.0, 1.0]
        inv = 1.0 - k
        return [(1.0 - rf - k) / inv, (1.0 - gf - k) / inv, (1.0 - bf - k) / inv, k]

    def hex_to_cmyk(self, hex_str):
        s = hex_str.strip().lstrip("#")
        if len(s) != 6:
            return [0.0, 0.0, 0.0, 1.0]
        return self.cmyk_from_rgb(int(s[0:2], 16), int(s[2:4], 16), int(s[4:6], 16))

    def subdivide_outer(self, layer_dict, point_dist, displace_fn):
        if point_dist <= 0.0:
            return layer_dict
        out = []
        z = layer_dict.get("z", 0.0)
        layer_idx = layer_dict.get("index", 0)
        for seg_idx, seg in enumerate(layer_dict.get("toolpaths", [])):
            if seg.get("kind") != self.OUTER_PERIMETER:
                out.append(seg)
                continue
            x0, y0 = seg["x0"], seg["y0"]
            x1, y1 = seg["x1"], seg["y1"]
            dx, dy = x1 - x0, y1 - y0
            dist = math.sqrt(dx * dx + dy * dy)
            if dist <= point_dist * 0.5 or dist <= 1e-6:
                out.append(seg)
                continue
            nx, ny = -dy / dist, dx / dist
            steps = max(1, int(math.ceil(dist / point_dist)))
            px, py = x0, y0
            for k in range(1, steps + 1):
                if k == steps:
                    qx, qy = x1, y1
                else:
                    u = k / steps
                    bx = x0 + dx * u
                    by = y0 + dy * u
                    off = float(displace_fn(layer_idx, z, seg_idx, k, bx, by, nx, ny))
                    qx = bx + nx * off
                    qy = by + ny * off
                new_seg = dict(seg)
                new_seg["x0"], new_seg["y0"] = px, py
                new_seg["x1"], new_seg["y1"] = qx, qy
                out.append(new_seg)
                px, py = qx, qy
        layer_dict["toolpaths"] = out
        return layer_dict


layer = _LayerApi()


class _StoreApi:
    def get(self, key, default=None):
        v = _goat_c.store_get(str(key))
        return default if v is None else v

    def set(self, key, value):
        return _goat_c.store_set(str(key), str(value))


store = _StoreApi()


_LAST_ERROR = None


def _last_error_json():
    return json.dumps(_LAST_ERROR) if _LAST_ERROR else ""


def _record_error(exc, default_file=None):
    global _LAST_ERROR
    buf = io.StringIO()
    sys.print_exception(exc, buf)
    tb = buf.getvalue()
    fname = default_file or "<tool>"
    lineno = getattr(exc, "lineno", None)
    col = getattr(exc, "offset", None)
    if hasattr(exc, "args") and len(exc.args) >= 2 and isinstance(exc.args[1], tuple):
        loc = exc.args[1]
        if len(loc) >= 1 and loc[0]:
            fname = loc[0]
        if len(loc) >= 2 and loc[1]:
            lineno = loc[1]
        if len(loc) >= 3 and loc[2]:
            col = loc[2]
    for line in tb.splitlines():
        s = line.strip()
        if s.startswith('File "') and '", line ' in s:
            try:
                q1 = s.index('"', 6)
                f_part = s[6:q1]
                rest = s[q1 + 8:]
                n_str = ""
                for ch in rest:
                    if ch.isdigit():
                        n_str += ch
                    else:
                        break
                if f_part:
                    fname = f_part
                if n_str:
                    lineno = int(n_str)
            except Exception:
                pass
    header = fname
    if lineno:
        header += ":" + str(lineno)
        if col:
            header += ":" + str(col)
    err_line = tb.strip().splitlines()[-1] if tb.strip() else str(exc)
    out = [header + ": " + err_line]
    src_lines = _REG.sources.get(fname)
    if src_lines and lineno and 1 <= lineno <= len(src_lines):
        src = src_lines[lineno - 1]
        ln_s = str(lineno)
        pad = " " * len(ln_s)
        out.append("  " + ln_s + " | " + src)
        if col and col >= 1:
            out.append("  " + pad + " | " + (" " * (col - 1)) + "^")
    out.append(tb.rstrip())
    _LAST_ERROR = {
        "file": fname,
        "line": lineno,
        "col": col,
        "message": err_line,
        "formatted": "\n".join(out),
    }


def _reset_registry():
    global _LAST_ERROR
    _LAST_ERROR = None
    _REG.reset()


def _exec_plugin(plugin_id, code, filename=None):
    global _LAST_ERROR
    _LAST_ERROR = None
    fname = filename or (plugin_id + ".py")
    _REG.active_plugin = plugin_id
    _REG.sources[fname] = code.splitlines()
    ns = {"goat": __import__("goat"), "__name__": "goat_tool_" + plugin_id}
    try:
        compiled = compile(code, fname, "exec")
        exec(compiled, ns, ns)
        ui.flush()
    except Exception as exc:
        _record_error(exc, fname)
        raise


def _trigger_action(plugin_id, ctrl_id):
    global _LAST_ERROR
    _LAST_ERROR = None
    fn = _REG.actions.get((plugin_id, ctrl_id))
    if fn is None:
        return False
    try:
        fn(ui.values(plugin_id))
        return True
    except Exception as exc:
        _record_error(exc, plugin_id + ".py")
        raise


def _has_importer(filename):
    low = filename.lower()
    for ext in _REG.importers:
        if low.endswith(ext):
            return True
    return False


def _run_importer(filename, data_bytes=None):
    global _LAST_ERROR
    _LAST_ERROR = None
    if data_bytes is None:
        data_bytes = _goat_c.take_pending_file_bytes()
    low = filename.lower()
    for ext, fn in _REG.importers.items():
        if low.endswith(ext):
            try:
                fn(filename, data_bytes)
                return True
            except Exception as exc:
                _record_error(exc, filename)
                raise
    return False


def _run_layer_hooks(layer_count):
    global _LAST_ERROR
    _LAST_ERROR = None
    if not _REG.layer_hooks or layer_count <= 0:
        return False
    all_vals = ui.values()
    modified = False
    try:
        for idx in range(layer_count):
            raw = _goat_c.export_layer_json(idx)
            if not raw:
                continue
            layer_obj = json.loads(raw)
            for fn in _REG.layer_hooks:
                res = fn(layer_obj, all_vals)
                if isinstance(res, dict):
                    layer_obj = res
            _goat_c.import_layer_json(idx, json.dumps(layer_obj))
            modified = True
        if modified:
            _goat_c.repackage()
        return modified
    except Exception as exc:
        _record_error(exc)
        raise

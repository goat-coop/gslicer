import math
import goat

goat.plugin("fuzzy_waves", "Fuzzy Waves", "0.1.0", "Procedural demo cube + sinusoidal fuzzy outer walls")

goat.ui.slider("cube_size", "Cube Size (mm)", 8.0, 40.0, 1.0, 20.0)
goat.ui.slider("thickness", "Fuzzy Amplitude (mm)", 0.0, 1.0, 0.05, 0.30)
goat.ui.slider("point_dist", "Point Spacing (mm)", 0.3, 3.0, 0.1, 0.8)
goat.ui.slider("wave_freq", "Wave Frequency", 0.2, 3.0, 0.1, 1.0)


def make_cube(vals):
    s = float(vals.get("cube_size", 20.0))
    m = goat.mesh.Mesh.box(s, s, s, "fuzzy_wave_cube")
    goat.mesh.submit(m, "fuzzy_wave_cube")
    goat.toast("Generated " + str(s) + "mm cube")


goat.ui.button("btn_make_cube", "Generate Demo Cube", make_cube)


def on_layer(layer_obj, all_vals):
    vals = all_vals.get("fuzzy_waves", {})
    amp = float(vals.get("thickness", 0.30))
    pdist = float(vals.get("point_dist", 0.8))
    freq = float(vals.get("wave_freq", 1.0))
    if amp <= 0.0:
        return layer_obj

    def displace(layer_idx, z, seg_idx, k, x, y, nx, ny):
        phase = z * freq + (x + y) * 0.45 + seg_idx * 0.7 + k * 0.35
        jitter = math.sin(phase) * 0.65 + math.cos(phase * 2.3 + layer_idx) * 0.35
        return jitter * amp

    return goat.layer.subdivide_outer(layer_obj, pdist, displace)


goat.layer.register_hook(on_layer)

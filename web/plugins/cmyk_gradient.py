import goat

goat.plugin("cmyk_gradient", "CMYK Z-Gradient", "0.1.0", "Per-layer CMYK filament blend across Z height")

goat.ui.color("start_color", "Bottom Color", "#00ffff")
goat.ui.color("end_color", "Top Color", "#ff00aa")
goat.ui.slider("max_z", "Gradient Height (mm)", 2.0, 60.0, 1.0, 20.0)


def on_layer(layer_obj, all_vals):
    vals = all_vals.get("cmyk_gradient", {})
    c0 = goat.layer.hex_to_cmyk(vals.get("start_color", "#00ffff"))
    c1 = goat.layer.hex_to_cmyk(vals.get("end_color", "#ff00aa"))
    max_z = max(0.5, float(vals.get("max_z", 20.0)))
    t = min(1.0, max(0.0, float(layer_obj.get("z", 0.0)) / max_z))
    mix = [c0[i] + (c1[i] - c0[i]) * t for i in range(4)]
    for seg in layer_obj.get("toolpaths", []):
        if seg.get("kind") != goat.layer.TRAVEL:
            seg["cmyk_mix"] = mix
    return layer_obj


goat.layer.register_hook(on_layer)

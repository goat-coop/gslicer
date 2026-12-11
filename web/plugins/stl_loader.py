import goat

goat.plugin("stl_loader", "Python STL Loader", "0.1.0", "Parses binary/ASCII STL in MicroPython")


def load_stl(filename, data_bytes):
    if len(data_bytes) >= 84 and not data_bytes[:5].lower() == b"solid":
        mesh = goat.mesh.Mesh.parse_binary_stl(data_bytes, filename)
    else:
        try:
            text = bytes(data_bytes).decode("utf-8")
            mesh = goat.mesh.Mesh.parse_ascii_stl(text, filename)
        except Exception:
            mesh = goat.mesh.Mesh.parse_binary_stl(data_bytes, filename)
    goat.mesh.submit(mesh, filename)
    goat.toast("Python STL Loader: " + str(mesh.triangle_count()) + " tris")


goat.mesh.register_importer(".stl", load_stl)

[indent=4]

uses GLib
uses Gee
uses GSlicer

init : int
    tmp : string? = null
    stl_path : string? = null
    gcode_path : string? = null
    ok : bool = true

    try
        tmp = DirUtils.make_tmp("gslicer-core-test-XXXXXX")
        stl_path = Path.build_filename((!) tmp, "cube.stl")
        gcode_path = Path.build_filename((!) tmp, "cube.gcode")

        // Geometry + Binary STL Round-Trip + Bed Centering
        var cube = StlParser.build_unit_cube(20.0)
        var stl_bytes = StlParser.write_binary_bytes(cube)
        FileUtils.set_data((!) stl_path, stl_bytes)

        var loaded = StlParser.load_file((!) stl_path)
        assert(loaded.triangle_count() == 12)
        assert(loaded.bounds().size().approx_eq(Vec3(20.0, 20.0, 20.0)))

        loaded.center_on_bed(150.0, 150.0)
        var centered = loaded.bounds()
        assert(centered.valid)
        assert(centered.min.approx_eq(Vec3(65.0, 65.0, 0.0)))
        assert(centered.max.approx_eq(Vec3(85.0, 85.0, 20.0)))

        var vbuf = loaded.to_vertex_normal_buffer()
        assert(vbuf.length == 12 * 18)
        for var v in vbuf
            assert(((double) v).is_finite())

        // ASCII STL Parsing + Bounds
        var ascii_stl = (
            "solid tetra\n" +
            "  facet normal 0 0 -1\n" +
            "    outer loop\n" +
            "      vertex 0 0 0\n" +
            "      vertex 0 10 0\n" +
            "      vertex 10 0 0\n" +
            "    endloop\n" +
            "  endfacet\n" +
            "  facet normal 0 -1 0\n" +
            "    outer loop\n" +
            "      vertex 0 0 0\n" +
            "      vertex 10 0 0\n" +
            "      vertex 0 0 10\n" +
            "    endloop\n" +
            "  endfacet\n" +
            "  facet normal -1 0 0\n" +
            "    outer loop\n" +
            "      vertex 0 0 0\n" +
            "      vertex 0 0 10\n" +
            "      vertex 0 10 0\n" +
            "    endloop\n" +
            "  endfacet\n" +
            "  facet normal 0.57735 0.57735 0.57735\n" +
            "    outer loop\n" +
            "      vertex 10 0 0\n" +
            "      vertex 0 10 0\n" +
            "      vertex 0 0 10\n" +
            "    endloop\n" +
            "  endfacet\n" +
            "endsolid tetra\n"
        )
        var ascii_mesh = StlParser.parse_bytes(ascii_stl.data, "tetra.stl")
        assert(ascii_mesh.triangle_count() == 4)
        var ab = ascii_mesh.bounds()
        assert(ab.valid)
        assert(ab.min.approx_eq(Vec3(0.0, 0.0, 0.0)))
        assert(ab.max.approx_eq(Vec3(10.0, 10.0, 10.0)))

        // CameraState Integration
        var cam = new CameraState(150.0, 150.0)
        cam.orbit(45.0, -20.0)
        cam.orbit(0.0, 10000.0)
        assert(cam.pitch >= -1.50 and cam.pitch <= 1.50)
        cam.orbit(0.0, -20000.0)
        assert(cam.pitch >= -1.50 and cam.pitch <= 1.50)

        cam.pan(15.0, -10.0)
        cam.zoom(-2.0)
        assert(cam.distance >= 10.0 and cam.distance <= 1500.0)
        cam.zoom(-1000.0)
        assert(cam.distance >= 10.0 and cam.distance <= 1500.0)
        cam.zoom(1000.0)
        assert(cam.distance >= 10.0 and cam.distance <= 1500.0)

        var mvp = cam.mvp_matrix(16.0 / 9.0)
        assert(mvp.length == 16)
        for var mv in mvp
            assert(((double) mv).is_finite())

        // Settings + Slicer + G-Code Full Pipeline
        var profile = new PrinterProfile()
        var settings = new SliceSettings()
        settings.layer_height = 0.2
        settings.first_layer_height = 0.2
        settings.perimeters = 2
        settings.infill_percent = 20
        assert(profile.validate())
        assert(settings.validate())

        var layers = Slicer.slice_mesh(loaded, settings)
        assert(layers.size == 100)

        var layer0 = layers.get(0)
        assert(layer0.contours.size >= 1)
        assert(layer0.perimeters.size >= 2)
        assert(layer0.infill.size > 0)
        assert(layer0.toolpaths.size > 0)
        assert(layer0.to_line_buffer().length == layer0.toolpaths.size * 12)

        var gcode = GCodeEmitter.emit(layers, profile, settings)
        GCodeEmitter.write_file((!) gcode_path, gcode)

        read_back : string = ""
        FileUtils.get_contents((!) gcode_path, out read_back)
        assert(read_back.contains("G21"))
        assert(read_back.contains("G90"))
        assert(read_back.contains("M83"))
        assert(read_back.contains("G28"))
        assert(read_back.contains(";LAYER:0"))
        assert(read_back.contains(";LAYER:99"))
        assert(read_back.contains("G1 X"))
        assert(read_back.contains("M104 S0"))
        assert(read_back.contains("M84"))
        assert(GCodeEmitter.estimate_filament_mm(read_back) > 100.0)
    except e : GLib.Error
        printerr("FAIL: %s\n", e.message)
        ok = false
    finally
        if stl_path != null and FileUtils.test((!) stl_path, FileTest.EXISTS)
            FileUtils.unlink((!) stl_path)
        if gcode_path != null and FileUtils.test((!) gcode_path, FileTest.EXISTS)
            FileUtils.unlink((!) gcode_path)
        if tmp != null and FileUtils.test((!) tmp, FileTest.IS_DIR)
            DirUtils.remove((!) tmp)

    if not ok
        return 1

    print("PASS: core pipeline integration test")
    return 0

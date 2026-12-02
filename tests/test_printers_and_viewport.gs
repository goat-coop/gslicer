[indent=4]

uses GLib
uses Gee
uses GSlicer

init : int
    if args.length < 3
        printerr("Usage: %s <project-source-root> <flashforge-plugin.so>\n", args[0])
        return 1

    var src_root = args[1]
    var plugin_path = args[2]
    tmp : string? = null
    cfg_path : string? = null
    ok : bool = true

    try
        DriverRegistry.get_default().load_plugin_file(plugin_path)

        tmp = DirUtils.make_tmp("gslicer-printers-vp-XXXXXX")
        cfg_path = Path.build_filename((!) tmp, "printers.ini")

        // 1. Supported models populated by dynamically loaded FlashForge driver
        var models = PrinterStore.supported_models()
        assert(models.size == 1)
        assert(models.get(0).model_id == "flashforge-adventurer-3-lite")

        // 2. Multi-printer CRUD + INI persistence
        var store = new PrinterStore((!) cfg_path)
        assert(store.printers.size == 1)
        var p1 = store.get_active_printer()
        assert(p1.id == "adventurer-3-lite")
        assert(p1.driver_id == "flashforge")
        assert(p1.uses_center_origin())

        var p2 = PrinterStore.create_from_model(
            "flashforge-adventurer-3-lite",
            "",
            "Workshop Adv3",
            "192.168.1.55",
            8899)
        p2.hotend_temp = 215
        p2.bed_temp = 70
        var id2 = store.add_printer(p2)
        assert(id2 == "workshop-adv3")
        assert(store.printers.size == 2)

        var p3 = PrinterStore.create_from_model(
            "adventurer-3-lite",
            "",
            "Workshop Adv3",
            "192.168.1.56",
            8899)
        var id3 = store.add_printer(p3)
        assert(id3 == "workshop-adv3-2")
        assert(store.printers.size == 3)

        assert(store.set_active_printer(id2))
        store.save()

        var reloaded = new PrinterStore((!) cfg_path)
        reloaded.load()
        assert(reloaded.printers.size == 3)
        assert(reloaded.get_active_printer().id == id2)
        assert(reloaded.get_active_printer().driver_id == "flashforge")
        assert(reloaded.get_active_printer().host == "192.168.1.55")
        assert(reloaded.get_active_printer().hotend_temp == 215)
        assert(reloaded.get_printer(id3) != null)
        assert(((!) reloaded.get_printer(id3)).host == "192.168.1.56")

        assert(reloaded.remove_printer(id3))
        assert(reloaded.printers.size == 2)
        assert(reloaded.remove_printer(id2))
        assert(reloaded.printers.size == 1)
        assert(not reloaded.remove_printer("adventurer-3-lite"))

        // 3. ViewportProtocol round-trip with real Mesh & SliceLayer buffers
        var cube = StlParser.build_unit_cube(20.0)
        cube.center_on_bed_with_origin(150.0, 150.0, true)
        var mesh_floats = cube.to_vertex_normal_buffer()
        var mesh_json = ViewportProtocol.build_mesh_json(mesh_floats, true)
        assert(mesh_json.contains("\"type\":\"mesh\""))
        var mesh_b64 = ViewportProtocol.encode_float_array_base64(mesh_floats)
        var mesh_rt = ViewportProtocol.decode_float_array_base64(mesh_b64)
        assert(mesh_rt.length == mesh_floats.length)
        var mi = 0
        while mi < mesh_floats.length
            assert(Math.fabs(mesh_rt[mi] - mesh_floats[mi]) < 1.0e-6)
            mi++

        var settings = new SliceSettings()
        var layers = Slicer.slice_mesh(cube, settings)
        assert(layers.size > 0)
        var line_floats = layers.get(0).to_line_buffer()
        var tp_json = ViewportProtocol.build_toolpath_json(line_floats)
        assert(tp_json.contains("\"type\":\"toolpath\""))
        var tp_b64 = ViewportProtocol.encode_float_array_base64(line_floats)
        var tp_rt = ViewportProtocol.decode_float_array_base64(tp_b64)
        assert(tp_rt.length == line_floats.length)

        var bed_center_json = ViewportProtocol.build_bed_json(150.0, 150.0, 150.0, OriginMode.CENTER)
        assert(bed_center_json.contains("\"origin\":\"center\""))
        var bed_corner_json = ViewportProtocol.build_bed_json(200.0, 200.0, 200.0, OriginMode.CORNER)
        assert(bed_corner_json.contains("\"origin\":\"corner\""))

        // 4. Verify standalone WebGL viewer HTML and GResource manifest exist and are valid
        var html_path = Path.build_filename(src_root, "web", "viewport.html")
        assert(FileUtils.test(html_path, FileTest.EXISTS))
        html_src : string = ""
        FileUtils.get_contents(html_path, out html_src)
        assert(html_src.contains("GSlicerViewer"))
        assert(html_src.contains("webgl2"))
        assert(html_src.contains("decodeBase64Floats"))
        assert(not html_src.contains("http://") and not html_src.contains("https://"))

        var gres_path = Path.build_filename(src_root, "data", "gslicer.gresource.xml")
        assert(FileUtils.test(gres_path, FileTest.EXISTS))
    except e : GLib.Error
        printerr("FAIL: %s\n", e.message)
        ok = false
    finally
        if cfg_path != null and FileUtils.test((!) cfg_path, FileTest.EXISTS)
            FileUtils.unlink((!) cfg_path)
        if tmp != null and FileUtils.test((!) tmp, FileTest.IS_DIR)
            DirUtils.remove((!) tmp)

    if not ok
        return 1

    print("PASS: printers and webgl viewport integration test")
    return 0

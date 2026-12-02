[indent=4]

uses GLib
uses Gee
uses GSlicer

init : int
    if args.length < 2
        printerr("Usage: %s <flashforge-plugin.so>\n", args[0])
        return 1

    var plugin_path = args[1]
    var ok = true

    try
        // 1. Core PrinterStore works even with an empty DriverRegistry (RepRap fallback)
        var empty_reg = new DriverRegistry()
        assert(empty_reg.list_drivers().size == 0)
        assert(PrinterStore.supported_models().size >= 1)

        // 2. Loading a missing plugin file raises DriverError.PLUGIN_LOAD_FAILED
        var missing_caught = false
        try
            empty_reg.load_plugin_file("/nonexistent/missing_driver.so")
        except e : DriverError
            missing_caught = e isa DriverError.PLUGIN_LOAD_FAILED
        assert(missing_caught)

        // 3. Dynamically load FlashForge driver plugin .so
        var drv = empty_reg.load_plugin_file(plugin_path)
        assert(drv.get_driver_id() == "flashforge")
        assert(drv.get_display_name() == "FlashForge")
        assert(drv.plugin_path == plugin_path)
        assert(drv.supports_discovery())
        assert(drv.supports_network())
        assert(drv.default_port() == 8899)

        // Duplicate load of same plugin is idempotent
        var drv2 = empty_reg.load_plugin_file(plugin_path)
        assert(drv2 == drv)
        assert(empty_reg.list_drivers().size == 1)

        // Scanning the plugin directory skips already-loaded files cleanly
        var dir_count = empty_reg.load_plugins_from_dir(Path.get_dirname(plugin_path))
        assert(dir_count == 0)
        assert(empty_reg.list_drivers().size == 1)

        // 4. Lookup by model, output path, and profile
        assert(empty_reg.find_driver_for_model("flashforge-adventurer-3-lite") == drv)
        assert(empty_reg.find_driver_for_model("adventurer-3-lite") == drv)
        assert(empty_reg.find_driver_for_output_path("benchy.gx") == drv)
        assert(empty_reg.find_driver_for_output_path("benchy.gcode") == null)

        var profile = empty_reg.create_profile_for_model("adventurer-3-lite", "ff-test", "Test Adv3", "192.168.1.55")
        assert(profile.driver_id == "flashforge")
        assert(profile.port == 8899)
        assert(profile.uses_center_origin())
        assert(profile.use_g1_for_travel)
        assert(empty_reg.find_driver_for_profile(profile) == drv)

        // 5. Slice & package .gx payload strictly through PrinterDriver interface
        var cube = StlParser.build_unit_cube(20.0)
        cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, profile.uses_center_origin())
        var settings = new SliceSettings()
        settings.layer_height = 0.4
        settings.first_layer_height = 0.4
        var layers = Slicer.slice_mesh(cube, settings)
        var gcode = GCodeEmitter.emit(layers, profile, settings)
        var payload = drv.package_payload(layers, gcode, profile, settings, cube)

        // Verify xgcode 1.0 magic, 80x60 BMP signature at 58, and embedded G-code at 14512
        assert(payload.length == 14512 + gcode.length)
        var magic = "xgcode 1.0\n"
        var mi = 0
        while mi < magic.length
            assert(payload[mi] == magic.data[mi])
            mi++
        assert(payload[11] == 0)
        assert(payload[58] == 'B' and payload[59] == 'M')

        var gcode_buf = new array of uint8[gcode.length + 1]
        GLib.Memory.copy(gcode_buf, &payload[14512], gcode.length)
        gcode_buf[gcode.length] = 0
        assert((string) gcode_buf == gcode)
    except e : GLib.Error
        printerr("FAIL: %s\n", e.message)
        ok = false

    if not ok
        return 1

    print("PASS: driver plugin integration test")
    return 0

[indent=4]

uses GLib
uses GSlicer

init : int
    if args.length < 2
        printerr("Usage: %s <gslicer-binary>\n", args[0])
        return 1

    var gslicer_bin = args[1]
    tmp : string? = null
    stl_path : string? = null
    gcode_path : string? = null
    gx_path : string? = null
    cfg_path : string? = null
    bad_gcode_path : string? = null
    ok : bool = true

    try
        ver_out : string = ""
        ver_err : string = ""
        ver_status : int = 0
        ver_argv : array of string = { gslicer_bin, "--version" }
        Process.spawn_sync(
            null,
            ver_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out ver_out,
            out ver_err,
            out ver_status)
        assert(Process.check_wait_status(ver_status))
        assert(ver_out.contains("gslicer"))

        // Verify dynamic driver plugin discovery via --list-drivers
        drv_out : string = ""
        drv_err : string = ""
        drv_status : int = 0
        drv_argv : array of string = { gslicer_bin, "--list-drivers" }
        Process.spawn_sync(
            null,
            drv_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out drv_out,
            out drv_err,
            out drv_status)
        assert(Process.check_wait_status(drv_status))
        assert(drv_out.contains("flashforge"))

        tmp = DirUtils.make_tmp("gslicer-cli-test-XXXXXX")
        stl_path = Path.build_filename((!) tmp, "part.stl")
        gcode_path = Path.build_filename((!) tmp, "part.gcode")
        gx_path = Path.build_filename((!) tmp, "part.gx")
        cfg_path = Path.build_filename((!) tmp, "printers.ini")
        bad_gcode_path = Path.build_filename((!) tmp, "bad.gcode")

        var cube = StlParser.build_unit_cube(16.0)
        var stl_bytes = StlParser.write_binary_bytes(cube)
        FileUtils.set_data((!) stl_path, stl_bytes)

        slice_out : string = ""
        slice_err : string = ""
        slice_status : int = 0
        slice_argv : array of string = {
            gslicer_bin,
            "--slice",
            (!) stl_path,
            "-o",
            (!) gcode_path,
            "--layer-height",
            "0.4",
            "--infill",
            "25",
            "--perimeters",
            "2"
        }
        Process.spawn_sync(
            null,
            slice_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out slice_out,
            out slice_err,
            out slice_status)
        assert(Process.check_wait_status(slice_status))

        gcode : string = ""
        FileUtils.get_contents((!) gcode_path, out gcode)
        assert(gcode.length > 0)
        assert(gcode.contains("G21"))
        assert(gcode.contains("M83"))
        assert(gcode.contains(";LAYER:0"))
        assert(gcode.contains(";LAYER:39"))
        assert(gcode.contains("G1 "))
        assert(gcode.contains("M84"))
        assert(GCodeEmitter.estimate_filament_mm(gcode) > 0.0)

        // FlashForge Adventurer 3 Lite .gx slicing + --list-printers (via dynamically loaded driver)
        list_out : string = ""
        list_err : string = ""
        list_status : int = 0
        list_argv : array of string = {
            gslicer_bin,
            "--list-printers",
            "--config",
            (!) cfg_path
        }
        Process.spawn_sync(
            null,
            list_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out list_out,
            out list_err,
            out list_status)
        assert(Process.check_wait_status(list_status))
        assert(list_out.contains("adventurer-3-lite"))

        gx_out : string = ""
        gx_err : string = ""
        gx_status : int = 0
        gx_argv : array of string = {
            gslicer_bin,
            "--slice",
            (!) stl_path,
            "--printer",
            "adventurer-3-lite",
            "-o",
            (!) gx_path,
            "--layer-height",
            "0.4"
        }
        Process.spawn_sync(
            null,
            gx_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out gx_out,
            out gx_err,
            out gx_status)
        assert(Process.check_wait_status(gx_status))

        gx_bytes : array of uint8
        FileUtils.get_data((!) gx_path, out gx_bytes)
        var gx_gcode_offset = 14512
        assert(gx_bytes.length > gx_gcode_offset)
        var magic = "xgcode 1.0\n"
        var mi = 0
        while mi < magic.length
            assert(gx_bytes[mi] == magic.data[mi])
            mi++
        assert(gx_bytes[11] == 0)
        assert(gx_bytes[58] == 'B' and gx_bytes[59] == 'M')

        var gcode_len = gx_bytes.length - gx_gcode_offset
        var gbuf = new array of uint8[gcode_len + 1]
        GLib.Memory.copy(gbuf, &gx_bytes[gx_gcode_offset], gcode_len)
        gbuf[gcode_len] = 0
        var gx_gcode = (string) gbuf
        assert(not gx_gcode.contains("G0 "))
        assert(gx_gcode.contains("M132 X Y Z A B"))
        assert(gx_gcode.contains("M118 X"))
        assert(gx_gcode.contains("Z16.00 T0"))
        assert(not gx_gcode.contains("{bound_x}"))

        bad_out : string = ""
        bad_err : string = ""
        bad_status : int = 0
        bad_argv : array of string = {
            gslicer_bin,
            "--slice",
            "/nonexistent/file.stl",
            "-o",
            (!) bad_gcode_path
        }
        Process.spawn_sync(
            null,
            bad_argv,
            null,
            SpawnFlags.SEARCH_PATH,
            null,
            out bad_out,
            out bad_err,
            out bad_status)
        bad_ok : bool = false
        try
            bad_ok = Process.check_wait_status(bad_status)
        except
            bad_ok = false
        assert(not bad_ok)
        assert(Process.if_exited(bad_status))
        assert(Process.exit_status(bad_status) != 0)
    except e : GLib.Error
        printerr("FAIL: %s\n", e.message)
        ok = false
    finally
        if stl_path != null and FileUtils.test((!) stl_path, FileTest.EXISTS)
            FileUtils.unlink((!) stl_path)
        if gcode_path != null and FileUtils.test((!) gcode_path, FileTest.EXISTS)
            FileUtils.unlink((!) gcode_path)
        if gx_path != null and FileUtils.test((!) gx_path, FileTest.EXISTS)
            FileUtils.unlink((!) gx_path)
        if cfg_path != null and FileUtils.test((!) cfg_path, FileTest.EXISTS)
            FileUtils.unlink((!) cfg_path)
        if bad_gcode_path != null and FileUtils.test((!) bad_gcode_path, FileTest.EXISTS)
            FileUtils.unlink((!) bad_gcode_path)
        if tmp != null and FileUtils.test((!) tmp, FileTest.IS_DIR)
            DirUtils.remove((!) tmp)

    if not ok
        return 1

    print("PASS: cli integration test")
    return 0

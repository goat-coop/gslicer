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

        // FlashForge Adventurer 3 Lite .gx slicing + --list-printers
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
        assert(gx_bytes.length > FlashForge.GX_GCODE_OFFSET)
        var gx_meta = FlashForge.parse_gx_header(gx_bytes)
        assert(gx_meta.layer_height_um == 400)
        var gx_gcode = FlashForge.extract_gx_gcode(gx_bytes)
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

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
        if bad_gcode_path != null and FileUtils.test((!) bad_gcode_path, FileTest.EXISTS)
            FileUtils.unlink((!) bad_gcode_path)
        if tmp != null and FileUtils.test((!) tmp, FileTest.IS_DIR)
            DirUtils.remove((!) tmp)

    if not ok
        return 1

    print("PASS: cli integration test")
    return 0

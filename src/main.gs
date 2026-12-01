[indent=4]

uses GLib
uses Gtk
uses Gee

namespace GSlicer

    /**
     * Main GTK4 application for GSlicer with file-open support.
     */
    class GSlicerApp : Gtk.Application

        /**
         * Initializes the GApplication with file-open handling enabled.
         */
        construct()
            Object(
                application_id: "org.gslicer.GSlicer",
                flags: ApplicationFlags.HANDLES_OPEN)

        /**
         * Creates and presents the main window on normal activation.
         */
        def override activate()
            var win = new MainWindow(self)
            win.present()

        /**
         * Creates and presents the main window and loads the first opened STL file.
         */
        def override open(files : array of File, hint : string)
            var win = new MainWindow(self)
            if files.length > 0
                var path = files[0].get_path()
                if path != null
                    win.open_stl_path((!) path)
            win.present()

    def print_usage()
        print("Usage:")
        print("  gslicer [MODEL.stl]")
        print("  gslicer --slice <input.stl> -o <output.gcode> [options]")
        print("")
        print("Options:")
        print("  -V, --version              Show version and exit")
        print("  -h, --help                 Show this help message and exit")
        print("  --slice <input.stl>        Slice STL headlessly without starting GTK")
        print("  -o <output.gcode>          Output G-code file path (required with --slice)")
        print("  --layer-height <val>       Layer height in mm (default: 0.2)")
        print("  --infill <pct>             Infill percentage 0-100 (default: 20)")
        print("  --perimeters <n>           Perimeter count >= 1 (default: 2)")
        print("  --bed-width <val>          Bed width in mm (default: 150.0)")
        print("  --bed-depth <val>          Bed depth in mm (default: 150.0)")

    def _parse_double_arg(flag : string, raw : string, out val : double) : bool
        val = 0.0
        unparsed : unowned string = ""
        if not double.try_parse(raw, out val, out unparsed) or unparsed.length > 0 or not val.is_finite()
            printerr("Invalid numeric value for %s: %s\n", flag, raw)
            return false
        return true

    def _parse_int_arg(flag : string, raw : string, out val : int) : bool
        val = 0
        unparsed : unowned string = ""
        if not int.try_parse(raw, out val, out unparsed, 10) or unparsed.length > 0
            printerr("Invalid integer value for %s: %s\n", flag, raw)
            return false
        return true

    def _next_arg_value(args : array of string, ref idx : int, flag : string, out val : string) : bool
        val = ""
        if idx + 1 >= args.length
            printerr("Missing value for %s\n", flag)
            return false
        idx++
        val = args[idx]
        return true

    def run_cli_slice(args : array of string) : int
        input_path : string? = null
        output_path : string? = null
        var profile = new PrinterProfile()
        var settings = new SliceSettings()

        var i = 1
        while i < args.length
            var arg = args[i]
            raw_val : string = ""
            if arg == "--slice"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                input_path = raw_val
            else if arg == "-o" or arg == "--output"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                output_path = raw_val
            else if arg == "--layer-height"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                lh : double = 0.0
                if not _parse_double_arg(arg, raw_val, out lh)
                    return 1
                settings.layer_height = lh
                settings.first_layer_height = lh
            else if arg == "--infill"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                inf : int = 0
                if not _parse_int_arg(arg, raw_val, out inf)
                    return 1
                settings.infill_percent = inf
            else if arg == "--perimeters"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                perim : int = 0
                if not _parse_int_arg(arg, raw_val, out perim)
                    return 1
                settings.perimeters = perim
            else if arg == "--bed-width"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                bw : double = 0.0
                if not _parse_double_arg(arg, raw_val, out bw)
                    return 1
                profile.bed_width = bw
            else if arg == "--bed-depth"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                bd : double = 0.0
                if not _parse_double_arg(arg, raw_val, out bd)
                    return 1
                profile.bed_depth = bd
            else
                printerr("Unknown CLI option: %s\n", arg)
                return 1
            i++

        if input_path == null or ((!) input_path).length == 0
            printerr("Error: --slice <input.stl> is required.\n")
            return 1
        if output_path == null or ((!) output_path).length == 0
            printerr("Error: -o <output.gcode> is required.\n")
            return 1
        if not profile.validate()
            printerr("Error: invalid printer profile dimensions.\n")
            return 1
        if not settings.validate()
            printerr("Error: invalid slicing settings.\n")
            return 1

        try
            var mesh = StlParser.load_file((!) input_path)
            mesh.center_on_bed(profile.bed_width, profile.bed_depth)
            var layers = Slicer.slice_mesh(mesh, settings)
            var gcode = GCodeEmitter.emit(layers, profile, settings)
            GCodeEmitter.write_file((!) output_path, gcode)
            var filament_mm = GCodeEmitter.estimate_filament_mm(gcode)
            print("Sliced %d layers, filament %s mm -> %s", layers.size, GCodeEmitter.format_num(filament_mm, "%.2f"), (!) output_path)
            return 0
        except e : GLib.Error
            printerr("Error: %s\n", e.message)
            return 1

    def should_run_cli_slice(args : array of string) : bool
        var i = 1
        while i < args.length
            var a = args[i]
            if a == "--slice" or a == "-o" or a == "--output" or \
                a == "--layer-height" or a == "--infill" or a == "--perimeters" or \
                a == "--bed-width" or a == "--bed-depth"
                return true
            i++
        return false


init : int
    var i = 1
    while i < args.length
        if args[i] == "--version" or args[i] == "-V"
            print("gslicer 0.1.0")
            return 0
        if args[i] == "--help" or args[i] == "-h"
            GSlicer.print_usage()
            return 0
        i++

    if GSlicer.should_run_cli_slice(args)
        return GSlicer.run_cli_slice(args)

    return new GSlicer.GSlicerApp().run(args)

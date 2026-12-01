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
        print("  gslicer --slice <input.stl> [-o <output.gcode|output.gx>] [options]")
        print("  gslicer --list-printers [--config <printers.ini>]")
        print("  gslicer --discover-printers")
        print("  gslicer --printer-status [--printer <id|model>] [--host <ip>] [--port <port>]")
        print("")
        print("Options:")
        print("  -V, --version              Show version and exit")
        print("  -h, --help                 Show this help message and exit")
        print("  --config <path>            Use custom printers.ini configuration file")
        print("  --printer <id|model>       Select configured printer ID or model (adventurer-3-lite)")
        print("  --host <ip>                Override target printer host/IP")
        print("  --port <port>              Override target printer TCP port (default: 8899)")
        print("  --list-printers            List configured printers and exit")
        print("  --discover-printers        Scan LAN for FlashForge printers and exit")
        print("  --printer-status           Query live printer info and status via TCP 8899")
        print("  --slice <input.stl>        Slice STL headlessly without starting GTK")
        print("  -o <output.gcode|.gx>      Output G-code or FlashForge .gx file path")
        print("  --send                     Upload sliced .gx to network printer (no auto-start)")
        print("  --print                    Upload sliced .gx and start print on network printer")
        print("  --layer-height <val>       Layer height in mm (default: 0.2)")
        print("  --infill <pct>             Infill percentage 0-100 (default: 20)")
        print("  --perimeters <n>           Perimeter count >= 1 (default: 2)")
        print("  --bed-width <val>          Bed width in mm")
        print("  --bed-depth <val>          Bed depth in mm")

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

    def _resolve_cli_profile(store : PrinterStore, printer_arg : string?, output_path : string?) : PrinterProfile?
        if printer_arg != null and ((!) printer_arg).strip().length > 0
            var pid = ((!) printer_arg).strip()
            var found = store.get_printer(pid)
            if found != null
                return ((!) found).clone()
            if PrinterStore.is_supported_model(pid)
                try
                    return PrinterStore.create_from_model(pid, pid, "FlashForge Adventurer 3 Lite")
                except
                    return null
            printerr("Error: unknown printer ID or model: %s\n", pid)
            return null

        if output_path != null and ((!) output_path).ascii_down().has_suffix(".gx")
            return FlashForge.adventurer_3_lite_profile()

        return new PrinterProfile()

    class _CliStatusRunner : Object
        prop exit_code : int = 0
        _loop : MainLoop
        _client : FlashForgeClient

        construct(loop : MainLoop, client : FlashForgeClient)
            _loop = loop
            _client = client

        def run()
            _fetch_status_cli_async.begin(_on_done)
            _loop.run()

        def _on_done(obj : GLib.Object?, res : AsyncResult)
            try
                _fetch_status_cli_async.end(res)
            except e : GLib.Error
                printerr("Error: %s\n", e.message)
                exit_code = 1
            _loop.quit()

        def async _fetch_status_cli_async() raises GLib.Error
            yield _client.connect_async()
            try
                var info = yield _client.get_info_async()
                var st = yield _client.get_status_async()
                print("Type: %s", info.machine_type)
                print("Name: %s", info.machine_name)
                print("Firmware: %s", info.firmware)
                print("SN: %s", info.serial_number)
                print("Status: %s (%s)", st.machine_status, st.move_mode)
                print("Nozzle: %d / %d C", st.nozzle_temp, st.nozzle_target)
                print("Bed: %d / %d C", st.bed_temp, st.bed_target)
                if st.total_bytes > 0
                    print("Progress: %.1f%% (%s / %s bytes)", st.progress_percent(), st.progress_bytes.to_string(), st.total_bytes.to_string())
            finally
                yield _client.disconnect_async()

    class _CliSendRunner : Object
        prop exit_code : int = 0
        _loop : MainLoop
        _client : FlashForgeClient
        _profile : PrinterProfile
        _remote_name : string
        _gx_bytes : array of uint8
        _start_now : bool

        construct(loop : MainLoop, client : FlashForgeClient, profile : PrinterProfile, remote_name : string, gx_bytes : array of uint8, start_now : bool)
            _loop = loop
            _client = client
            _profile = profile
            _remote_name = remote_name
            _gx_bytes = gx_bytes
            _start_now = start_now

        def run()
            _client.send_gx_once_async.begin(_remote_name, _gx_bytes, _start_now, null, null, _on_done)
            _loop.run()

        def _on_done(obj : GLib.Object?, res : AsyncResult)
            try
                var uploaded = _client.send_gx_once_async.end(res)
                if _start_now
                    print("Uploaded and started print: 0:/user/%s on %s:%d", uploaded, _profile.host, _profile.port)
                else
                    print("Uploaded: 0:/user/%s on %s:%d", uploaded, _profile.host, _profile.port)
            except e : GLib.Error
                printerr("Error: %s\n", e.message)
                exit_code = 1
            _loop.quit()

    def _run_printer_status_cli(profile : PrinterProfile) : int
        if not profile.has_network()
            printerr("Error: printer host and port are required for --printer-status.\n")
            return 1

        var loop = new MainLoop()
        var client = new FlashForgeClient(profile.host, profile.port)
        var runner = new _CliStatusRunner(loop, client)
        runner.run()
        return runner.exit_code

    def _run_send_gx_cli(profile : PrinterProfile, remote_name : string, gx_bytes : array of uint8, start_now : bool) : int
        if not profile.has_network()
            printerr("Error: printer host and port are required for --send / --print.\n")
            return 1

        var loop = new MainLoop()
        var client = new FlashForgeClient(profile.host, profile.port)
        var runner = new _CliSendRunner(loop, client, profile, remote_name, gx_bytes, start_now)
        runner.run()
        return runner.exit_code

    def run_cli(args : array of string) : int
        input_path : string? = null
        output_path : string? = null
        config_path : string? = null
        printer_arg : string? = null
        host_override : string? = null
        port_override : int = -1
        bed_w_override : double = -1.0
        bed_d_override : double = -1.0

        do_list_printers : bool = false
        do_discover : bool = false
        do_status : bool = false
        do_send : bool = false
        do_print : bool = false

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
            else if arg == "--config"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                config_path = raw_val
            else if arg == "--printer"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                printer_arg = raw_val
            else if arg == "--host"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                host_override = raw_val
            else if arg == "--port"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                if not _parse_int_arg(arg, raw_val, out port_override)
                    return 1
            else if arg == "--list-printers"
                do_list_printers = true
            else if arg == "--discover-printers"
                do_discover = true
            else if arg == "--printer-status"
                do_status = true
            else if arg == "--send"
                do_send = true
            else if arg == "--print"
                do_print = true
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
                if not _parse_double_arg(arg, raw_val, out bed_w_override)
                    return 1
            else if arg == "--bed-depth"
                if not _next_arg_value(args, ref i, arg, out raw_val)
                    return 1
                if not _parse_double_arg(arg, raw_val, out bed_d_override)
                    return 1
            else
                printerr("Unknown CLI option: %s\n", arg)
                return 1
            i++

        var store = new PrinterStore(config_path)
        try
            store.load()
        except e : GLib.Error
            printerr("Error loading printer config: %s\n", e.message)
            return 1

        if do_list_printers
            for var p in store.printers
                var marker = p.id == store.active_printer_id ? "*" : " "
                var net = p.has_network() ? @"$(p.host):$(p.port)" : "(no host)"
                print("%s %s | %s | %s | %s", marker, p.id, p.name, p.model, net)
            return 0

        if do_discover
            var found = FlashForge.discover_printers()
            if found.size == 0
                print("No FlashForge printers discovered on LAN.")
                return 0
            for var d in found
                print("%s:%d | %s | %s", d.ip, d.port, d.name, d.serial_or_mac)
            return 0

        var resolved = _resolve_cli_profile(store, printer_arg, output_path)
        if resolved == null
            return 1
        var profile = (!) resolved
        if do_status and printer_arg == null
            profile = store.get_active_printer().clone()
        if (do_send or do_print) and printer_arg == null and output_path == null
            profile = store.get_active_printer().clone()

        if host_override != null
            profile.host = ((!) host_override).strip()
            profile.transport = PrinterTransport.FLASHFORGE_TCP
            if profile.port <= 0
                profile.port = FlashForge.DEFAULT_PORT
        if port_override >= 0
            profile.port = port_override
        if bed_w_override >= 0.0
            profile.bed_width = bed_w_override
        if bed_d_override >= 0.0
            profile.bed_depth = bed_d_override

        if do_status
            return _run_printer_status_cli(profile)

        if input_path == null or ((!) input_path).length == 0
            printerr("Error: --slice <input.stl> is required.\n")
            return 1
        if (output_path == null or ((!) output_path).length == 0) and not do_send and not do_print
            printerr("Error: -o <output.gcode|output.gx> is required.\n")
            return 1
        if not profile.validate()
            printerr("Error: invalid printer profile dimensions or settings.\n")
            return 1
        if not settings.validate()
            printerr("Error: invalid slicing settings.\n")
            return 1

        try
            var mesh = StlParser.load_file((!) input_path)
            mesh.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, profile.uses_center_origin())
            var layers = Slicer.slice_mesh(mesh, settings)
            var gcode = GCodeEmitter.emit(layers, profile, settings)
            var filament_mm = GCodeEmitter.estimate_filament_mm(gcode)

            var emit_gx = (profile.output_format == OutputFormat.GX) or \
                (output_path != null and ((!) output_path).ascii_down().has_suffix(".gx")) or \
                do_send or do_print

            gx_bytes : array of uint8 = new array of uint8[0]
            if emit_gx
                var meta = FlashForge.build_gx_metadata(layers, gcode, profile, settings)
                var centered = profile.uses_center_origin()
                gx_bytes = FlashForge.encode_gx(gcode, meta, mesh, profile.bed_width, profile.bed_depth, centered)

            if output_path != null and ((!) output_path).length > 0
                var out_p = (!) output_path
                if emit_gx
                    FlashForge.write_gx_file(out_p, gx_bytes)
                else
                    GCodeEmitter.write_file(out_p, gcode)
                print("Sliced %d layers, filament %s mm -> %s", layers.size, GCodeEmitter.format_num(filament_mm, "%.2f"), out_p)

            if do_send or do_print
                var target_name = output_path != null ? Path.get_basename((!) output_path) : Path.get_basename((!) input_path)
                return _run_send_gx_cli(profile, target_name, gx_bytes, do_print)

            return 0
        except e : GLib.Error
            printerr("Error: %s\n", e.message)
            return 1

    def should_run_cli(args : array of string) : bool
        var i = 1
        while i < args.length
            var a = args[i]
            if a.has_prefix("-")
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

    if GSlicer.should_run_cli(args)
        return GSlicer.run_cli(args)

    return new GSlicer.GSlicerApp().run(args)

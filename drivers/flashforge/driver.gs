[indent=4]

uses GLib
uses Gee
uses GSlicer

namespace GSlicerFlashForge

    /**
     * Dynamically loaded GSlicer PrinterDriver implementation for FlashForge printers.
     *
     * Handles FlashForge model templates, .gx binary packaging with 80x60 BMP thumbnails,
     * UDP LAN discovery (225.0.0.9:19000 / 48899), and TCP 8899 upload/control.
     *
     * {{{ #!genie,throws
     * uses GSlicer, GSlicerFlashForge
     * var drv = new FlashForgeDriver()
     * assert(drv.get_driver_id() == "flashforge")
     * assert(drv.supports_model("adventurer-3-lite"))
     * assert(drv.matches_output_path("cube.gx"))
     * assert(not drv.matches_output_path("cube.gcode"))
     * assert(drv.default_port() == 8899)
     * var prof = drv.create_profile("adventurer-3-lite", "ff1", "Lab Adv3", "192.168.1.50")
     * assert(prof.driver_id == "flashforge")
     * assert(prof.port == 8899)
     * assert(drv.matches_profile(prof))
     * }}}
     */
    class FlashForgeDriver : PrinterDriver

        def override get_driver_id() : string
            return FlashForge.DRIVER_ID

        def override get_display_name() : string
            return "FlashForge"

        def override get_version() : string
            return "0.1.0"

        def override supported_models() : list of PrinterModelInfo
            var models = new list of PrinterModelInfo
            models.add(new PrinterModelInfo(
                FlashForge.ADVENTURER_3_LITE_MODEL_ID,
                "FlashForge Adventurer 3 Lite",
                "FlashForge",
                "150x150x150 mm center-origin, .gx format, TCP port 8899",
                FlashForge.DEFAULT_PORT,
                FlashForge.DRIVER_ID))
            return models

        def override supports_model(model_id : string) : bool
            return FlashForge.is_adventurer_3_lite_model(model_id)

        def override create_profile(model_id : string, id : string, name : string, host : string = "", port : int = 0) : PrinterProfile raises DriverError
            if not supports_model(model_id)
                raise new DriverError.MODEL_NOT_FOUND("Unsupported FlashForge printer model: " + model_id)
            var safe_port = port > 0 ? port : FlashForge.DEFAULT_PORT
            return FlashForge.adventurer_3_lite_profile(id, name, host, safe_port)

        def override matches_output_path(path : string) : bool
            return path.strip().ascii_down().has_suffix(".gx")

        def override default_port() : int
            return FlashForge.DEFAULT_PORT

        def override sanitize_remote_filename(raw : string, profile : PrinterProfile) : string
            return FlashForge.sanitize_filename(raw)

        def override package_payload(layers : list of (SliceLayer), gcode : string, profile : PrinterProfile, settings : SliceSettings, mesh : Mesh? = null) : array of uint8 raises GLib.Error
            var meta = FlashForge.build_gx_metadata(layers, gcode, profile, settings)
            return FlashForge.encode_gx(gcode, meta, mesh, profile.bed_width, profile.bed_depth, profile.uses_center_origin())

        def override supports_discovery() : bool
            return true

        def override discover_printers(timeout_ms : int = 1200) : list of DiscoveredPrinter
            return FlashForge.discover_printers(timeout_ms)

        def override supports_network() : bool
            return true

        def override async fetch_info_async(profile : PrinterProfile, cancellable : Cancellable? = null) : PrinterInfo raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            return yield client.fetch_info_once_async(cancellable)

        def override async fetch_status_async(profile : PrinterProfile, cancellable : Cancellable? = null) : PrinterStatus raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            return yield client.fetch_status_once_async(cancellable)

        def override async list_files_async(profile : PrinterProfile, cancellable : Cancellable? = null) : list of string raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            yield client.connect_async(cancellable)
            try
                return yield client.list_files_async(cancellable)
            finally
                yield client.disconnect_async(cancellable)

        def override async upload_file_async(profile : PrinterProfile, filename : string, payload : array of uint8, start_now : bool = true, progress_cb : TransferProgressCallback? = null, cancellable : Cancellable? = null) : string raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            return yield client.send_gx_once_async(filename, payload, start_now, progress_cb, cancellable)

        def override async start_print_async(profile : PrinterProfile, filename : string, cancellable : Cancellable? = null) raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            yield client.connect_async(cancellable)
            try
                yield client.start_print_async(filename, cancellable)
            finally
                yield client.disconnect_async(cancellable)

        def override async pause_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            yield client.connect_async(cancellable)
            try
                yield client.pause_print_async(cancellable)
            finally
                yield client.disconnect_async(cancellable)

        def override async resume_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            yield client.connect_async(cancellable)
            try
                yield client.resume_print_async(cancellable)
            finally
                yield client.disconnect_async(cancellable)

        def override async cancel_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            var client = new FlashForgeClient(profile.host, profile.port)
            yield client.connect_async(cancellable)
            try
                yield client.cancel_print_async(cancellable)
            finally
                yield client.disconnect_async(cancellable)


    /**
     * C ABI plugin entry point returning the supported PrinterDriver.ABI_VERSION.
     */
    [CCode (cname = "gslicer_driver_abi_version")]
    def gslicer_driver_abi_version() : int
        return PrinterDriver.ABI_VERSION


    /**
     * C ABI plugin factory returning a newly allocated FlashForgeDriver instance.
     */
    [CCode (cname = "gslicer_driver_create")]
    def gslicer_driver_create() : PrinterDriver
        return new FlashForgeDriver()

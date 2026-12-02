[indent=4]

uses GLib
uses Gee

namespace GSlicer

    /**
     * Error domain raised by printer driver loading, lookup, and transport operations.
     *
     * {{{ #!genie
     * uses GSlicer
     * var caught = false
     * try
     *     raise new DriverError.DRIVER_NOT_FOUND("missing")
     * except e : DriverError
     *     caught = e isa DriverError.DRIVER_NOT_FOUND
     * assert(caught)
     * }}}
     */
    exception DriverError
        PLUGIN_LOAD_FAILED
        INVALID_PLUGIN
        ABI_MISMATCH
        DRIVER_NOT_FOUND
        MODEL_NOT_FOUND
        CONNECTION_FAILED
        PROTOCOL_ERROR
        TIMEOUT
        TRANSFER_FAILED
        INVALID_DATA
        UNSUPPORTED_OPERATION


    /**
     * Metadata describing a printer model template provided by a driver plugin.
     *
     * {{{ #!genie
     * uses GSlicer
     * var m = new PrinterModelInfo("id", "Name", "Maker", "Desc", 8899, "mock")
     * assert(m.model_id == "id")
     * assert(m.default_port == 8899)
     * assert(m.driver_id == "mock")
     * }}}
     */
    class PrinterModelInfo : Object
        prop model_id : string = ""
        prop display_name : string = ""
        prop manufacturer : string = ""
        prop description : string = ""
        prop default_port : int = 0
        prop driver_id : string = ""

        /**
         * Creates a PrinterModelInfo entry.
         */
        construct(model_id : string = "", display_name : string = "", manufacturer : string = "", description : string = "", default_port : int = 0, driver_id : string = "")
            self.model_id = model_id
            self.display_name = display_name
            self.manufacturer = manufacturer
            self.description = description
            self.default_port = default_port
            self.driver_id = driver_id


    /**
     * Static printer identification returned by a network printer driver.
     *
     * {{{ #!genie
     * uses GSlicer
     * var info = new PrinterInfo()
     * assert(info.tool_count == 1)
     * }}}
     */
    class PrinterInfo : Object
        prop machine_type : string = ""
        prop machine_name : string = ""
        prop firmware : string = ""
        prop serial_number : string = ""
        prop x_size : int = 0
        prop y_size : int = 0
        prop z_size : int = 0
        prop tool_count : int = 1
        prop mac_address : string = ""
        prop raw_response : string = ""


    /**
     * Live printer state, temperatures, and print progress reported by a printer driver.
     *
     * {{{ #!genie
     * uses GSlicer
     * var st = new PrinterStatus()
     * st.progress_bytes = 500
     * st.total_bytes = 1000
     * assert(Math.fabs(st.progress_percent() - 50.0) < 1.0e-6)
     * }}}
     */
    class PrinterStatus : Object
        prop machine_status : string = ""
        prop move_mode : string = ""
        prop current_file : string = ""
        prop nozzle_temp : int = 0
        prop nozzle_target : int = 0
        prop bed_temp : int = 0
        prop bed_target : int = 0
        prop progress_bytes : int64 = 0
        prop total_bytes : int64 = 0

        /**
         * Returns print completion percentage in [0.0, 100.0].
         *
         * {{{ #!genie
         * uses GSlicer
         * var st = new PrinterStatus()
         * assert(st.progress_percent() == 0.0)
         * st.progress_bytes = 250
         * st.total_bytes = 1000
         * assert(Math.fabs(st.progress_percent() - 25.0) < 1.0e-6)
         * }}}
         */
        def progress_percent() : double
            if total_bytes <= 0
                return 0.0
            var pct = ((double) progress_bytes * 100.0) / (double) total_bytes
            return Math.fmin(100.0, Math.fmax(0.0, pct))


    /**
     * Printer discovered on the local network by a driver plugin.
     *
     * {{{ #!genie
     * uses GSlicer
     * var d = new DiscoveredPrinter()
     * d.driver_id = "mock"
     * d.ip = "192.168.1.50"
     * d.port = 8899
     * assert(d.ip == "192.168.1.50")
     * assert(d.driver_id == "mock")
     * }}}
     */
    class DiscoveredPrinter : Object
        prop driver_id : string = ""
        prop model_id : string = ""
        prop ip : string = ""
        prop port : int = 0
        prop name : string = ""
        prop serial_or_mac : string = ""
        prop raw_response : string = ""


    /**
     * Progress callback invoked periodically as payload bytes are sent to a printer.
     */
    delegate TransferProgressCallback(bytes_sent : int64, total_bytes : int64)


    /**
     * C ABI entry point returning the integer driver ABI version implemented by a plugin.
     */
    delegate static DriverAbiFn() : int


    /**
     * C ABI entry point instantiating the plugin's PrinterDriver object.
     */
    delegate static DriverCreateFn() : PrinterDriver


    /**
     * Base interface for dynamically loadable printer driver plugins.
     *
     * Each driver owns vendor-specific model templates, container/payload encoding,
     * LAN discovery, and async network transport operations.
     */
    class abstract PrinterDriver : Object
        const ABI_VERSION : int = 1
        prop plugin_path : string = ""

        /**
         * Returns the unique lowercase driver identifier (e.g. "flashforge").
         */
        def abstract get_driver_id() : string

        /**
         * Returns the human-readable driver name (e.g. "FlashForge").
         */
        def abstract get_display_name() : string

        /**
         * Returns the driver plugin semantic version string.
         */
        def abstract get_version() : string

        /**
         * Lists all printer model templates provided by this driver.
         */
        def abstract supported_models() : list of PrinterModelInfo

        /**
         * Creates a configured PrinterProfile for one of this driver's supported models.
         */
        def abstract create_profile(model_id : string, id : string, name : string, host : string = "", port : int = 0) : PrinterProfile raises DriverError

        /**
         * Returns true if this driver supports the given model identifier or alias.
         */
        def virtual supports_model(model_id : string) : bool
            var clean = model_id.strip().ascii_down()
            for var m in supported_models()
                if m.model_id.ascii_down() == clean
                    return true
            return false

        /**
         * Returns true when profile belongs to this driver by driver_id or model_id.
         */
        def virtual matches_profile(profile : PrinterProfile) : bool
            var did = profile.driver_id.strip().ascii_down()
            if did.length > 0 and did == get_driver_id().ascii_down()
                return true
            return supports_model(profile.model)

        /**
         * Returns true when an output file path extension belongs to this driver.
         */
        def virtual matches_output_path(path : string) : bool
            return false

        /**
         * Returns the default network port for printers handled by this driver, or 0.
         */
        def virtual default_port() : int
            return 0

        /**
         * Returns the preferred output file extension for profile.
         */
        def virtual file_extension(profile : PrinterProfile) : string
            return profile.file_extension()

        /**
         * Sanitizes a local model or output filename for remote printer storage.
         */
        def virtual sanitize_remote_filename(raw : string, profile : PrinterProfile) : string
            var base = Path.get_basename(raw).strip()
            return base.length > 0 ? base : "print" + file_extension(profile)

        /**
         * Packages sliced layers and G-code into the driver's native binary or text payload.
         */
        def virtual package_payload(layers : list of (SliceLayer), gcode : string, profile : PrinterProfile, settings : SliceSettings, mesh : Mesh? = null) : array of uint8 raises GLib.Error
            return gcode.data

        /**
         * Writes packaged payload bytes to a local file path.
         */
        def virtual write_output_file(path : string, payload : array of uint8) raises GLib.Error
            FileUtils.set_data(path, payload)

        /**
         * Returns true when this driver implements LAN printer discovery.
         */
        def virtual supports_discovery() : bool
            return false

        /**
         * Scans the local network for printers handled by this driver.
         */
        def virtual discover_printers(timeout_ms : int = 1200) : list of DiscoveredPrinter
            return new list of DiscoveredPrinter

        /**
         * Returns true when this driver supports network status/upload operations.
         */
        def virtual supports_network() : bool
            return false

        /**
         * Fetches static machine identification from a networked printer.
         */
        def virtual async fetch_info_async(profile : PrinterProfile, cancellable : Cancellable? = null) : PrinterInfo raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support printer info queries", get_driver_id())

        /**
         * Fetches live status, temperatures, and print progress from a networked printer.
         */
        def virtual async fetch_status_async(profile : PrinterProfile, cancellable : Cancellable? = null) : PrinterStatus raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support status queries", get_driver_id())

        /**
         * Lists print files stored on a networked printer.
         */
        def virtual async list_files_async(profile : PrinterProfile, cancellable : Cancellable? = null) : list of string raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support listing files", get_driver_id())

        /**
         * Uploads packaged payload bytes to a networked printer and optionally starts printing.
         */
        def virtual async upload_file_async(profile : PrinterProfile, filename : string, payload : array of uint8, start_now : bool = true, progress_cb : TransferProgressCallback? = null, cancellable : Cancellable? = null) : string raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support network upload", get_driver_id())

        /**
         * Starts printing a file already stored on the printer.
         */
        def virtual async start_print_async(profile : PrinterProfile, filename : string, cancellable : Cancellable? = null) raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support starting prints", get_driver_id())

        /**
         * Pauses an active print job.
         */
        def virtual async pause_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support pausing prints", get_driver_id())

        /**
         * Resumes a paused print job.
         */
        def virtual async resume_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support resuming prints", get_driver_id())

        /**
         * Cancels an active print job.
         */
        def virtual async cancel_print_async(profile : PrinterProfile, cancellable : Cancellable? = null) raises GLib.Error
            raise new DriverError.UNSUPPORTED_OPERATION("Driver %s does not support cancelling prints", get_driver_id())


    /**
     * Registry that discovers, validates, loads, and queries PrinterDriver plugins.
     *
     * {{{ #!genie
     * uses Gee, GSlicer
     * class DummyDriver : PrinterDriver
     *     def override get_driver_id() : string
     *         return "dummy"
     *     def override get_display_name() : string
     *         return "Dummy"
     *     def override get_version() : string
     *         return "1.0"
     *     def override supported_models() : list of PrinterModelInfo
     *         var l = new list of PrinterModelInfo
     *         l.add(new PrinterModelInfo("dummy-1", "Dummy 1", "Test", "Test model", 9000, "dummy"))
     *         return l
     *     def override create_profile(model_id : string, id : string, name : string, host : string = "", port : int = 0) : PrinterProfile raises DriverError
     *         var p = new PrinterProfile()
     *         p.id = id
     *         p.name = name
     *         p.model = "dummy-1"
     *         p.driver_id = "dummy"
     *         p.host = host
     *         p.port = port > 0 ? port : 9000
     *         return p
     *
     * init
     *     var reg = new DriverRegistry()
     *     var drv = new DummyDriver()
     *     assert(reg.register_driver(drv))
     *     assert(not reg.register_driver(drv))
     *     assert(reg.get_driver("dummy") != null)
     *     assert(reg.find_driver_for_model("dummy-1") != null)
     *     try
     *         var prof = reg.create_profile_for_model("dummy-1", "d1", "My Dummy", "10.0.0.2")
     *         assert(prof.driver_id == "dummy")
     *         assert(prof.port == 9000)
     *         assert(reg.find_driver_for_profile(prof) != null)
     *     except e : GLib.Error
     *         assert_not_reached()
     * }}}
     */
    class DriverRegistry : Object
        _default_registry : static DriverRegistry? = null

        _drivers : list of PrinterDriver
        _driver_map : HashMap of string, PrinterDriver
        _loaded_paths : HashSet of string
        _defaults_loaded : bool = false

        /**
         * Returns the process-wide default DriverRegistry singleton.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r1 = DriverRegistry.get_default()
         * var r2 = DriverRegistry.get_default()
         * assert(r1 == r2)
         * }}}
         */
        def static get_default() : DriverRegistry
            if _default_registry == null
                _default_registry = new DriverRegistry()
            return (!) _default_registry

        /**
         * Creates an isolated empty DriverRegistry instance.
         */
        construct()
            _drivers = new list of PrinterDriver
            _driver_map = new HashMap of string, PrinterDriver
            _loaded_paths = new HashSet of string

        /**
         * Registers a driver instance, ignoring duplicates with the same driver_id.
         */
        def register_driver(driver : PrinterDriver) : bool
            var id = driver.get_driver_id().strip().ascii_down()
            if id.length == 0 or _driver_map.has_key(id)
                return false
            _drivers.add(driver)
            _driver_map.set(id, driver)
            return true

        /**
         * Dynamically loads a compiled shared-object driver plugin via GLib.Module.
         *
         * Validates the ABI version symbol gslicer_driver_abi_version and instantiates
         * the driver via gslicer_driver_create before making the module resident so its
         * registered GObject GTypes remain valid for the lifetime of the process.
         *
         * {{{ #!genie
         * uses GSlicer
         * var reg = new DriverRegistry()
         * var caught = false
         * try
         *     reg.load_plugin_file("/nonexistent/libgslicer_driver_none.so")
         * except e : DriverError
         *     caught = e isa DriverError.PLUGIN_LOAD_FAILED
         * assert(caught)
         * }}}
         */
        def load_plugin_file(path : string) : PrinterDriver raises DriverError
            if not GLib.Module.supported()
                raise new DriverError.PLUGIN_LOAD_FAILED("Dynamic module loading is not supported on this platform")
            var clean_path = path.strip()
            if clean_path.length == 0 or not FileUtils.test(clean_path, FileTest.IS_REGULAR)
                raise new DriverError.PLUGIN_LOAD_FAILED("Driver plugin file does not exist: " + clean_path)
            if _loaded_paths.contains(clean_path)
                for var existing in _drivers
                    if existing.plugin_path == clean_path
                        return existing

            var mod = GLib.Module.open(clean_path, ModuleFlags.LOCAL)
            if mod == null
                raise new DriverError.PLUGIN_LOAD_FAILED("Failed to open driver plugin %s: %s".printf(clean_path, GLib.Module.error()))
            loaded_mod : unowned GLib.Module = (!) mod

            abi_ptr : void* = null
            if not loaded_mod.symbol("gslicer_driver_abi_version", out abi_ptr) or abi_ptr == null
                raise new DriverError.INVALID_PLUGIN("Plugin missing gslicer_driver_abi_version: " + clean_path)

            var abi_fn = (DriverAbiFn) abi_ptr
            var abi_ver = abi_fn()
            if abi_ver != PrinterDriver.ABI_VERSION
                raise new DriverError.ABI_MISMATCH("Plugin %s ABI version %d != expected %d".printf(clean_path, abi_ver, PrinterDriver.ABI_VERSION))

            create_ptr : void* = null
            if not loaded_mod.symbol("gslicer_driver_create", out create_ptr) or create_ptr == null
                raise new DriverError.INVALID_PLUGIN("Plugin missing gslicer_driver_create: " + clean_path)

            var create_fn = (DriverCreateFn) create_ptr
            var driver = create_fn()
            if driver == null
                raise new DriverError.INVALID_PLUGIN("Plugin gslicer_driver_create returned null: " + clean_path)

            loaded_mod.make_resident()
            _loaded_paths.add(clean_path)
            driver.plugin_path = clean_path

            var id = driver.get_driver_id().strip().ascii_down()
            if id.length == 0
                raise new DriverError.INVALID_PLUGIN("Driver returned empty driver_id: " + clean_path)
            if _driver_map.has_key(id)
                return _driver_map.get(id)

            register_driver(driver)
            return driver

        /**
         * Loads all valid driver shared libraries in dir_path in sorted filename order.
         */
        def load_plugins_from_dir(dir_path : string) : int
            if dir_path.strip().length == 0 or not FileUtils.test(dir_path, FileTest.IS_DIR)
                return 0

            var files = new list of string
            try
                var dir = Dir.open(dir_path, 0)
                while true
                    name : unowned string? = dir.read_name()
                    if name == null
                        break
                    var fn = (!) name
                    var lower = fn.ascii_down()
                    if lower.has_suffix(".so") or lower.has_suffix(".dylib") or lower.has_suffix(".dll")
                        files.add(Path.build_filename(dir_path, fn))
            except e : FileError
                warning("Failed to scan driver directory %s: %s", dir_path, e.message)
                return 0

            files.sort(_compare_strings)

            var loaded_count = 0
            for var full_path in files
                if _loaded_paths.contains(full_path)
                    continue
                try
                    load_plugin_file(full_path)
                    loaded_count++
                except e : DriverError
                    warning("Skipping driver plugin %s: %s", full_path, e.message)
            return loaded_count

        /**
         * Returns ordered plugin search paths (GSLICER_DRIVER_PATH, build/exe dir, user dir, system dir).
         *
         * {{{ #!genie
         * uses GSlicer
         * var dirs = DriverRegistry.default_search_dirs()
         * assert(dirs.size >= 2)
         * }}}
         */
        def static default_search_dirs() : list of string
            var dirs = new list of string
            var seen = new HashSet of string

            env_paths : unowned string? = Environment.get_variable("GSLICER_DRIVER_PATH")
            if env_paths != null and ((!) env_paths).strip().length > 0
                var parts = ((!) env_paths).split(Path.SEARCHPATH_SEPARATOR_S)
                for var part in parts
                    _append_unique_dir(dirs, seen, part)

            try
                var exe_path = FileUtils.read_link("/proc/self/exe")
                var exe_dir = Path.get_dirname(exe_path)
                _append_unique_dir(dirs, seen, Path.build_filename(exe_dir, "drivers"))
                var parent_dir = Path.get_dirname(exe_dir)
                _append_unique_dir(dirs, seen, Path.build_filename(parent_dir, "drivers"))
                _append_unique_dir(dirs, seen, Path.build_filename(parent_dir, "lib64", "gslicer", "drivers"))
                _append_unique_dir(dirs, seen, Path.build_filename(parent_dir, "lib", "gslicer", "drivers"))
            except
                pass

            var user_dir = Path.build_filename(Environment.get_user_data_dir(), "gslicer", "drivers")
            _append_unique_dir(dirs, seen, user_dir)
            _append_unique_dir(dirs, seen, GSlicer.system_driver_dir())
            return dirs

        /**
         * Scans default plugin directories once and loads all discovered printer drivers.
         */
        def load_default_plugins() : int
            if _defaults_loaded
                return 0
            _defaults_loaded = true
            var count = 0
            for var dir in default_search_dirs()
                count += load_plugins_from_dir(dir)
            return count

        /**
         * Returns a snapshot list of all registered drivers.
         */
        def list_drivers() : list of PrinterDriver
            var out_list = new list of PrinterDriver
            for var d in _drivers
                out_list.add(d)
            return out_list

        /**
         * Looks up a registered driver by its driver_id.
         */
        def get_driver(driver_id : string) : PrinterDriver?
            var key = driver_id.strip().ascii_down()
            if _driver_map.has_key(key)
                return _driver_map.get(key)
            return null

        /**
         * Finds the first registered driver supporting model_id.
         */
        def find_driver_for_model(model_id : string) : PrinterDriver?
            var clean = model_id.strip()
            if clean.length == 0
                return null
            for var d in _drivers
                if d.supports_model(clean)
                    return d
            return null

        /**
         * Finds the registered driver responsible for profile.
         */
        def find_driver_for_profile(profile : PrinterProfile) : PrinterDriver?
            var did = profile.driver_id.strip().ascii_down()
            if did.length > 0 and _driver_map.has_key(did)
                return _driver_map.get(did)
            for var d in _drivers
                if d.matches_profile(profile)
                    return d
            return null

        /**
         * Finds the registered driver matching an output file path extension.
         */
        def find_driver_for_output_path(path : string) : PrinterDriver?
            for var d in _drivers
                if d.matches_output_path(path)
                    return d
            return null

        /**
         * Aggregates supported printer model templates across all loaded drivers.
         */
        def supported_models() : list of PrinterModelInfo
            var models = new list of PrinterModelInfo
            for var d in _drivers
                for var m in d.supported_models()
                    if m.driver_id.length == 0
                        m.driver_id = d.get_driver_id()
                    models.add(m)
            return models

        /**
         * Instantiates a PrinterProfile via whichever loaded driver handles model_id.
         */
        def create_profile_for_model(model_id : string, id : string, name : string, host : string = "", port : int = 0) : PrinterProfile raises DriverError
            var drv = find_driver_for_model(model_id)
            if drv == null
                raise new DriverError.MODEL_NOT_FOUND("No loaded driver supports printer model: " + model_id)
            var profile = ((!) drv).create_profile(model_id, id, name, host, port)
            if profile.driver_id.length == 0
                profile.driver_id = ((!) drv).get_driver_id()
            return profile

        /**
         * Runs LAN discovery across all loaded drivers that support discovery.
         */
        def discover_all_printers(timeout_ms : int = 1200) : list of DiscoveredPrinter
            var found = new list of DiscoveredPrinter
            for var d in _drivers
                if d.supports_discovery()
                    var items = d.discover_printers(timeout_ms)
                    for var item in items
                        if item.driver_id.length == 0
                            item.driver_id = d.get_driver_id()
                        found.add(item)
            return found

        def static _compare_strings(a : string, b : string) : int
            return strcmp(a, b)

        def static _append_unique_dir(dirs : list of (string), seen : HashSet of (string), raw : string)
            var clean = raw.strip()
            if clean.length > 0 and not seen.contains(clean)
                seen.add(clean)
                dirs.add(clean)

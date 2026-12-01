[indent=4]

uses GLib
uses Gee

namespace GSlicer

    /**
     * Error domain raised when configuring or loading printer profiles fails.
     *
     * {{{ #!genie
     * uses GSlicer
     * var caught = false
     * try
     *     raise new PrinterConfigError.UNSUPPORTED_MODEL("unknown")
     * except e : PrinterConfigError
     *     caught = e isa PrinterConfigError.UNSUPPORTED_MODEL
     * assert(caught)
     * }}}
     */
    exception PrinterConfigError
        UNSUPPORTED_MODEL
        INVALID_PROFILE
        IO_FAILED


    /**
     * Metadata describing a supported printer model template.
     *
     * {{{ #!genie
     * uses GSlicer
     * var m = new PrinterModelInfo("id", "Name", "Maker", "Desc", 8899)
     * assert(m.model_id == "id")
     * assert(m.default_port == 8899)
     * }}}
     */
    class PrinterModelInfo : Object
        prop model_id : string = ""
        prop display_name : string = ""
        prop manufacturer : string = ""
        prop description : string = ""
        prop default_port : int = 0

        /**
         * Creates a PrinterModelInfo entry.
         */
        construct(model_id : string = "", display_name : string = "", manufacturer : string = "", description : string = "", default_port : int = 0)
            self.model_id = model_id
            self.display_name = display_name
            self.manufacturer = manufacturer
            self.description = description
            self.default_port = default_port


    /**
     * Persistent multi-printer configuration store backed by GLib.KeyFile (printers.ini).
     *
     * Currently supports the FlashForge Adventurer 3 Lite model while allowing users
     * to configure, name, switch, and persist multiple printer instances.
     *
     * {{{ #!genie
     * uses GSlicer
     * var store = new PrinterStore("/tmp/nonexistent-gslicer-test.ini")
     * assert(store.printers.size == 1)
     * var active = store.get_active_printer()
     * assert(active.model == FlashForge.ADVENTURER_3_LITE_MODEL_ID)
     * }}}
     */
    class PrinterStore : Object
        prop config_path : string = ""
        prop printers : list of PrinterProfile
        prop active_printer_id : string = ""

        /**
         * Returns the XDG user config path for printers.ini.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = PrinterStore.default_config_path()
         * assert(p.has_suffix("gslicer/printers.ini") or p.has_suffix("gslicer\\printers.ini"))
         * }}}
         */
        def static default_config_path() : string
            return Path.build_filename(Environment.get_user_config_dir(), "gslicer", "printers.ini")

        /**
         * Lists supported printer models available for new printer creation.
         *
         * {{{ #!genie
         * uses GSlicer
         * var models = PrinterStore.supported_models()
         * assert(models.size == 1)
         * assert(models.get(0).model_id == FlashForge.ADVENTURER_3_LITE_MODEL_ID)
         * }}}
         */
        def static supported_models() : list of PrinterModelInfo
            var models = new list of PrinterModelInfo
            models.add(new PrinterModelInfo(
                FlashForge.ADVENTURER_3_LITE_MODEL_ID,
                "FlashForge Adventurer 3 Lite",
                "FlashForge",
                "150x150x150 mm center-origin, .gx format, TCP port 8899",
                FlashForge.DEFAULT_PORT))
            return models

        /**
         * Returns true if model_id is a currently supported printer model.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(PrinterStore.is_supported_model(FlashForge.ADVENTURER_3_LITE_MODEL_ID))
         * assert(PrinterStore.is_supported_model("adventurer-3-lite"))
         * assert(not PrinterStore.is_supported_model("unknown-printer"))
         * }}}
         */
        def static is_supported_model(model_id : string) : bool
            var clean = model_id.strip().ascii_down()
            return clean == FlashForge.ADVENTURER_3_LITE_MODEL_ID or clean == "adventurer-3-lite" or clean == "adv3-lite"

        /**
         * Instantiates a PrinterProfile from a supported model identifier.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var p = PrinterStore.create_from_model("adventurer-3-lite", "lab-1", "Lab Printer", "192.168.1.50", 8899)
         * assert(p.id == "lab-1")
         * assert(p.host == "192.168.1.50")
         * assert(p.uses_center_origin())
         * var threw = false
         * try
         *     PrinterStore.create_from_model("no-such-model", "x", "X")
         * except e : PrinterConfigError
         *     threw = e isa PrinterConfigError.UNSUPPORTED_MODEL
         * assert(threw)
         * }}}
         */
        def static create_from_model(model_id : string, id : string, name : string, host : string = "", port : int = 0) : PrinterProfile raises PrinterConfigError
            if not is_supported_model(model_id)
                raise new PrinterConfigError.UNSUPPORTED_MODEL("Unsupported printer model: " + model_id)
            return FlashForge.adventurer_3_lite_profile(id, name, host, port > 0 ? port : FlashForge.DEFAULT_PORT)

        /**
         * Initializes a PrinterStore at config_path with the default Adventurer 3 Lite profile.
         */
        construct(config_path : string? = null)
            self.config_path = config_path != null ? (!) config_path : default_config_path()
            self.printers = new list of PrinterProfile
            ensure_default_printer()

        /**
         * Ensures at least one valid Adventurer 3 Lite printer exists and active_printer_id is valid.
         */
        def ensure_default_printer()
            if printers.size == 0
                var def_p = FlashForge.adventurer_3_lite_profile()
                printers.add(def_p)
                active_printer_id = def_p.id
            else if get_printer(active_printer_id) == null
                active_printer_id = printers.get(0).id

        /**
         * Generates a unique lowercase slug ID from base_name not already in printers.
         *
         * {{{ #!genie
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-id-test.ini")
         * assert(store.make_unique_id("Adventurer 3 Lite") == "adventurer-3-lite-2")
         * assert(store.make_unique_id("Workshop Printer!") == "workshop-printer")
         * }}}
         */
        def make_unique_id(base_name : string) : string
            var sb = new GLib.StringBuilder()
            var lower = base_name.strip().ascii_down()
            var prev_dash = false
            var i = 0
            while i < lower.length
                var ch = lower[i]
                var is_alnum = (ch >= 'a' and ch <= 'z') or (ch >= '0' and ch <= '9')
                if is_alnum
                    sb.append_c(ch)
                    prev_dash = false
                else if not prev_dash and sb.len > 0
                    sb.append_c('-')
                    prev_dash = true
                i++
            var slug = sb.str
            while slug.has_suffix("-")
                slug = slug.substring(0, slug.length - 1)
            if slug.length == 0
                slug = "printer"
            if get_printer(slug) == null
                return slug
            var suffix = 2
            while true
                var candidate = @"$slug-$suffix"
                if get_printer(candidate) == null
                    return candidate
                suffix++

        /**
         * Returns the printer with the given id, or null if not found.
         */
        def get_printer(id : string) : PrinterProfile?
            for var p in printers
                if p.id == id
                    return p
            return null

        /**
         * Returns the currently active printer profile.
         */
        def get_active_printer() : PrinterProfile
            ensure_default_printer()
            var found = get_printer(active_printer_id)
            if found != null
                return (!) found
            return printers.get(0)

        /**
         * Selects the active printer by id; returns false if id is not configured.
         *
         * {{{ #!genie
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-active-test.ini")
         * var p2 = FlashForge.adventurer_3_lite_profile("adv3-2", "Second Adv3", "192.168.1.51")
         * store.add_printer(p2)
         * assert(store.set_active_printer("adv3-2"))
         * assert(store.get_active_printer().id == "adv3-2")
         * assert(not store.set_active_printer("missing"))
         * }}}
         */
        def set_active_printer(id : string) : bool
            if get_printer(id) == null
                return false
            active_printer_id = id
            return true

        /**
         * Adds a cloned printer profile, assigning a unique ID if needed, and returns its ID.
         *
         * {{{ #!genie
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-add-test.ini")
         * var p = FlashForge.adventurer_3_lite_profile("adventurer-3-lite", "Garage Adv3", "10.0.0.5")
         * var assigned = store.add_printer(p)
         * assert(assigned == "adventurer-3-lite-2")
         * assert(store.printers.size == 2)
         * }}}
         */
        def add_printer(profile : PrinterProfile) : string
            var copy = profile.clone()
            if copy.id.strip().length == 0 or get_printer(copy.id) != null
                var seed = copy.id.strip().length > 0 ? copy.id : copy.name
                copy.id = make_unique_id(seed)
            printers.add(copy)
            if printers.size == 1
                active_printer_id = copy.id
            return copy.id

        /**
         * Replaces the configured printer matching profile.id; returns true if updated.
         *
         * {{{ #!genie
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-upd-test.ini")
         * var p = store.get_active_printer().clone()
         * p.host = "192.168.1.99"
         * assert(store.update_printer(p))
         * assert(store.get_active_printer().host == "192.168.1.99")
         * }}}
         */
        def update_printer(profile : PrinterProfile) : bool
            var i = 0
            while i < printers.size
                if printers.get(i).id == profile.id
                    printers.set(i, profile.clone())
                    return true
                i++
            return false

        /**
         * Removes a printer by id unless it is the sole remaining printer.
         *
         * {{{ #!genie
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-rm-test.ini")
         * assert(not store.remove_printer("adventurer-3-lite"))
         * var p2 = FlashForge.adventurer_3_lite_profile("adv3-2", "Adv3 #2", "192.168.1.52")
         * store.add_printer(p2)
         * store.set_active_printer("adv3-2")
         * assert(store.remove_printer("adv3-2"))
         * assert(store.printers.size == 1)
         * assert(store.get_active_printer().id == "adventurer-3-lite")
         * }}}
         */
        def remove_printer(id : string) : bool
            if printers.size <= 1
                return false
            var i = 0
            while i < printers.size
                if printers.get(i).id == id
                    printers.remove_at(i)
                    if active_printer_id == id
                        active_printer_id = printers.get(0).id
                    return true
                i++
            return false

        /**
         * Serializes all configured printers and the active printer ID to INI format.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var store = new PrinterStore("/tmp/nonexistent-ini-test.ini")
         * var p2 = FlashForge.adventurer_3_lite_profile("adv3-shop", "Shop Adv3", "192.168.1.77", 8899)
         * p2.hotend_temp = 215
         * store.add_printer(p2)
         * store.set_active_printer("adv3-shop")
         * var ini = store.to_ini_string()
         * var reloaded = new PrinterStore("/tmp/nonexistent-ini-test.ini")
         * reloaded.load_from_ini_string(ini)
         * assert(reloaded.printers.size == 2)
         * assert(reloaded.get_active_printer().id == "adv3-shop")
         * assert(reloaded.get_active_printer().host == "192.168.1.77")
         * assert(reloaded.get_active_printer().hotend_temp == 215)
         * }}}
         */
        def to_ini_string() : string
            ensure_default_printer()
            var kf = new KeyFile()
            kf.set_string("general", "active_printer", active_printer_id)

            for var p in printers
                var grp = "printer:" + p.id
                kf.set_string(grp, "name", p.name)
                kf.set_string(grp, "model", p.model)
                kf.set_string(grp, "host", p.host)
                kf.set_integer(grp, "port", p.port)
                kf.set_double(grp, "bed_width", p.bed_width)
                kf.set_double(grp, "bed_depth", p.bed_depth)
                kf.set_double(grp, "bed_height", p.bed_height)
                kf.set_string(grp, "origin_mode", PrinterProfile.origin_mode_to_string(p.origin_mode))
                kf.set_string(grp, "dialect", PrinterProfile.dialect_to_string(p.dialect))
                kf.set_string(grp, "output_format", PrinterProfile.output_format_to_string(p.output_format))
                kf.set_string(grp, "transport", PrinterProfile.transport_to_string(p.transport))
                kf.set_double(grp, "nozzle_diameter", p.nozzle_diameter)
                kf.set_double(grp, "filament_diameter", p.filament_diameter)
                kf.set_integer(grp, "hotend_temp", p.hotend_temp)
                kf.set_integer(grp, "bed_temp", p.bed_temp)
                kf.set_integer(grp, "max_hotend_temp", p.max_hotend_temp)
                kf.set_integer(grp, "max_bed_temp", p.max_bed_temp)
                kf.set_string(grp, "start_gcode", _escape_newlines(p.start_gcode))
                kf.set_string(grp, "end_gcode", _escape_newlines(p.end_gcode))

            return kf.to_data()

        /**
         * Parses printer definitions from INI text, falling back to default if empty.
         */
        def load_from_ini_string(data : string) raises GLib.Error
            var kf = new KeyFile()
            kf.load_from_data(data, data.length, KeyFileFlags.NONE)

            var loaded = new list of PrinterProfile
            var groups = kf.get_groups()
            for var grp in groups
                if not grp.has_prefix("printer:")
                    continue
                var id = grp.substring(8).strip()
                if id.length == 0
                    continue
                var model = _read_str(kf, grp, "model", FlashForge.ADVENTURER_3_LITE_MODEL_ID)
                var name = _read_str(kf, grp, "name", id)
                var host = _read_str(kf, grp, "host", "")
                var port = _read_int(kf, grp, "port", FlashForge.DEFAULT_PORT)

                base_p : PrinterProfile
                if is_supported_model(model)
                    base_p = FlashForge.adventurer_3_lite_profile(id, name, host, port)
                else
                    base_p = new PrinterProfile()
                    base_p.id = id
                    base_p.name = name
                    base_p.model = model
                    base_p.host = host
                    base_p.port = port

                base_p.bed_width = _read_double(kf, grp, "bed_width", base_p.bed_width)
                base_p.bed_depth = _read_double(kf, grp, "bed_depth", base_p.bed_depth)
                base_p.bed_height = _read_double(kf, grp, "bed_height", base_p.bed_height)
                if kf.has_key(grp, "origin_mode")
                    base_p.origin_mode = PrinterProfile.origin_mode_from_string(_read_str(kf, grp, "origin_mode", "center"))
                if kf.has_key(grp, "dialect")
                    base_p.dialect = PrinterProfile.dialect_from_string(_read_str(kf, grp, "dialect", "flashforge-gx"))
                if kf.has_key(grp, "output_format")
                    base_p.output_format = PrinterProfile.output_format_from_string(_read_str(kf, grp, "output_format", "gx"))
                if kf.has_key(grp, "transport")
                    base_p.transport = PrinterProfile.transport_from_string(_read_str(kf, grp, "transport", "flashforge-tcp"))
                base_p.nozzle_diameter = _read_double(kf, grp, "nozzle_diameter", base_p.nozzle_diameter)
                base_p.filament_diameter = _read_double(kf, grp, "filament_diameter", base_p.filament_diameter)
                base_p.hotend_temp = _read_int(kf, grp, "hotend_temp", base_p.hotend_temp)
                base_p.bed_temp = _read_int(kf, grp, "bed_temp", base_p.bed_temp)
                base_p.max_hotend_temp = _read_int(kf, grp, "max_hotend_temp", base_p.max_hotend_temp)
                base_p.max_bed_temp = _read_int(kf, grp, "max_bed_temp", base_p.max_bed_temp)
                if kf.has_key(grp, "start_gcode")
                    base_p.start_gcode = _unescape_newlines(_read_str(kf, grp, "start_gcode", base_p.start_gcode))
                if kf.has_key(grp, "end_gcode")
                    base_p.end_gcode = _unescape_newlines(_read_str(kf, grp, "end_gcode", base_p.end_gcode))

                if base_p.validate()
                    loaded.add(base_p)

            printers = loaded
            if kf.has_group("general") and kf.has_key("general", "active_printer")
                active_printer_id = _read_str(kf, "general", "active_printer", "")
            ensure_default_printer()

        /**
         * Persists the printer configuration to config_path, creating parent directories.
         *
         * {{{ #!genie,throws
         * uses GLib, GSlicer
         * # var tmp = DirUtils.make_tmp("gslicer-printers-XXXXXX")
         * # var cfg = Path.build_filename(tmp, "printers.ini")
         * var store = new PrinterStore(cfg)
         * var p2 = FlashForge.adventurer_3_lite_profile("adv3-b", "Bench Adv3", "192.168.1.88")
         * store.add_printer(p2)
         * store.set_active_printer("adv3-b")
         * store.save()
         * var store2 = new PrinterStore(cfg)
         * store2.load()
         * assert(store2.printers.size == 2)
         * assert(store2.get_active_printer().host == "192.168.1.88")
         * # FileUtils.unlink(cfg)
         * # DirUtils.remove(tmp)
         * }}}
         */
        def save() raises GLib.Error
            var dir = Path.get_dirname(config_path)
            if dir.length > 0 and DirUtils.create_with_parents(dir, 0755) != 0
                raise new PrinterConfigError.IO_FAILED("Failed to create config directory: " + dir)
            FileUtils.set_contents(config_path, to_ini_string())

        /**
         * Loads printer configuration from config_path if it exists; otherwise keeps defaults.
         */
        def load() raises GLib.Error
            if not FileUtils.test(config_path, FileTest.EXISTS)
                ensure_default_printer()
                return
            content : string = ""
            FileUtils.get_contents(config_path, out content)
            load_from_ini_string(content)

        def static _escape_newlines(s : string) : string
            return s.replace("\\", "\\\\").replace("\r", "").replace("\n", "\\n")

        def static _unescape_newlines(s : string) : string
            var sb = new GLib.StringBuilder()
            var i = 0
            while i < s.length
                if s[i] == '\\' and i + 1 < s.length
                    var next = s[i + 1]
                    if next == 'n'
                        sb.append_c('\n')
                        i += 2
                        continue
                    else if next == '\\'
                        sb.append_c('\\')
                        i += 2
                        continue
                sb.append_c(s[i])
                i++
            return sb.str

        def static _read_str(kf : KeyFile, grp : string, key : string, fallback : string) : string
            try
                if kf.has_key(grp, key)
                    return kf.get_string(grp, key)
            except
                pass
            return fallback

        def static _read_int(kf : KeyFile, grp : string, key : string, fallback : int) : int
            try
                if kf.has_key(grp, key)
                    return kf.get_integer(grp, key)
            except
                pass
            return fallback

        def static _read_double(kf : KeyFile, grp : string, key : string, fallback : double) : double
            try
                if kf.has_key(grp, key)
                    return kf.get_double(grp, key)
            except
                pass
            return fallback

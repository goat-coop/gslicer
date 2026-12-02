[indent=4]

uses GLib
uses Gee
uses Gtk

namespace GSlicer

    /**
     * Main application window hosting the WebGL 3D viewport, printer controls, and slicer sidebar.
     */
    class MainWindow : Gtk.ApplicationWindow

        _store : PrinterStore
        _profile : PrinterProfile
        _settings : SliceSettings
        _viewport : Viewport
        _mesh : Mesh? = null
        _layers : list of SliceLayer
        _gcode : string = ""
        _syncing_ui : bool = false
        _busy_network : bool = false
        _slice_job : SliceJob? = null

        _cached_bounds_str : string = ""
        _cached_filament_mm : double = 0.0
        _cached_est_time_sec : int = 0
        _upload_start_us : int64 = 0
        _last_progress_pct : int = -1
        _last_progress_us : int64 = 0

        _printer_dropdown : Gtk.DropDown
        _printer_ids : list of string
        _printer_info_label : Gtk.Label
        _status_btn : Gtk.Button
        _print_btn : Gtk.Button

        _bed_x_spin : Gtk.SpinButton
        _bed_y_spin : Gtk.SpinButton
        _hotend_spin : Gtk.SpinButton
        _bed_temp_spin : Gtk.SpinButton
        _layer_height_spin : Gtk.SpinButton
        _perimeters_spin : Gtk.SpinButton
        _infill_spin : Gtk.SpinButton

        _slice_btn : Gtk.Button
        _export_btn : Gtk.Button
        _show_toolpaths_check : Gtk.CheckButton
        _layer_scale : Gtk.Scale
        _layer_label : Gtk.Label
        _status_label : Gtk.Label

        /**
         * Builds the header bar, WebGL 3D viewport, printer selector, and slicing sidebar.
         */
        construct(app : Gtk.Application)
            application = app
            title = "GSlicer"
            default_width = 1140
            default_height = 740

            DriverRegistry.get_default().load_default_plugins()
            _store = new PrinterStore()
            try
                _store.load()
            except e : GLib.Error
                warning("Failed to load printer configuration: %s", e.message)

            _profile = _store.get_active_printer().clone()
            _settings = new SliceSettings()
            _layers = new list of SliceLayer
            _printer_ids = new list of string

            _viewport = new Viewport()
            _viewport.set_bed_size(_profile.bed_width, _profile.bed_depth, _profile.bed_height, _profile.origin_mode)

            var header = new Gtk.HeaderBar()
            var open_btn = new Gtk.Button.with_label("Open STL…")
            open_btn.clicked.connect(_on_open_clicked)
            var demo_btn = new Gtk.Button.with_label("Demo Cube")
            demo_btn.clicked.connect(_load_demo_cube)
            var reset_btn = new Gtk.Button.with_label("Reset View")
            reset_btn.clicked.connect(_on_reset_view_clicked)

            header.pack_start(open_btn)
            header.pack_start(demo_btn)
            header.pack_start(reset_btn)

            _printer_dropdown = new Gtk.DropDown.from_strings({ _profile.name })
            _printer_dropdown.notify["selected"].connect(_on_printer_dropdown_changed)
            var printers_btn = new Gtk.Button.with_label("Printers…")
            printers_btn.clicked.connect(_on_configure_printers_clicked)
            header.pack_start(_printer_dropdown)
            header.pack_start(printers_btn)

            _print_btn = new Gtk.Button.with_label("Print")
            _print_btn.sensitive = false
            _print_btn.clicked.connect(_on_print_clicked)
            header.pack_end(_print_btn)

            _export_btn = new Gtk.Button.with_label("Export…")
            _export_btn.sensitive = false
            _export_btn.clicked.connect(_on_export_clicked)
            header.pack_end(_export_btn)
            set_titlebar(header)

            var root = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 0)
            _viewport.hexpand = true
            _viewport.vexpand = true
            root.append(_viewport)
            root.append(new Gtk.Separator(Gtk.Orientation.VERTICAL))

            var sidebar = new Gtk.Box(Gtk.Orientation.VERTICAL, 8)
            sidebar.width_request = 285
            sidebar.margin_start = 12
            sidebar.margin_end = 12
            sidebar.margin_top = 12
            sidebar.margin_bottom = 12

            var printer_row = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 6)
            _printer_info_label = new Gtk.Label("")
            _printer_info_label.xalign = 0.0f
            _printer_info_label.hexpand = true
            _printer_info_label.wrap = true
            _status_btn = new Gtk.Button.with_label("Status")
            _status_btn.clicked.connect(_on_printer_status_clicked)
            printer_row.append(_printer_info_label)
            printer_row.append(_status_btn)
            sidebar.append(printer_row)
            sidebar.append(new Gtk.Separator(Gtk.Orientation.HORIZONTAL))

            _bed_x_spin = _create_spin_row(sidebar, "Bed Width (mm)", 50.0, 500.0, 10.0, 0, _profile.bed_width)
            _bed_y_spin = _create_spin_row(sidebar, "Bed Depth (mm)", 50.0, 500.0, 10.0, 0, _profile.bed_depth)
            _bed_x_spin.value_changed.connect(_on_bed_size_changed)
            _bed_y_spin.value_changed.connect(_on_bed_size_changed)

            _hotend_spin = _create_spin_row(sidebar, "Nozzle Temp (°C)", 0.0, (double) _profile.max_hotend_temp, 5.0, 0, (double) _profile.hotend_temp)
            _bed_temp_spin = _create_spin_row(sidebar, "Bed Temp (°C)", 0.0, (double) _profile.max_bed_temp, 5.0, 0, (double) _profile.bed_temp)
            _hotend_spin.value_changed.connect(_on_printer_temps_changed)
            _bed_temp_spin.value_changed.connect(_on_printer_temps_changed)

            _layer_height_spin = _create_spin_row(sidebar, "Layer Height (mm)", 0.05, 0.80, 0.05, 2, _settings.layer_height)
            _perimeters_spin = _create_spin_row(sidebar, "Perimeters", 1.0, 10.0, 1.0, 0, (double) _settings.perimeters)
            _infill_spin = _create_spin_row(sidebar, "Infill (%)", 0.0, 100.0, 5.0, 0, (double) _settings.infill_percent)

            _layer_height_spin.value_changed.connect(_on_settings_changed)
            _perimeters_spin.value_changed.connect(_on_settings_changed)
            _infill_spin.value_changed.connect(_on_settings_changed)

            _slice_btn = new Gtk.Button.with_label("Slice")
            _slice_btn.sensitive = false
            _slice_btn.clicked.connect(_slice_current_mesh)
            sidebar.append(_slice_btn)

            sidebar.append(new Gtk.Separator(Gtk.Orientation.HORIZONTAL))

            _show_toolpaths_check = new Gtk.CheckButton.with_label("Show Toolpaths")
            _show_toolpaths_check.toggled.connect(_on_show_toolpaths_toggled)
            sidebar.append(_show_toolpaths_check)

            _layer_scale = new Gtk.Scale.with_range(Gtk.Orientation.HORIZONTAL, 0.0, 1.0, 1.0)
            _layer_scale.draw_value = false
            _layer_scale.sensitive = false
            _layer_scale.value_changed.connect(_on_layer_scale_changed)
            sidebar.append(_layer_scale)

            _layer_label = new Gtk.Label("Layer: -")
            _layer_label.xalign = 0.0f
            sidebar.append(_layer_label)

            _status_label = new Gtk.Label("No model loaded.\nOpen an STL file or click Demo Cube.")
            _status_label.wrap = true
            _status_label.xalign = 0.0f
            _status_label.valign = Gtk.Align.END
            _status_label.vexpand = true
            sidebar.append(_status_label)

            root.append(sidebar)
            set_child(root)

            _refresh_printer_controls()

        /**
         * Loads an STL file from disk, centers it on the print bed, and displays it.
         */
        def open_stl_path(path : string)
            try
                var mesh = StlParser.load_file(path)
                _apply_loaded_mesh(mesh)
            except e : GLib.Error
                _status_label.label = "Error loading STL:\n" + e.message

        def _create_spin_row(parent : Gtk.Box, label_text : string, min_val : double, max_val : double, step : double, digits : uint, initial : double) : Gtk.SpinButton
            var row = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 8)
            var lbl = new Gtk.Label(label_text)
            lbl.xalign = 0.0f
            lbl.hexpand = true
            var spin = new Gtk.SpinButton.with_range(min_val, max_val, step)
            spin.digits = digits
            spin.set_value(initial)
            row.append(lbl)
            row.append(spin)
            parent.append(row)
            return spin

        def _active_driver() : PrinterDriver?
            return DriverRegistry.get_default().find_driver_for_profile(_profile)

        def _has_network_driver() : bool
            var drv = _active_driver()
            return _profile.has_network() and drv != null and ((!) drv).supports_network()

        def _refresh_printer_controls()
            _syncing_ui = true
            _printer_ids.clear()
            var names = new array of string[_store.printers.size]
            active_idx : uint = 0
            var i = 0
            for var p in _store.printers
                _printer_ids.add(p.id)
                names[i] = p.name
                if p.id == _store.active_printer_id
                    active_idx = (uint) i
                i++
            _printer_dropdown.set_model(new Gtk.StringList(names))
            _printer_dropdown.set_selected(active_idx)

            _profile = _store.get_active_printer().clone()
            _bed_x_spin.set_value(_profile.bed_width)
            _bed_y_spin.set_value(_profile.bed_depth)
            _hotend_spin.set_range(0.0, (double) _profile.max_hotend_temp)
            _hotend_spin.set_value((double) _profile.hotend_temp)
            _bed_temp_spin.set_range(0.0, (double) _profile.max_bed_temp)
            _bed_temp_spin.set_value((double) _profile.bed_temp)
            _viewport.set_bed_size(_profile.bed_width, _profile.bed_depth, _profile.bed_height, _profile.origin_mode)
            _syncing_ui = false

            _update_printer_summary()
            _update_action_sensitivity()

        def _update_printer_summary()
            var orig = _profile.uses_center_origin() ? "Center" : "Corner"
            var net = _profile.has_network() ? @"$(_profile.host):$(_profile.port)" : "No IP set"
            _printer_info_label.label = @"$(_profile.file_extension()) · $orig · $net"
            _status_btn.sensitive = _has_network_driver() and not _busy_network

        def _update_action_sensitivity()
            var has_gcode = _gcode.length > 0
            var slicing = _slice_job != null
            var can_net = _has_network_driver()
            _slice_btn.sensitive = _mesh != null and not slicing
            _export_btn.sensitive = has_gcode and not slicing
            _print_btn.sensitive = has_gcode and can_net and not _busy_network and not slicing
            _status_btn.sensitive = can_net and not _busy_network

        def _on_printer_dropdown_changed(pspec : ParamSpec)
            if _syncing_ui
                return
            var sel = _printer_dropdown.get_selected()
            if sel >= (uint) _printer_ids.size
                return
            var id = _printer_ids.get((int) sel)
            if id == _profile.id
                return
            _store.set_active_printer(id)
            try
                _store.save()
            except e : GLib.Error
                warning("Failed to persist active printer: %s", e.message)
            _refresh_printer_controls()
            _recenter_existing_mesh(null)

        def _on_configure_printers_clicked()
            var dlg = new PrinterDialog(self, _store)
            dlg.printers_changed.connect(_on_printers_changed)
            dlg.present()

        def _on_printers_changed()
            _refresh_printer_controls()
            _recenter_existing_mesh(null)

        def _cache_mesh_bounds(m : Mesh)
            var b = m.bounds()
            var sz = b.size()
            var sx = GCodeEmitter.format_num(sz.x, "%.1f")
            var sy = GCodeEmitter.format_num(sz.y, "%.1f")
            var sz_str = GCodeEmitter.format_num(sz.z, "%.1f")
            _cached_bounds_str = @"$sx × $sy × $sz_str mm"

        def _recenter_existing_mesh(note : string?)
            if _mesh == null
                return
            var m = (!) _mesh
            m.center_on_bed_with_origin(_profile.bed_width, _profile.bed_depth, _profile.uses_center_origin())
            _cache_mesh_bounds(m)
            _clear_slice_state()
            _viewport.set_mesh(m)
            _viewport.set_show_mesh(true)
            _update_status(note)

        def _on_open_clicked()
            _pick_open_stl.begin()

        def _on_export_clicked()
            _pick_save_gcode.begin()

        def _on_reset_view_clicked()
            _viewport.reset_camera()

        def _load_demo_cube()
            var cube = StlParser.build_unit_cube(20.0)
            cube.name = "Demo Cube (20 mm)"
            _apply_loaded_mesh(cube)

        def _apply_loaded_mesh(mesh : Mesh)
            mesh.center_on_bed_with_origin(_profile.bed_width, _profile.bed_depth, _profile.uses_center_origin())
            _mesh = mesh
            _cache_mesh_bounds(mesh)
            _clear_slice_state()
            _slice_btn.sensitive = true
            _viewport.set_mesh(_mesh)
            _viewport.set_show_mesh(true)
            _update_status(null)

        def _clear_slice_state()
            if _slice_job != null
                ((!) _slice_job).cancel()
                _slice_job = null
            _layers.clear()
            _gcode = ""
            _cached_filament_mm = 0.0
            _cached_est_time_sec = 0
            _show_toolpaths_check.active = false
            _layer_scale.sensitive = false
            _layer_scale.set_range(0.0, 1.0)
            _layer_scale.set_value(0.0)
            _layer_label.label = "Layer: -"
            _viewport.set_toolpath_buffer(new array of float[0])
            _update_action_sensitivity()

        def _on_bed_size_changed()
            if _syncing_ui
                return
            _profile.bed_width = _bed_x_spin.get_value()
            _profile.bed_depth = _bed_y_spin.get_value()
            _viewport.set_bed_size(_profile.bed_width, _profile.bed_depth, _profile.bed_height, _profile.origin_mode)
            _recenter_existing_mesh(null)

        def _on_printer_temps_changed()
            if _syncing_ui
                return
            _profile.hotend_temp = _hotend_spin.get_value_as_int()
            _profile.bed_temp = _bed_temp_spin.get_value_as_int()

        def _on_settings_changed()
            _settings.layer_height = _layer_height_spin.get_value()
            _settings.first_layer_height = _settings.layer_height
            _settings.perimeters = _perimeters_spin.get_value_as_int()
            _settings.infill_percent = _infill_spin.get_value_as_int()

        def _slice_current_mesh()
            if _mesh == null or _slice_job != null
                return
            _on_settings_changed()
            if not _settings.validate() or not _profile.validate()
                _update_status("Invalid printer or slice settings.")
                return

            _clear_slice_state()
            var job = new SliceJob((!) _mesh, _settings)
            _slice_job = job
            _update_action_sensitivity()
            _update_status(@"Slicing 0 / $(job.total_layers) layers…")
            job.progress.connect(_on_slice_progress)
            job.finished.connect(_on_slice_finished)
            job.start()

        def _on_slice_progress(done : int, total : int)
            _update_status(@"Slicing $done / $total layers…")

        def _on_slice_finished(layers : list of SliceLayer)
            _slice_job = null
            _layers = layers
            if _layers.size == 0
                _clear_slice_state()
                _viewport.set_show_mesh(true)
                _update_action_sensitivity()
                _update_status("No layers generated for current settings.")
                return

            _gcode = GCodeEmitter.emit(_layers, _profile, _settings)
            _cached_filament_mm = GCodeEmitter.estimate_filament_mm(_gcode)
            _cached_est_time_sec = GCodeEmitter.estimate_print_time_sec(_layers, _settings)
            _update_action_sensitivity()
            if _layers.size > 1
                _layer_scale.set_range(0.0, (double) (_layers.size - 1))
                _layer_scale.set_value(0.0)
                _layer_scale.sensitive = true
            else
                _layer_scale.set_range(0.0, 1.0)
                _layer_scale.set_value(0.0)
                _layer_scale.sensitive = false

            _show_toolpaths_check.active = true
            _viewport.set_show_mesh(false)
            _update_layer_preview()
            _update_status(null)

        def _on_show_toolpaths_toggled()
            if _show_toolpaths_check.active and _layers.size > 0
                _viewport.set_show_mesh(false)
                _update_layer_preview()
            else
                _viewport.set_show_mesh(true)
                _viewport.set_toolpath_buffer(new array of float[0])

        def _on_layer_scale_changed()
            if _layers.size == 0
                return
            _update_layer_preview()

        def _update_layer_preview()
            if _layers.size == 0
                _layer_label.label = "Layer: -"
                _viewport.set_toolpath_buffer(new array of float[0])
                return

            var idx = (int) Math.round(_layer_scale.get_value())
            if idx < 0
                idx = 0
            if idx >= _layers.size
                idx = _layers.size - 1

            var layer = _layers.get(idx)
            var z_str = GCodeEmitter.format_num(layer.z, "%.2f")
            _layer_label.label = @"Layer $(idx + 1) / $(_layers.size) (Z = $z_str mm)"
            if _show_toolpaths_check.active
                _viewport.set_toolpath_buffer(layer.to_line_buffer())

        def _update_status(note : string?)
            if _mesh == null
                _status_label.label = note != null ? (!) note : "No model loaded."
                return

            var m = (!) _mesh
            var sb = new GLib.StringBuilder()
            sb.append(@"Model: $(m.name)\n")
            sb.append("Triangles: %d\n".printf(m.triangle_count()))
            sb.append(@"Bounds: $_cached_bounds_str")
            if _layers.size > 0
                var mins = _cached_est_time_sec / 60
                var secs = _cached_est_time_sec % 60
                sb.append(@"\nLayers: $(_layers.size)")
                sb.append("\nFilament: %s mm".printf(GCodeEmitter.format_num(_cached_filament_mm, "%.1f")))
                sb.append(@"\nEst. time: $(mins)m $(secs)s")
            if note != null and ((!) note).length > 0
                sb.append("\n" + (!) note)
            _status_label.label = sb.str

        def _build_payload(driver : PrinterDriver?) : array of uint8 raises GLib.Error
            if driver != null
                return ((!) driver).package_payload(_layers, _gcode, _profile, _settings, _mesh)
            return _gcode.data

        def _on_printer_status_clicked()
            var drv = _active_driver()
            if drv == null or not ((!) drv).supports_network() or not _profile.has_network() or _busy_network
                return
            _busy_network = true
            _update_action_sensitivity()
            _update_status(@"Querying $(_profile.host):$(_profile.port)…")
            _poll_printer_status.begin((!) drv, _profile.clone())

        def async _poll_printer_status(driver : PrinterDriver, profile : PrinterProfile)
            try
                var st = yield driver.fetch_status_async(profile)
                var msg = @"Printer: $(st.machine_status) | E0 $(st.nozzle_temp)/$(st.nozzle_target)°C | Bed $(st.bed_temp)/$(st.bed_target)°C"
                if st.total_bytes > 0
                    msg += " | %.0f%%".printf(st.progress_percent())
                _update_status(msg)
            except e : GLib.Error
                _update_status("Status check failed: " + e.message)
            finally
                _busy_network = false
                _update_action_sensitivity()

        def _on_print_clicked()
            var drv = _active_driver()
            if drv == null or not ((!) drv).supports_network() or _gcode.length == 0 or not _profile.has_network() or _busy_network
                return
            payload : array of uint8
            try
                payload = _build_payload(drv)
            except e : GLib.Error
                _update_status("Packaging failed: " + e.message)
                return

            var filename = _default_gcode_filename()
            _busy_network = true
            _upload_start_us = get_monotonic_time()
            _last_progress_pct = -1
            _last_progress_us = 0
            _update_action_sensitivity()
            _update_status(@"Uploading $filename to $(_profile.host):$(_profile.port)…")
            _send_to_printer.begin((!) drv, _profile.clone(), filename, payload)

        def _on_upload_progress(sent : int64, total : int64)
            var pct = total > 0 ? ((int) ((sent * 100) / total)) : 0
            var now = get_monotonic_time()
            if pct == _last_progress_pct and sent < total and (now - _last_progress_us) < 100000
                return
            _last_progress_pct = pct
            _last_progress_us = now

            var elapsed_s = ((double) (now - _upload_start_us)) / 1000000.0
            if elapsed_s > 0.05 and sent > 0
                var kbps = ((double) sent / 1024.0) / elapsed_s
                if kbps >= 1024.0
                    _update_status("Uploading: %d%% (%.2f MB/s)".printf(pct, kbps / 1024.0))
                else
                    _update_status("Uploading: %d%% (%.0f KB/s)".printf(pct, kbps))
            else
                _update_status(@"Uploading: $pct%")

        def async _send_to_printer(driver : PrinterDriver, profile : PrinterProfile, filename : string, payload : array of uint8)
            try
                var remote = yield driver.upload_file_async(profile, filename, payload, true, _on_upload_progress)
                var elapsed_s = ((double) (get_monotonic_time() - _upload_start_us)) / 1000000.0
                if elapsed_s > 0.01 and payload.length > 0
                    var kbps = ((double) payload.length / 1024.0) / elapsed_s
                    _update_status("Printing %s on %s (%.0f KB/s)".printf(remote, profile.name, kbps))
                else
                    _update_status(@"Printing $remote on $(profile.name)")
            except e : GLib.Error
                _update_status("Print upload failed: " + e.message)
            finally
                _busy_network = false
                _update_action_sensitivity()

        def async _pick_open_stl()
            var dialog = new Gtk.FileDialog()
            dialog.title = "Open STL Model"
            var filters = new GLib.ListStore(typeof(Gtk.FileFilter))
            var stl_filter = new Gtk.FileFilter()
            stl_filter.set_filter_name("STL Files (*.stl)")
            stl_filter.add_pattern("*.stl")
            stl_filter.add_pattern("*.STL")
            filters.append(stl_filter)
            dialog.filters = filters
            dialog.default_filter = stl_filter

            try
                var file = yield dialog.open(self, null)
                var path = file.get_path()
                if path != null
                    open_stl_path((!) path)
            except e : Gtk.DialogError
                pass
            except e : GLib.Error
                _update_status("Open failed: " + e.message)

        def async _pick_save_gcode()
            if _gcode.length == 0
                return
            var ext = _profile.file_extension()
            var dialog = new Gtk.FileDialog()
            dialog.title = @"Export Print File (*$ext)"
            dialog.initial_name = _default_gcode_filename()

            var filters = new GLib.ListStore(typeof(Gtk.FileFilter))
            var gcode_filter = new Gtk.FileFilter()
            gcode_filter.set_filter_name("Print Files (*.gx, *.gcode)")
            gcode_filter.add_pattern("*.gx")
            gcode_filter.add_pattern("*.gcode")
            if ext != ".gx" and ext != ".gcode"
                gcode_filter.add_pattern("*" + ext)
            filters.append(gcode_filter)
            dialog.filters = filters
            dialog.default_filter = gcode_filter

            try
                var file = yield dialog.save(self, null)
                var path = file.get_path()
                if path != null
                    var p = (!) path
                    var reg = DriverRegistry.get_default()
                    var drv = reg.find_driver_for_output_path(p)
                    if drv == null
                        drv = _active_driver()
                    if drv != null
                        var payload = _build_payload(drv)
                        ((!) drv).write_output_file(p, payload)
                    else
                        GCodeEmitter.write_file(p, _gcode)
                    _update_status("Exported: " + Path.get_basename(p))
            except e : Gtk.DialogError
                pass
            except e : GLib.Error
                _update_status("Export failed: " + e.message)

        def _default_gcode_filename() : string
            var ext = _profile.file_extension()
            if _mesh == null
                return "output" + ext
            var base_name = ((!) _mesh).name
            var lower = base_name.ascii_down()
            if lower.has_suffix(".stl") and base_name.length > 4
                return base_name.substring(0, base_name.length - 4) + ext
            return "output" + ext

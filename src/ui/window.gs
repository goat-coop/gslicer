[indent=4]

uses GLib
uses Gee
uses Gtk

namespace GSlicer

    /**
     * Main application window hosting the 3D viewport, slicing parameters, and layer preview.
     */
    class MainWindow : Gtk.ApplicationWindow

        _profile : PrinterProfile
        _settings : SliceSettings
        _viewport : Viewport
        _mesh : Mesh? = null
        _layers : list of SliceLayer
        _gcode : string = ""

        _bed_x_spin : Gtk.SpinButton
        _bed_y_spin : Gtk.SpinButton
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
         * Builds the header bar, 3D viewport, and right-hand slicing controls sidebar.
         */
        construct(app : Gtk.Application)
            application = app
            title = "GSlicer"
            default_width = 1100
            default_height = 720

            _profile = new PrinterProfile()
            _settings = new SliceSettings()
            _layers = new list of SliceLayer
            _viewport = new Viewport()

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

            _export_btn = new Gtk.Button.with_label("Export G-code…")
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
            sidebar.width_request = 270
            sidebar.margin_start = 12
            sidebar.margin_end = 12
            sidebar.margin_top = 12
            sidebar.margin_bottom = 12

            _bed_x_spin = _create_spin_row(sidebar, "Bed Width (mm)", 50.0, 500.0, 10.0, 0, _profile.bed_width)
            _bed_y_spin = _create_spin_row(sidebar, "Bed Depth (mm)", 50.0, 500.0, 10.0, 0, _profile.bed_depth)
            _bed_x_spin.value_changed.connect(_on_bed_size_changed)
            _bed_y_spin.value_changed.connect(_on_bed_size_changed)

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
            mesh.center_on_bed(_profile.bed_width, _profile.bed_depth)
            _mesh = mesh
            _clear_slice_state()
            _slice_btn.sensitive = true
            _viewport.set_mesh(_mesh)
            _viewport.set_show_mesh(true)
            _update_status(null)

        def _clear_slice_state()
            _layers.clear()
            _gcode = ""
            _export_btn.sensitive = false
            _show_toolpaths_check.active = false
            _layer_scale.sensitive = false
            _layer_scale.set_range(0.0, 1.0)
            _layer_scale.set_value(0.0)
            _layer_label.label = "Layer: -"
            _viewport.set_toolpath_buffer(new array of float[0])

        def _on_bed_size_changed()
            _profile.bed_width = _bed_x_spin.get_value()
            _profile.bed_depth = _bed_y_spin.get_value()
            _viewport.set_bed_size(_profile.bed_width, _profile.bed_depth)
            if _mesh != null
                var m = (!) _mesh
                m.center_on_bed(_profile.bed_width, _profile.bed_depth)
                _clear_slice_state()
                _viewport.set_mesh(m)
                _viewport.set_show_mesh(true)
                _update_status(null)

        def _on_settings_changed()
            _settings.layer_height = _layer_height_spin.get_value()
            _settings.first_layer_height = _settings.layer_height
            _settings.perimeters = _perimeters_spin.get_value_as_int()
            _settings.infill_percent = _infill_spin.get_value_as_int()

        def _slice_current_mesh()
            if _mesh == null
                return
            _on_settings_changed()
            if not _settings.validate() or not _profile.validate()
                _update_status("Invalid printer or slice settings.")
                return

            _layers = Slicer.slice_mesh((!) _mesh, _settings)
            if _layers.size == 0
                _clear_slice_state()
                _viewport.set_show_mesh(true)
                _update_status("No layers generated for current settings.")
                return

            _gcode = GCodeEmitter.emit(_layers, _profile, _settings)
            _export_btn.sensitive = true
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
            var b = m.bounds()
            var sz = b.size()
            var sb = new GLib.StringBuilder()
            sb.append(@"Model: $(m.name)\n")
            sb.append("Triangles: %d\n".printf(m.triangle_count()))
            var sx = GCodeEmitter.format_num(sz.x, "%.1f")
            var sy = GCodeEmitter.format_num(sz.y, "%.1f")
            var sz_str = GCodeEmitter.format_num(sz.z, "%.1f")
            sb.append(@"Bounds: $sx × $sy × $sz_str mm")
            if _layers.size > 0
                var fil_mm = GCodeEmitter.estimate_filament_mm(_gcode)
                sb.append(@"\nLayers: $(_layers.size)")
                sb.append("\nFilament: %s mm".printf(GCodeEmitter.format_num(fil_mm, "%.1f")))
            if note != null and ((!) note).length > 0
                sb.append("\n" + (!) note)
            _status_label.label = sb.str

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
            var dialog = new Gtk.FileDialog()
            dialog.title = "Export G-code"
            dialog.initial_name = _default_gcode_filename()

            var filters = new GLib.ListStore(typeof(Gtk.FileFilter))
            var gcode_filter = new Gtk.FileFilter()
            gcode_filter.set_filter_name("G-code Files (*.gcode, *.gx)")
            gcode_filter.add_pattern("*.gcode")
            gcode_filter.add_pattern("*.gx")
            filters.append(gcode_filter)
            dialog.filters = filters
            dialog.default_filter = gcode_filter

            try
                var file = yield dialog.save(self, null)
                var path = file.get_path()
                if path != null
                    GCodeEmitter.write_file((!) path, _gcode)
                    _update_status("Exported: " + Path.get_basename((!) path))
            except e : Gtk.DialogError
                pass
            except e : GLib.Error
                _update_status("Export failed: " + e.message)

        def _default_gcode_filename() : string
            if _mesh == null
                return "output.gcode"
            var base_name = ((!) _mesh).name
            var lower = base_name.ascii_down()
            if lower.has_suffix(".stl") and base_name.length > 4
                return base_name.substring(0, base_name.length - 4) + ".gcode"
            return "output.gcode"

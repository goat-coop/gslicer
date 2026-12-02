[indent=4]

uses GLib
uses Gee
uses Gtk

namespace GSlicer

    /**
     * Dialog for configuring multiple printers, LAN discovery, and connection testing.
     */
    class PrinterDialog : Gtk.Window

        /**
         * Emitted whenever configured printers are added, edited, removed, or saved.
         */
        event printers_changed()

        _store : PrinterStore
        _models : list of PrinterModelInfo
        _selected_id : string = ""
        _updating_form : bool = false

        _list_box : Gtk.ListBox
        _row_ids : list of string

        _name_entry : Gtk.Entry
        _model_dropdown : Gtk.DropDown
        _host_entry : Gtk.Entry
        _port_spin : Gtk.SpinButton
        _bed_x_spin : Gtk.SpinButton
        _bed_y_spin : Gtk.SpinButton
        _bed_z_spin : Gtk.SpinButton
        _hotend_spin : Gtk.SpinButton
        _bed_temp_spin : Gtk.SpinButton
        _origin_label : Gtk.Label
        _feedback_label : Gtk.Label

        _remove_btn : Gtk.Button
        _discover_btn : Gtk.Button
        _test_btn : Gtk.Button
        _save_btn : Gtk.Button

        /**
         * Creates the multi-printer configuration dialog transient for parent.
         */
        construct(parent : Gtk.Window, store : PrinterStore)
            Object(
                title: "Configure Printers",
                transient_for: parent,
                modal: true,
                default_width: 720,
                default_height: 480)

            _store = store
            _models = PrinterStore.supported_models()
            _row_ids = new list of string
            _selected_id = _store.get_active_printer().id

            var outer = new Gtk.Box(Gtk.Orientation.VERTICAL, 0)
            var split = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 0)
            split.vexpand = true

            // Left pane: configured printer list + Add / Remove
            var left = new Gtk.Box(Gtk.Orientation.VERTICAL, 8)
            left.width_request = 230
            left.margin_start = 12
            left.margin_end = 12
            left.margin_top = 12
            left.margin_bottom = 12

            var list_title = new Gtk.Label("Configured Printers")
            list_title.xalign = 0.0f
            left.append(list_title)

            var scroller = new Gtk.ScrolledWindow()
            scroller.vexpand = true
            scroller.hexpand = true
            _list_box = new Gtk.ListBox()
            _list_box.selection_mode = Gtk.SelectionMode.SINGLE
            _list_box.row_selected.connect(_on_row_selected)
            scroller.set_child(_list_box)
            left.append(scroller)

            var list_btns = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 6)
            var add_btn = new Gtk.Button.with_label("Add Printer")
            add_btn.hexpand = true
            add_btn.clicked.connect(_on_add_clicked)
            _remove_btn = new Gtk.Button.with_label("Remove")
            _remove_btn.clicked.connect(_on_remove_clicked)
            list_btns.append(add_btn)
            list_btns.append(_remove_btn)
            left.append(list_btns)

            split.append(left)
            split.append(new Gtk.Separator(Gtk.Orientation.VERTICAL))

            // Right pane: printer profile fields
            var right_scroll = new Gtk.ScrolledWindow()
            right_scroll.hexpand = true
            right_scroll.vexpand = true

            var form = new Gtk.Box(Gtk.Orientation.VERTICAL, 10)
            form.margin_start = 16
            form.margin_end = 16
            form.margin_top = 12
            form.margin_bottom = 12

            _name_entry = _add_entry_row(form, "Printer Name", "Printer Name")

            var model_names = new array of string[_models.size]
            var mi = 0
            while mi < _models.size
                model_names[mi] = _models.get(mi).display_name
                mi++
            _model_dropdown = new Gtk.DropDown.from_strings(model_names)
            _model_dropdown.hexpand = true
            _add_labeled_widget(form, "Printer Model", _model_dropdown)

            _host_entry = _add_entry_row(form, "Host / IP Address", "192.168.1.50")
            _port_spin = _add_spin_row(form, "Port", 0.0, 65535.0, 1.0, 0, 8899.0)

            var net_actions = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 8)
            _discover_btn = new Gtk.Button.with_label("Discover LAN")
            _discover_btn.clicked.connect(_on_discover_clicked)
            _discover_btn.sensitive = _any_driver_supports_discovery()
            _test_btn = new Gtk.Button.with_label("Test Connection")
            _test_btn.clicked.connect(_on_test_clicked)
            net_actions.append(_discover_btn)
            net_actions.append(_test_btn)
            form.append(net_actions)

            form.append(new Gtk.Separator(Gtk.Orientation.HORIZONTAL))

            _bed_x_spin = _add_spin_row(form, "Bed Width (mm)", 50.0, 500.0, 5.0, 0, 150.0)
            _bed_y_spin = _add_spin_row(form, "Bed Depth (mm)", 50.0, 500.0, 5.0, 0, 150.0)
            _bed_z_spin = _add_spin_row(form, "Build Height (mm)", 50.0, 600.0, 5.0, 0, 150.0)
            _hotend_spin = _add_spin_row(form, "Nozzle Temp (°C)", 0.0, 300.0, 5.0, 0, 205.0)
            _bed_temp_spin = _add_spin_row(form, "Bed Temp (°C)", 0.0, 120.0, 5.0, 0, 60.0)

            _origin_label = new Gtk.Label("")
            _origin_label.xalign = 0.0f
            _origin_label.wrap = true
            form.append(_origin_label)

            _feedback_label = new Gtk.Label("")
            _feedback_label.xalign = 0.0f
            _feedback_label.wrap = true
            _feedback_label.vexpand = true
            _feedback_label.valign = Gtk.Align.END
            form.append(_feedback_label)

            right_scroll.set_child(form)
            split.append(right_scroll)
            outer.append(split)

            outer.append(new Gtk.Separator(Gtk.Orientation.HORIZONTAL))
            var footer = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 8)
            footer.margin_start = 12
            footer.margin_end = 12
            footer.margin_top = 8
            footer.margin_bottom = 8
            footer.halign = Gtk.Align.END

            var close_btn = new Gtk.Button.with_label("Close")
            close_btn.clicked.connect(_on_close_clicked)
            _save_btn = new Gtk.Button.with_label("Save Changes")
            _save_btn.clicked.connect(_on_save_clicked)
            footer.append(_save_btn)
            footer.append(close_btn)
            outer.append(footer)

            set_child(outer)
            _rebuild_printer_list()

        def _any_driver_supports_discovery() : bool
            for var d in DriverRegistry.get_default().list_drivers()
                if d.supports_discovery()
                    return true
            return false

        def _find_model_index(model_id : string) : uint
            var clean = model_id.strip().ascii_down()
            i : uint = 0
            while i < (uint) _models.size
                if _models.get((int) i).model_id.ascii_down() == clean
                    return i
                i++
            return 0

        def _add_labeled_widget(parent : Gtk.Box, label_text : string, widget : Gtk.Widget)
            var row = new Gtk.Box(Gtk.Orientation.HORIZONTAL, 8)
            var lbl = new Gtk.Label(label_text)
            lbl.width_request = 140
            lbl.xalign = 0.0f
            row.append(lbl)
            row.append(widget)
            parent.append(row)

        def _add_entry_row(parent : Gtk.Box, label_text : string, placeholder : string) : Gtk.Entry
            var entry = new Gtk.Entry()
            entry.hexpand = true
            entry.placeholder_text = placeholder
            _add_labeled_widget(parent, label_text, entry)
            return entry

        def _add_spin_row(parent : Gtk.Box, label_text : string, min_v : double, max_v : double, step : double, digits : uint, init_v : double) : Gtk.SpinButton
            var spin = new Gtk.SpinButton.with_range(min_v, max_v, step)
            spin.digits = digits
            spin.hexpand = true
            spin.set_value(init_v)
            _add_labeled_widget(parent, label_text, spin)
            return spin

        def _rebuild_printer_list()
            _updating_form = true
            while true
                var first = _list_box.get_first_child()
                if first == null
                    break
                _list_box.remove(first)
            _row_ids.clear()

            var selected_idx = 0
            var idx = 0
            for var p in _store.printers
                _row_ids.add(p.id)
                var box = new Gtk.Box(Gtk.Orientation.VERTICAL, 2)
                box.margin_start = 6
                box.margin_end = 6
                box.margin_top = 4
                box.margin_bottom = 4
                var title_lbl = new Gtk.Label(p.name)
                title_lbl.xalign = 0.0f
                var sub = p.host.strip().length > 0 ? @"$(p.host):$(p.port)" : "No IP configured"
                var sub_lbl = new Gtk.Label(sub)
                sub_lbl.xalign = 0.0f
                box.append(title_lbl)
                box.append(sub_lbl)
                _list_box.append(box)
                if p.id == _selected_id
                    selected_idx = idx
                idx++

            _remove_btn.sensitive = _store.printers.size > 1
            _updating_form = false

            if _store.printers.size > 0
                var row = _list_box.get_row_at_index(selected_idx)
                if row != null
                    _list_box.select_row(row)
                _load_printer_into_form(_store.printers.get(selected_idx))

        def _on_row_selected(row : Gtk.ListBoxRow?)
            if _updating_form or row == null
                return
            var idx = ((!) row).get_index()
            if idx >= 0 and idx < _row_ids.size
                _selected_id = _row_ids.get(idx)
                var p = _store.get_printer(_selected_id)
                if p != null
                    _load_printer_into_form((!) p)

        def _load_printer_into_form(p : PrinterProfile)
            _updating_form = true
            _selected_id = p.id
            _name_entry.text = p.name
            _model_dropdown.set_selected(_find_model_index(p.model))
            _host_entry.text = p.host

            var drv = DriverRegistry.get_default().find_driver_for_profile(p)
            var def_port = drv != null ? ((!) drv).default_port() : 0
            _port_spin.set_value(p.port > 0 ? (double) p.port : (double) def_port)

            _bed_x_spin.set_value(p.bed_width)
            _bed_y_spin.set_value(p.bed_depth)
            _bed_z_spin.set_value(p.bed_height)
            _hotend_spin.set_range(0.0, (double) p.max_hotend_temp)
            _hotend_spin.set_value((double) p.hotend_temp)
            _bed_temp_spin.set_range(0.0, (double) p.max_bed_temp)
            _bed_temp_spin.set_value((double) p.bed_temp)

            var orig = p.uses_center_origin() ? "Center (0, 0)" : "Corner (0, 0)"
            var ext = p.file_extension()
            var drv_name = drv != null ? ((!) drv).get_display_name() : "Built-in"
            _origin_label.label = @"Origin: $orig · Format: $ext · Driver: $drv_name"
            _test_btn.sensitive = drv != null and ((!) drv).supports_network()
            _updating_form = false

        def _save_form_to_store() : bool
            var existing = _store.get_printer(_selected_id)
            if existing == null
                return false
            var p = ((!) existing).clone()
            var new_name = _name_entry.text.strip()
            p.name = new_name.length > 0 ? new_name : p.name
            p.host = _host_entry.text.strip()
            p.port = _port_spin.get_value_as_int()
            p.bed_width = _bed_x_spin.get_value()
            p.bed_depth = _bed_y_spin.get_value()
            p.bed_height = _bed_z_spin.get_value()
            p.hotend_temp = _hotend_spin.get_value_as_int()
            p.bed_temp = _bed_temp_spin.get_value_as_int()

            if not p.validate()
                _feedback_label.label = "Invalid printer dimensions, port, or temperature limits."
                return false

            _store.update_printer(p)
            try
                _store.save()
                _feedback_label.label = "Saved printer profile."
                _rebuild_printer_list()
                printers_changed()
                return true
            except e : GLib.Error
                _feedback_label.label = "Failed to save configuration: " + e.message
                return false

        def _on_add_clicked()
            if _models.size == 0
                return
            var sel_idx = (int) _model_dropdown.get_selected()
            if sel_idx < 0 or sel_idx >= _models.size
                sel_idx = 0
            var m = _models.get(sel_idx)
            var count = _store.printers.size + 1
            var new_id = _store.make_unique_id(m.model_id)
            try
                var p = PrinterStore.create_from_model(m.model_id, new_id, @"$(m.display_name) #$count", "", m.default_port)
                _selected_id = _store.add_printer(p)
                try
                    _store.save()
                except e : GLib.Error
                    _feedback_label.label = "Added in memory (save failed: " + e.message + ")"
                _rebuild_printer_list()
                printers_changed()
            except e : GLib.Error
                _feedback_label.label = "Failed to add printer: " + e.message

        def _on_remove_clicked()
            if _selected_id.length == 0
                return
            if not _store.remove_printer(_selected_id)
                _feedback_label.label = "At least one printer must remain configured."
                return
            _selected_id = _store.get_active_printer().id
            try
                _store.save()
                _feedback_label.label = "Removed printer."
            except e : GLib.Error
                _feedback_label.label = "Removed in memory (save failed: " + e.message + ")"
            _rebuild_printer_list()
            printers_changed()

        def _on_save_clicked()
            _save_form_to_store()

        def _on_close_clicked()
            close()

        def _on_discover_clicked()
            _feedback_label.label = "Scanning LAN for printers…"
            var found = DriverRegistry.get_default().discover_all_printers(900)
            if found.size == 0
                _feedback_label.label = "No network printers answered LAN discovery. Enter IP manually."
                return
            var first = found.get(0)
            _host_entry.text = first.ip
            _port_spin.set_value((double) first.port)
            if first.model_id.length > 0
                _model_dropdown.set_selected(_find_model_index(first.model_id))
            if first.name.length > 0 and _name_entry.text.strip().length == 0
                _name_entry.text = first.name
            _feedback_label.label = @"Discovered $(found.size) printer(s): $(first.name) at $(first.ip):$(first.port)"

        def _on_test_clicked()
            var host = _host_entry.text.strip()
            var port = _port_spin.get_value_as_int()
            if host.length == 0
                _feedback_label.label = "Enter a printer IP / hostname first."
                return
            var existing = _store.get_printer(_selected_id)
            if existing == null
                return
            var probe_profile = ((!) existing).clone()
            probe_profile.host = host
            probe_profile.port = port
            var drv = DriverRegistry.get_default().find_driver_for_profile(probe_profile)
            if drv == null or not ((!) drv).supports_network()
                _feedback_label.label = "Selected printer driver does not support network testing."
                return

            _test_btn.sensitive = false
            _feedback_label.label = @"Connecting to $host:$port…"
            _run_test_connection.begin((!) drv, probe_profile)

        def async _run_test_connection(driver : PrinterDriver, profile : PrinterProfile)
            try
                var info = yield driver.fetch_info_async(profile)
                var msg = new GLib.StringBuilder()
                msg.append(@"Connected: $(info.machine_type)")
                if info.machine_name.length > 0
                    msg.append(@" ($(info.machine_name))")
                if info.firmware.length > 0
                    msg.append(@" · FW $(info.firmware)")
                if info.serial_number.length > 0
                    msg.append(@" · SN $(info.serial_number)")
                _feedback_label.label = msg.str
            except e : GLib.Error
                _feedback_label.label = "Connection failed: " + e.message
            finally
                _test_btn.sensitive = true

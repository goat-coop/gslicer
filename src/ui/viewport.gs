[indent=4]

uses GLib
uses Gtk
uses Gdk
uses WebKit
uses JSC

namespace GSlicer

    /**
     * WebKit WebGL 3D viewport widget for inspecting the build plate, meshes, and toolpaths.
     *
     * Embeds the standalone HTML5/WebGL viewer from GResource (/org/gslicer/web/viewport.html)
     * and drives it with JSON messages from ViewportProtocol so the same viewer can later run
     * in remote web browser windows.
     */
    class Viewport : Gtk.Box

        prop camera : CameraState

        _webview : WebKit.WebView
        _page_ready : bool = false

        _bed_width : double = 150.0
        _bed_depth : double = 150.0
        _bed_height : double = 150.0
        _origin_mode : OriginMode = OriginMode.CORNER

        _mesh_data : array of float = new array of float[0]
        _toolpath_data : array of float = new array of float[0]
        _show_mesh : bool = true

        /**
         * Initializes the WebGL WebView viewport and loads the bundled viewer page.
         */
        construct()
            Object(orientation: Gtk.Orientation.VERTICAL, spacing: 0)
            camera = new CameraState(_bed_width, _bed_depth)
            hexpand = true
            vexpand = true

            _webview = new WebKit.WebView()
            _webview.hexpand = true
            _webview.vexpand = true

            var settings = _webview.get_settings()
            settings.enable_webgl = true
            settings.enable_javascript = true
            settings.hardware_acceleration_policy = WebKit.HardwareAccelerationPolicy.ALWAYS

            bg : Gdk.RGBA = { 0.13f, 0.14f, 0.17f, 1.0f }
            _webview.set_background_color(bg)

            var ucm = _webview.get_user_content_manager()
            ucm.register_script_message_handler("gslicer", null)
            ucm.script_message_received["gslicer"].connect(_on_js_message)

            _webview.load_changed.connect(_on_load_changed)
            append(_webview)

            _load_viewer_html()

        /**
         * Updates build plate dimensions and coordinate origin mode.
         */
        def set_bed_size(width : double, depth : double, height : double = 150.0, origin_mode : OriginMode = OriginMode.CORNER)
            _bed_width = width > 1.0 ? width : 1.0
            _bed_depth = depth > 1.0 ? depth : 1.0
            _bed_height = height > 1.0 ? height : 1.0
            _origin_mode = origin_mode
            camera.reset_with_origin(_bed_width, _bed_depth, _origin_mode == OriginMode.CENTER)
            if _page_ready
                _dispatch_json(ViewportProtocol.build_bed_json(_bed_width, _bed_depth, _bed_height, _origin_mode))

        /**
         * Uploads or clears the displayed triangle mesh buffer.
         */
        def set_mesh(mesh : Mesh?)
            if mesh == null
                _mesh_data = new array of float[0]
            else
                _mesh_data = ((!) mesh).to_vertex_normal_buffer()
            if _page_ready
                _dispatch_json(ViewportProtocol.build_mesh_json(_mesh_data, _show_mesh))

        /**
         * Sets interleaved line vertices (x, y, z, r, g, b) for toolpath preview.
         */
        def set_toolpath_buffer(data : array of float)
            if data == null
                _toolpath_data = new array of float[0]
            else
                _toolpath_data = data
            if _page_ready
                _dispatch_json(ViewportProtocol.build_toolpath_json(_toolpath_data))

        /**
         * Toggles visibility of the shaded 3D mesh.
         */
        def set_show_mesh(visible : bool)
            _show_mesh = visible
            if _page_ready
                _dispatch_json(ViewportProtocol.build_visibility_json(_show_mesh))

        /**
         * Resets the camera to frame the active build plate.
         */
        def reset_camera()
            camera.reset_with_origin(_bed_width, _bed_depth, _origin_mode == OriginMode.CENTER)
            if _page_ready
                _dispatch_json(ViewportProtocol.build_reset_camera_json())

        def _load_viewer_html()
            try
                var bytes = GLib.resources_lookup_data("/org/gslicer/web/viewport.html", ResourceLookupFlags.NONE)
                raw : unowned array of uint8 = bytes.get_data()
                var buf = new array of uint8[raw.length + 1]
                if raw.length > 0
                    GLib.Memory.copy(buf, raw, raw.length)
                buf[raw.length] = 0
                _webview.load_html((string) buf, null)
            except e : GLib.Error
                warning("Failed to load embedded WebGL viewport HTML: %s", e.message)
                _webview.load_html("<html><body style='background:#21242b;color:#e06c75;font-family:sans-serif;padding:24px;'>Failed to load 3D viewport resource.</body></html>", null)

        def _on_load_changed(load_event : WebKit.LoadEvent)
            if load_event == WebKit.LoadEvent.FINISHED
                _page_ready = true
                _sync_all_state()

        def _on_js_message(val : JSC.Value)
            if not _page_ready
                _page_ready = true
                _sync_all_state()

        def _sync_all_state()
            _dispatch_json(ViewportProtocol.build_bed_json(_bed_width, _bed_depth, _bed_height, _origin_mode))
            if _mesh_data.length > 0
                _dispatch_json(ViewportProtocol.build_mesh_json(_mesh_data, _show_mesh))
            if _toolpath_data.length > 0
                _dispatch_json(ViewportProtocol.build_toolpath_json(_toolpath_data))
            _dispatch_json(ViewportProtocol.build_visibility_json(_show_mesh))

        def _dispatch_json(json_msg : string)
            if not _page_ready
                return
            var js = ViewportProtocol.wrap_dispatch_js(json_msg)
            _webview.evaluate_javascript.begin(js, -1, null, null, null, _on_eval_done)

        def _on_eval_done(obj : GLib.Object?, res : AsyncResult)
            try
                _webview.evaluate_javascript.end(res)
            except e : GLib.Error
                warning("WebGL viewport JS dispatch failed: %s", e.message)

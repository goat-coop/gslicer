[indent=4]

uses GLib

namespace GSlicer

    /**
     * Serializes 3D viewport state and binary geometry buffers for the WebGL WebView.
     *
     * Designed as a transport-agnostic JSON message protocol so the same HTML/WebGL
     * viewer can run inside a local GTK WebKit.WebView or a remote browser client.
     */
    class ViewportProtocol : Object

        /**
         * Encodes a float array as little-endian IEEE 754 bytes in Base64.
         *
         * {{{ #!genie
         * uses GSlicer
         * arr : array of float = { 1.0f, -2.5f, 3.25f }
         * var b64 = ViewportProtocol.encode_float_array_base64(arr)
         * assert(b64.length > 0)
         * var rt = ViewportProtocol.decode_float_array_base64(b64)
         * assert(rt.length == 3)
         * assert(Math.fabs(rt[0] - 1.0f) < 1.0e-6)
         * assert(Math.fabs(rt[1] - (-2.5f)) < 1.0e-6)
         * assert(Math.fabs(rt[2] - 3.25f) < 1.0e-6)
         * assert(ViewportProtocol.encode_float_array_base64(new array of float[0]) == "")
         * }}}
         */
        def static encode_float_array_base64(data : array of float) : string
            if data.length == 0
                return ""
            var byte_len = data.length * (int) sizeof(float)
            var bytes = new array of uint8[byte_len]
            GLib.Memory.copy(bytes, data, byte_len)
            return GLib.Base64.encode(bytes)

        /**
         * Decodes a Base64 string of little-endian IEEE 754 floats back to an array of float.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(ViewportProtocol.decode_float_array_base64("").length == 0)
         * }}}
         */
        def static decode_float_array_base64(b64 : string) : array of float
            if b64.length == 0
                return new array of float[0]
            var bytes = GLib.Base64.decode(b64)
            var count = bytes.length / (int) sizeof(float)
            if count <= 0
                return new array of float[0]
            var out_arr = new array of float[count]
            GLib.Memory.copy(out_arr, bytes, count * (int) sizeof(float))
            return out_arr

        /**
         * Builds a JSON message updating build plate dimensions and coordinate origin.
         *
         * {{{ #!genie
         * uses GSlicer
         * var msg = ViewportProtocol.build_bed_json(150.0, 150.0, 150.0, OriginMode.CENTER)
         * assert(msg.contains("\"type\":\"bed\""))
         * assert(msg.contains("\"width\":150.000"))
         * assert(msg.contains("\"origin\":\"center\""))
         * }}}
         */
        def static build_bed_json(width : double, depth : double, height : double, origin_mode : OriginMode) : string
            var w = GCodeEmitter.format_num(width)
            var d = GCodeEmitter.format_num(depth)
            var h = GCodeEmitter.format_num(height)
            var origin = PrinterProfile.origin_mode_to_string(origin_mode)
            return @"{\"type\":\"bed\",\"width\":$w,\"depth\":$d,\"height\":$h,\"origin\":\"$origin\"}"

        /**
         * Builds a JSON message uploading interleaved mesh vertex/normal floats (px,py,pz,nx,ny,nz).
         *
         * {{{ #!genie
         * uses GSlicer
         * arr : array of float = { 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f }
         * var msg = ViewportProtocol.build_mesh_json(arr, true)
         * assert(msg.contains("\"type\":\"mesh\""))
         * assert(msg.contains("\"visible\":true"))
         * assert(msg.contains("\"floats_b64\":\""))
         * }}}
         */
        def static build_mesh_json(vertex_normals : array of float, visible : bool = true) : string
            var b64 = encode_float_array_base64(vertex_normals)
            var vis = visible ? "true" : "false"
            return @"{\"type\":\"mesh\",\"floats_b64\":\"$b64\",\"visible\":$vis}"

        /**
         * Builds a JSON message uploading interleaved toolpath line floats (x,y,z,r,g,b).
         *
         * {{{ #!genie
         * uses GSlicer
         * arr : array of float = { 0.0f, 0.0f, 0.2f, 1.0f, 0.5f, 0.1f, 10.0f, 0.0f, 0.2f, 1.0f, 0.5f, 0.1f }
         * var msg = ViewportProtocol.build_toolpath_json(arr)
         * assert(msg.contains("\"type\":\"toolpath\""))
         * assert(msg.contains("\"floats_b64\":\""))
         * }}}
         */
        def static build_toolpath_json(lines : array of float) : string
            var b64 = encode_float_array_base64(lines)
            return @"{\"type\":\"toolpath\",\"floats_b64\":\"$b64\"}"

        /**
         * Builds a JSON message toggling shaded mesh visibility.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(ViewportProtocol.build_visibility_json(false) == "{\"type\":\"visibility\",\"show_mesh\":false}")
         * }}}
         */
        def static build_visibility_json(show_mesh : bool) : string
            var vis = show_mesh ? "true" : "false"
            return @"{\"type\":\"visibility\",\"show_mesh\":$vis}"

        /**
         * Builds a JSON message resetting the WebGL camera to frame the active bed.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(ViewportProtocol.build_reset_camera_json() == "{\"type\":\"reset_camera\"}")
         * }}}
         */
        def static build_reset_camera_json() : string
            return "{\"type\":\"reset_camera\"}"

        /**
         * Wraps a JSON viewport message in a safe JS call into window.GSlicerViewer.dispatch.
         *
         * {{{ #!genie
         * uses GSlicer
         * var js = ViewportProtocol.wrap_dispatch_js("{\"type\":\"reset_camera\"}")
         * assert(js.contains("window.GSlicerViewer.dispatch"))
         * }}}
         */
        def static wrap_dispatch_js(json_msg : string) : string
            return @"if (window.GSlicerViewer) { window.GSlicerViewer.dispatch($json_msg); }"

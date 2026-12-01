[indent=4]

uses GLib
uses Gtk
uses Gdk
uses GL

namespace GSlicer

    /**
     * OpenGL 3D viewport widget for inspecting the build plate, meshes, and toolpaths.
     */
    class Viewport : Gtk.GLArea

        prop camera : CameraState

        _bed_width : double = 150.0
        _bed_depth : double = 150.0

        _line_program : uint = 0
        _line_mvp_loc : int = -1
        _mesh_program : uint = 0
        _mesh_mvp_loc : int = -1
        _mesh_color_loc : int = -1
        _mesh_light_dir_loc : int = -1

        _grid_vao : uint = 0
        _grid_vbo : uint = 0
        _grid_vertex_count : int = 0
        _grid_data : array of float = new array of float[0]
        _grid_dirty : bool = false

        _mesh_vao : uint = 0
        _mesh_vbo : uint = 0
        _mesh_vertex_count : int = 0
        _mesh_data : array of float = new array of float[0]
        _mesh_dirty : bool = false

        _toolpath_vao : uint = 0
        _toolpath_vbo : uint = 0
        _toolpath_vertex_count : int = 0
        _toolpath_data : array of float = new array of float[0]
        _toolpath_dirty : bool = false

        _gl_ready : bool = false
        _show_mesh : bool = true

        _orbit_last_x : double = 0.0
        _orbit_last_y : double = 0.0
        _pan_last_x : double = 0.0
        _pan_last_y : double = 0.0

        /**
         * Initializes the 3D viewport, camera, build plate grid, and input controllers.
         */
        construct()
            camera = new CameraState(_bed_width, _bed_depth)
            has_depth_buffer = true
            hexpand = true
            vexpand = true
            focusable = true

            _rebuild_grid_data()

            realize.connect(_on_realize)
            unrealize.connect(_on_unrealize)
            render.connect(_on_render)

            var orbit_drag = new Gtk.GestureDrag()
            orbit_drag.button = 1
            orbit_drag.drag_begin.connect(_on_orbit_begin)
            orbit_drag.drag_update.connect(_on_orbit_update)
            add_controller(orbit_drag)

            _attach_pan_gesture(2)
            _attach_pan_gesture(3)

            var scroll_ctrl = new Gtk.EventControllerScroll(Gtk.EventControllerScrollFlags.VERTICAL)
            scroll_ctrl.scroll.connect(_on_scroll)
            add_controller(scroll_ctrl)

        /**
         * Updates the build plate dimensions, rebuilds the grid, and schedules a redraw.
         */
        def set_bed_size(width : double, depth : double)
            _bed_width = width > 1.0 ? width : 1.0
            _bed_depth = depth > 1.0 ? depth : 1.0
            _rebuild_grid_data()
            queue_render()

        /**
         * Uploads or clears the displayed triangle mesh buffer and schedules a redraw.
         */
        def set_mesh(mesh : Mesh?)
            if mesh == null
                _mesh_data = new array of float[0]
            else
                _mesh_data = mesh.to_vertex_normal_buffer()
            _mesh_dirty = true
            queue_render()

        /**
         * Sets interleaved line vertices (x, y, z, r, g, b) for toolpath preview and redraws.
         */
        def set_toolpath_buffer(data : array of float)
            if data == null
                _toolpath_data = new array of float[0]
            else
                _toolpath_data = data
            _toolpath_dirty = true
            queue_render()

        /**
         * Toggles visibility of the shaded 3D mesh and schedules a redraw.
         */
        def set_show_mesh(visible : bool)
            _show_mesh = visible
            queue_render()

        /**
         * Resets the camera to frame the current build plate and schedules a redraw.
         */
        def reset_camera()
            camera.reset(_bed_width, _bed_depth)
            queue_render()

        def _attach_pan_gesture(button : uint)
            var pan_drag = new Gtk.GestureDrag()
            pan_drag.button = button
            pan_drag.drag_begin.connect(_on_pan_begin)
            pan_drag.drag_update.connect(_on_pan_update)
            add_controller(pan_drag)

        def _on_orbit_begin(start_x : double, start_y : double)
            _orbit_last_x = 0.0
            _orbit_last_y = 0.0

        def _on_orbit_update(offset_x : double, offset_y : double)
            var dx = offset_x - _orbit_last_x
            var dy = offset_y - _orbit_last_y
            _orbit_last_x = offset_x
            _orbit_last_y = offset_y
            camera.orbit(dx, dy)
            queue_render()

        def _on_pan_begin(start_x : double, start_y : double)
            _pan_last_x = 0.0
            _pan_last_y = 0.0

        def _on_pan_update(offset_x : double, offset_y : double)
            var dx = offset_x - _pan_last_x
            var dy = offset_y - _pan_last_y
            _pan_last_x = offset_x
            _pan_last_y = offset_y
            camera.pan(dx, dy)
            queue_render()

        def _on_scroll(dx : double, dy : double) : bool
            camera.zoom(dy)
            queue_render()
            return true

        def _on_realize()
            make_current()
            if get_error() != null
                return

            var header = "#version 330 core\n"
            if get_api() == Gdk.GLAPI.GLES
                header = "#version 300 es\nprecision mediump float;\n"

            var line_vert = header + """
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_color;
uniform mat4 u_mvp;
out vec3 v_color;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_color = a_color;
}
"""
            var line_frag = header + """
in vec3 v_color;
out vec4 frag_color;
void main() {
    frag_color = vec4(v_color, 1.0);
}
"""
            _line_program = _link_program(line_vert, line_frag)
            if _line_program == 0
                return
            _line_mvp_loc = GL.get_uniform_location(_line_program, "u_mvp")

            var mesh_vert = header + """
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
uniform mat4 u_mvp;
out vec3 v_normal;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_normal = a_normal;
}
"""
            var mesh_frag = header + """
in vec3 v_normal;
uniform vec3 u_color;
uniform vec3 u_light_dir;
out vec4 frag_color;
void main() {
    vec3 n = normalize(v_normal);
    vec3 l = normalize(u_light_dir);
    float diff = max(dot(n, l), 0.0);
    float back = max(dot(n, -l), 0.0) * 0.2;
    float lit = 0.25 + 0.75 * diff + back;
    frag_color = vec4(u_color * lit, 1.0);
}
"""
            _mesh_program = _link_program(mesh_vert, mesh_frag)
            if _mesh_program == 0
                GL.delete_program(_line_program)
                _line_program = 0
                return
            _mesh_mvp_loc = GL.get_uniform_location(_mesh_program, "u_mvp")
            _mesh_color_loc = GL.get_uniform_location(_mesh_program, "u_color")
            _mesh_light_dir_loc = GL.get_uniform_location(_mesh_program, "u_light_dir")

            _create_vao_vbo(out _grid_vao, out _grid_vbo)
            _create_vao_vbo(out _mesh_vao, out _mesh_vbo)
            _create_vao_vbo(out _toolpath_vao, out _toolpath_vbo)

            if _grid_data.length == 0
                _rebuild_grid_data()
            _grid_dirty = true
            _mesh_dirty = _mesh_data.length > 0
            _toolpath_dirty = _toolpath_data.length > 0
            _gl_ready = true

        def _on_unrealize()
            make_current()
            if get_error() != null
                _gl_ready = false
                return

            _delete_vao_vbo(ref _grid_vao, ref _grid_vbo)
            _delete_vao_vbo(ref _mesh_vao, ref _mesh_vbo)
            _delete_vao_vbo(ref _toolpath_vao, ref _toolpath_vbo)

            if _line_program != 0
                GL.delete_program(_line_program)
                _line_program = 0
            if _mesh_program != 0
                GL.delete_program(_mesh_program)
                _mesh_program = 0

            _grid_vertex_count = 0
            _mesh_vertex_count = 0
            _toolpath_vertex_count = 0
            _gl_ready = false

        def _on_render(context : Gdk.GLContext) : bool
            if not _gl_ready
                return false

            GL.clear_color(0.13f, 0.14f, 0.17f, 1.0f)
            GL.clear(GL.COLOR_BUFFER_BIT | GL.DEPTH_BUFFER_BIT)
            GL.enable(GL.DEPTH_TEST)
            GL.depth_func(GL.LESS)

            if _grid_dirty
                _grid_vertex_count = _upload_buffer(_grid_vbo, _grid_data, GL.STATIC_DRAW)
                _grid_dirty = false
            if _mesh_dirty
                _mesh_vertex_count = _upload_buffer(_mesh_vbo, _mesh_data, GL.STATIC_DRAW)
                _mesh_dirty = false
            if _toolpath_dirty
                _toolpath_vertex_count = _upload_buffer(_toolpath_vbo, _toolpath_data, GL.DYNAMIC_DRAW)
                _toolpath_dirty = false

            var width = get_width()
            var height = get_height()
            if width <= 0
                width = 1
            if height <= 0
                height = 1
            var aspect = (double) width / (double) height
            var mvp = camera.mvp_matrix(aspect)

            if _grid_vertex_count > 0
                GL.use_program(_line_program)
                GL.uniform_matrix_4fv(_line_mvp_loc, 1, false, mvp)
                GL.bind_vertex_array(_grid_vao)
                GL.draw_arrays(GL.LINES, 0, _grid_vertex_count)

            if _show_mesh and _mesh_vertex_count > 0
                GL.enable(GL.CULL_FACE)
                GL.cull_face(GL.BACK)
                GL.use_program(_mesh_program)
                GL.uniform_matrix_4fv(_mesh_mvp_loc, 1, false, mvp)
                GL.uniform_3f(_mesh_color_loc, 0.85f, 0.55f, 0.25f)
                GL.uniform_3f(_mesh_light_dir_loc, 0.4f, 0.6f, 0.8f)
                GL.bind_vertex_array(_mesh_vao)
                GL.draw_arrays(GL.TRIANGLES, 0, _mesh_vertex_count)
                GL.disable(GL.CULL_FACE)

            if _toolpath_vertex_count > 0
                GL.use_program(_line_program)
                GL.uniform_matrix_4fv(_line_mvp_loc, 1, false, mvp)
                GL.bind_vertex_array(_toolpath_vao)
                GL.draw_arrays(GL.LINES, 0, _toolpath_vertex_count)

            GL.bind_vertex_array(0)
            GL.use_program(0)
            return true

        def _rebuild_grid_data()
            var w = (float) _bed_width
            var d = (float) _bed_depth
            var nx = (int) Math.floor((_bed_width - 1.0e-6) / 10.0)
            var ny = (int) Math.floor((_bed_depth - 1.0e-6) / 10.0)
            if nx < 0
                nx = 0
            if ny < 0
                ny = 0

            var total_lines = nx + ny + 4
            var buf = new array of float[total_lines * 12]
            var idx = 0

            // Interior 10 mm grid lines parallel to X and Y
            var i = 1
            while i <= ny
                var y = (float) (i * 10.0)
                idx = _push_line(buf, idx, 0.0f, y, 0.0f, w, y, 0.0f, 0.28f, 0.30f, 0.34f)
                i++

            i = 1
            while i <= nx
                var x = (float) (i * 10.0)
                idx = _push_line(buf, idx, x, 0.0f, 0.0f, x, d, 0.0f, 0.28f, 0.30f, 0.34f)
                i++

            // X axis (red), Y axis (green), and highlighted far bed edges
            idx = _push_line(buf, idx, 0.0f, 0.0f, 0.0f, w, 0.0f, 0.0f, 0.85f, 0.25f, 0.25f)
            idx = _push_line(buf, idx, 0.0f, 0.0f, 0.0f, 0.0f, d, 0.0f, 0.25f, 0.80f, 0.35f)
            idx = _push_line(buf, idx, 0.0f, d, 0.0f, w, d, 0.0f, 0.55f, 0.58f, 0.64f)
            idx = _push_line(buf, idx, w, 0.0f, 0.0f, w, d, 0.0f, 0.55f, 0.58f, 0.64f)

            _grid_data = buf
            _grid_dirty = true

        def static _push_line(buf : array of float, offset : int, x0 : float, y0 : float, z0 : float, x1 : float, y1 : float, z1 : float, r : float, g : float, b : float) : int
            buf[offset] = x0
            buf[offset + 1] = y0
            buf[offset + 2] = z0
            buf[offset + 3] = r
            buf[offset + 4] = g
            buf[offset + 5] = b
            buf[offset + 6] = x1
            buf[offset + 7] = y1
            buf[offset + 8] = z1
            buf[offset + 9] = r
            buf[offset + 10] = g
            buf[offset + 11] = b
            return offset + 12

        def static _create_vao_vbo(out vao : uint, out vbo : uint)
            vaos : array of uint = new array of uint[1]
            vbos : array of uint = new array of uint[1]
            GL.gen_vertex_arrays(1, vaos)
            GL.gen_buffers(1, vbos)
            vao = vaos[0]
            vbo = vbos[0]

            var stride = (int) (6 * sizeof(float))
            GL.bind_vertex_array(vao)
            GL.bind_buffer(GL.ARRAY_BUFFER, vbo)
            GL.enable_vertex_attrib_array(0)
            GL.vertex_attrib_pointer(0, 3, GL.FLOAT, GL.FALSE, stride, null)
            GL.enable_vertex_attrib_array(1)
            GL.vertex_attrib_pointer(1, 3, GL.FLOAT, GL.FALSE, stride, (void*) (size_t) (3 * sizeof(float)))
            GL.bind_buffer(GL.ARRAY_BUFFER, 0)
            GL.bind_vertex_array(0)

        def static _delete_vao_vbo(ref vao : uint, ref vbo : uint)
            if vbo != 0
                vbos : array of uint = { vbo }
                GL.delete_buffers(1, vbos)
                vbo = 0
            if vao != 0
                vaos : array of uint = { vao }
                GL.delete_vertex_arrays(1, vaos)
                vao = 0

        def static _upload_buffer(vbo : uint, data : array of float, usage : uint) : int
            GL.bind_buffer(GL.ARRAY_BUFFER, vbo)
            if data.length > 0
                var byte_size = (ssize_t) (data.length * sizeof(float))
                GL.buffer_data(GL.ARRAY_BUFFER, byte_size, (void*) data, usage)
            else
                GL.buffer_data(GL.ARRAY_BUFFER, 0, null, usage)
            GL.bind_buffer(GL.ARRAY_BUFFER, 0)
            return data.length / 6

        def static _compile_shader(shader_type : uint, source : string) : uint
            var shader = GL.create_shader(shader_type)
            sources : array of string = { source }
            GL.shader_source(shader, 1, sources, null)
            GL.compile_shader(shader)

            status : int = 0
            GL.get_shaderiv(shader, GL.COMPILE_STATUS, out status)
            if status == 0
                log_len : int = 0
                GL.get_shaderiv(shader, GL.INFO_LOG_LENGTH, out log_len)
                if log_len > 1
                    buf : array of char = new array of char[log_len]
                    written : int = 0
                    GL.get_shader_info_log(shader, log_len, out written, buf)
                    warning("Shader compile error: %s", (string) buf)
                GL.delete_shader(shader)
                return 0
            return shader

        def static _link_program(vert_src : string, frag_src : string) : uint
            var vert = _compile_shader(GL.VERTEX_SHADER, vert_src)
            if vert == 0
                return 0
            var frag = _compile_shader(GL.FRAGMENT_SHADER, frag_src)
            if frag == 0
                GL.delete_shader(vert)
                return 0

            var program = GL.create_program()
            GL.attach_shader(program, vert)
            GL.attach_shader(program, frag)
            GL.link_program(program)

            GL.delete_shader(vert)
            GL.delete_shader(frag)

            status : int = 0
            GL.get_programiv(program, GL.LINK_STATUS, out status)
            if status == 0
                log_len : int = 0
                GL.get_programiv(program, GL.INFO_LOG_LENGTH, out log_len)
                if log_len > 1
                    buf : array of char = new array of char[log_len]
                    written : int = 0
                    GL.get_program_info_log(program, log_len, out written, buf)
                    warning("Shader program link error: %s", (string) buf)
                GL.delete_program(program)
                return 0
            return program

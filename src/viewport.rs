//! Pure-Rust Z-up 3D viewport state, orbit/pan/zoom camera math, bed mesh, and toolpath buffers.

use std::f64::consts::PI;

use crate::CameraState;

use crate::host::{FrontendHost, GL_BUF_BED, GL_BUF_MESH, GL_BUF_PLATE, GL_BUF_TOOLPATH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    Orbit,
    Pan,
}

/// Interactive Z-up 3D viewport state controlling camera transforms, bed geometry, and GPU buffers.
///
/// ```
/// use gslicer::host::MockHost;
/// use gslicer::viewport::ViewportState;
///
/// let mut host = MockHost::default();
/// let mut vp = ViewportState::new();
/// vp.init_bed(&mut host);
/// vp.set_bed(&mut host, 200.0, 200.0, 180.0, true);
/// vp.render_if_needed(&mut host);
/// assert!(!host.render_calls.last().unwrap().looking_from_below);
///
/// // Orbit downward past the bed plane to inspect bottom faces unobstructed.
/// vp.on_pointer(&mut host, 0, 100.0, 100.0, 0, false);
/// vp.on_pointer(&mut host, 1, 100.0, -150.0, 0, false);
/// vp.on_pointer(&mut host, 2, 100.0, -150.0, 0, false);
/// vp.render_if_needed(&mut host);
/// assert!(host.render_calls.last().unwrap().looking_from_below);
///
/// // Ghost mesh mode renders translucently even before toolpath vertices arrive.
/// vp.set_ghost_mesh(&mut host, true);
/// vp.render_if_needed(&mut host);
/// assert!(host.render_calls.last().unwrap().ghost_mesh);
///
/// // Incremental toolpath upload allocates once, then appends in-place via bufferSubData.
/// let seg = [0.0f32; 12];
/// vp.append_toolpath_floats(&mut host, &seg);
/// vp.append_toolpath_floats(&mut host, &seg);
/// assert!(host.gl_appends[0].reallocate);
/// assert!(!host.gl_appends[1].reallocate);
/// ```
#[derive(Debug, Clone)]
pub struct ViewportState {
    pub bed_width: f64,
    pub bed_depth: f64,
    pub bed_height: f64,
    pub center_origin: bool,
    pub camera: CameraState,
    pub show_mesh: bool,
    pub ghost_mesh: bool,
    pub needs_render: bool,
    drag_mode: Option<DragMode>,
    last_x: f64,
    last_y: f64,
    bed_verts: i32,
    plate_verts: i32,
    mesh_verts: i32,
    tp_verts: i32,
    toolpath_data: Vec<f32>,
    toolpath_capacity: usize,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewportState {
    /// Creates a new viewport with default 150x150x150 corner-origin bed dimensions.
    pub fn new() -> Self {
        let mut camera = CameraState::new(150.0, 150.0);
        camera.target.z = 18.0;
        camera.far_plane = 3000.0;
        Self {
            bed_width: 150.0,
            bed_depth: 150.0,
            bed_height: 150.0,
            center_origin: false,
            camera,
            show_mesh: true,
            ghost_mesh: false,
            needs_render: false,
            drag_mode: None,
            last_x: 0.0,
            last_y: 0.0,
            bed_verts: 0,
            plate_verts: 0,
            mesh_verts: 0,
            tp_verts: 0,
            toolpath_data: Vec::new(),
            toolpath_capacity: 0,
        }
    }

    /// Uploads initial bed grid/plate geometry, resets the camera, and requests a render frame.
    pub fn init_bed(&mut self, host: &mut impl FrontendHost) {
        self.rebuild_bed_geometry(host);
        self.reset_camera(host);
        self.mark_dirty(host);
    }

    /// Updates build plate dimensions and origin convention (`center_origin`).
    pub fn set_bed(
        &mut self,
        host: &mut impl FrontendHost,
        w: f64,
        d: f64,
        h: f64,
        center_origin: bool,
    ) {
        let next_w = if w.is_finite() && w >= 10.0 { w } else { 150.0 };
        let next_d = if d.is_finite() && d >= 10.0 { d } else { 150.0 };
        let next_h = if h.is_finite() && h >= 10.0 { h } else { 150.0 };

        let changed = (next_w - self.bed_width).abs() > 1.0e-6
            || (next_d - self.bed_depth).abs() > 1.0e-6
            || (next_h - self.bed_height).abs() > 1.0e-6
            || center_origin != self.center_origin;

        self.bed_width = next_w;
        self.bed_depth = next_d;
        self.bed_height = next_h;
        self.center_origin = center_origin;

        if changed {
            self.rebuild_bed_geometry(host);
            self.reset_camera(host);
        }
        self.mark_dirty(host);
    }

    /// Resets orbit/pan/zoom camera to frame the current build plate.
    pub fn reset_camera(&mut self, host: &mut impl FrontendHost) {
        self.camera
            .reset_with_origin(self.bed_width, self.bed_depth, self.center_origin);
        self.camera.target.z = (self.bed_height * 0.12).min(20.0);
        self.camera.far_plane = 3000.0;
        self.mark_dirty(host);
    }

    /// Uploads STL mesh vertices (`px, py, pz, nx, ny, nz` = 6 floats per vertex).
    pub fn set_mesh_floats(&mut self, host: &mut impl FrontendHost, floats: &[f32]) {
        if floats.len() >= 18 {
            host.gl_upload_buffer(GL_BUF_MESH, floats, false);
            self.mesh_verts = (floats.len() / 6) as i32;
        } else {
            host.gl_upload_buffer(GL_BUF_MESH, &[], false);
            self.mesh_verts = 0;
        }
        self.mark_dirty(host);
    }

    /// Uploads colored mesh vertices (`px, py, pz, nx, ny, nz, r, g, b` = 9 floats per vertex).
    pub fn set_colored_mesh_floats(&mut self, host: &mut impl FrontendHost, floats: &[f32]) {
        if floats.len() >= 27 {
            host.gl_upload_buffer(GL_BUF_MESH, floats, false);
            self.mesh_verts = (floats.len() / 9) as i32;
        } else {
            host.gl_upload_buffer(GL_BUF_MESH, &[], false);
            self.mesh_verts = 0;
        }
        self.mark_dirty(host);
    }

    /// Replaces the sliced toolpath buffer (`x, y, z, r, g, b` = 6 floats per vertex).
    pub fn set_toolpath_floats(&mut self, host: &mut impl FrontendHost, floats: &[f32]) {
        self.toolpath_data.clear();
        if floats.len() >= 12 {
            self.toolpath_data.extend_from_slice(floats);
            self.toolpath_capacity = self.toolpath_data.len();
            host.gl_upload_buffer(GL_BUF_TOOLPATH, &self.toolpath_data, true);
            self.tp_verts = (self.toolpath_data.len() / 6) as i32;
        } else {
            self.toolpath_capacity = 0;
            host.gl_upload_buffer(GL_BUF_TOOLPATH, &[], true);
            self.tp_verts = 0;
        }
        self.mark_dirty(host);
    }

    /// Appends toolpath line floats in amortized O(1) GPU buffer time during live slicing.
    pub fn append_toolpath_floats(&mut self, host: &mut impl FrontendHost, delta: &[f32]) {
        if delta.len() < 12 {
            return;
        }
        let offset = self.toolpath_data.len();
        let needed = offset + delta.len();
        let reallocate = needed > self.toolpath_capacity;
        if reallocate {
            self.toolpath_capacity = needed.max(self.toolpath_capacity * 2).max(16384);
        }
        self.toolpath_data.extend_from_slice(delta);
        self.tp_verts = (needed / 6) as i32;
        host.gl_append_toolpath(
            &self.toolpath_data,
            offset,
            delta.len(),
            self.toolpath_capacity,
            reallocate,
        );
        self.mark_dirty(host);
    }

    /// Controls whether the STL mesh is drawn.
    pub fn set_show_mesh(&mut self, host: &mut impl FrontendHost, show: bool) {
        self.show_mesh = show;
        self.mark_dirty(host);
    }

    /// Forces the STL mesh into translucent ghost mode (e.g. while live slicing fills the volume).
    pub fn set_ghost_mesh(&mut self, host: &mut impl FrontendHost, ghost: bool) {
        self.ghost_mesh = ghost;
        self.mark_dirty(host);
    }

    /// Handles pointer (`0=down`, `1=move`, `2=up`) and wheel (`3`) events.
    pub fn on_pointer(
        &mut self,
        host: &mut impl FrontendHost,
        kind: i32,
        x: f64,
        y: f64,
        button: i32,
        shift: bool,
    ) {
        match kind {
            0 => {
                self.last_x = x;
                self.last_y = y;
                self.drag_mode = if button == 2 || button == 1 || (button == 0 && shift) {
                    Some(DragMode::Pan)
                } else if button == 0 {
                    Some(DragMode::Orbit)
                } else {
                    None
                };
            }
            1 => {
                let Some(mode) = self.drag_mode else {
                    return;
                };
                let dx = x - self.last_x;
                let dy = y - self.last_y;
                self.last_x = x;
                self.last_y = y;
                match mode {
                    DragMode::Orbit => self.camera.orbit(dx, dy),
                    DragMode::Pan => self.camera.pan(dx, dy),
                }
                self.mark_dirty(host);
            }
            2 => {
                self.drag_mode = None;
            }
            3 => {
                let step = (y / 100.0).clamp(-5.0, 5.0);
                self.camera.zoom(step);
                self.mark_dirty(host);
            }
            _ => {}
        }
    }

    /// Marks the viewport dirty and schedules a browser animation frame.
    pub fn mark_dirty(&mut self, host: &mut impl FrontendHost) {
        if !self.needs_render {
            self.needs_render = true;
            host.request_frame();
        }
    }

    /// Renders the 3D scene if dirty and clears the dirty flag.
    pub fn render_if_needed(&mut self, host: &mut impl FrontendHost) {
        if !self.needs_render {
            return;
        }
        self.needs_render = false;
        let aspect = host.gl_canvas_aspect();
        let proj = perspective_mat4(
            self.camera.fov_deg as f32,
            aspect,
            self.camera.near_plane as f32,
            self.camera.far_plane as f32,
        );
        let view = self.camera.view_matrix();
        let mvp = mul_mat4(&proj, &view);
        let looking_from_below = self.camera.eye_position().z < -0.05;
        let ghost = self.ghost_mesh || self.tp_verts > 0;
        host.gl_render(
            &mvp,
            looking_from_below,
            self.show_mesh,
            ghost,
            self.bed_verts,
            self.plate_verts,
            self.mesh_verts,
            self.tp_verts,
        );
    }

    fn rebuild_bed_geometry(&mut self, host: &mut impl FrontendHost) {
        let lines = build_bed_lines(
            self.bed_width as f32,
            self.bed_depth as f32,
            self.bed_height as f32,
            self.center_origin,
        );
        self.bed_verts = (lines.len() / 6) as i32;
        host.gl_upload_buffer(GL_BUF_BED, &lines, false);

        let plate = build_bed_plate(
            self.bed_width as f32,
            self.bed_depth as f32,
            self.center_origin,
        );
        self.plate_verts = (plate.len() / 6) as i32;
        host.gl_upload_buffer(GL_BUF_PLATE, &plate, false);
    }
}

fn push_line(
    out: &mut Vec<f32>,
    x1: f32,
    y1: f32,
    z1: f32,
    x2: f32,
    y2: f32,
    z2: f32,
    c: [f32; 3],
) {
    out.extend_from_slice(&[x1, y1, z1, c[0], c[1], c[2], x2, y2, z2, c[0], c[1], c[2]]);
}

fn build_bed_lines(w: f32, d: f32, h: f32, center: bool) -> Vec<f32> {
    let min_x = if center { -w * 0.5 } else { 0.0 };
    let max_x = if center { w * 0.5 } else { w };
    let min_y = if center { -d * 0.5 } else { 0.0 };
    let max_y = if center { d * 0.5 } else { d };

    let minor = [0.165, 0.205, 0.275];
    let major = [0.245, 0.300, 0.390];
    let border = [0.39, 0.49, 0.64];
    let volume = [0.21, 0.26, 0.34];

    let mut lines = Vec::new();
    let z_grid = 0.0;
    let step = 10.0;

    if center {
        let mut x = 0.0;
        while x <= max_x + 1.0e-5 {
            let c = if (x.round() as i32) % 50 == 0 {
                major
            } else {
                minor
            };
            push_line(&mut lines, x, min_y, z_grid, x, max_y, z_grid, c);
            if x > 0.0 {
                push_line(&mut lines, -x, min_y, z_grid, -x, max_y, z_grid, c);
            }
            x += step;
        }
        let mut y = 0.0;
        while y <= max_y + 1.0e-5 {
            let c = if (y.round() as i32) % 50 == 0 {
                major
            } else {
                minor
            };
            push_line(&mut lines, min_x, y, z_grid, max_x, y, z_grid, c);
            if y > 0.0 {
                push_line(&mut lines, min_x, -y, z_grid, max_x, -y, z_grid, c);
            }
            y += step;
        }
    } else {
        let mut x = 0.0;
        while x <= w + 1.0e-5 {
            let c = if (x.round() as i32) % 50 == 0 {
                major
            } else {
                minor
            };
            push_line(&mut lines, x, min_y, z_grid, x, max_y, z_grid, c);
            x += step;
        }
        let mut y = 0.0;
        while y <= d + 1.0e-5 {
            let c = if (y.round() as i32) % 50 == 0 {
                major
            } else {
                minor
            };
            push_line(&mut lines, min_x, y, z_grid, max_x, y, z_grid, c);
            y += step;
        }
    }

    // Bed perimeter
    let z_perim = 0.02;
    push_line(&mut lines, min_x, min_y, z_perim, max_x, min_y, z_perim, border);
    push_line(&mut lines, max_x, min_y, z_perim, max_x, max_y, z_perim, border);
    push_line(&mut lines, max_x, max_y, z_perim, min_x, max_y, z_perim, border);
    push_line(&mut lines, min_x, max_y, z_perim, min_x, min_y, z_perim, border);

    // Build volume corner posts and top frame
    push_line(&mut lines, min_x, min_y, 0.0, min_x, min_y, h, volume);
    push_line(&mut lines, max_x, min_y, 0.0, max_x, min_y, h, volume);
    push_line(&mut lines, max_x, max_y, 0.0, max_x, max_y, h, volume);
    push_line(&mut lines, min_x, max_y, 0.0, min_x, max_y, h, volume);

    push_line(&mut lines, min_x, min_y, h, max_x, min_y, h, volume);
    push_line(&mut lines, max_x, min_y, h, max_x, max_y, h, volume);
    push_line(&mut lines, max_x, max_y, h, min_x, max_y, h, volume);
    push_line(&mut lines, min_x, max_y, h, min_x, min_y, h, volume);

    // Origin triad: X (red), Y (green), Z (blue)
    let axis_len = (w.min(d) * 0.16).clamp(12.0, 24.0);
    let z_triad = 0.08;
    push_line(&mut lines, 0.0, 0.0, z_triad, axis_len, 0.0, z_triad, [0.96, 0.28, 0.28]);
    push_line(&mut lines, 0.0, 0.0, z_triad, 0.0, axis_len, z_triad, [0.28, 0.90, 0.42]);
    push_line(
        &mut lines,
        0.0,
        0.0,
        z_triad,
        0.0,
        0.0,
        z_triad + axis_len,
        [0.34, 0.62, 1.00],
    );

    lines
}

fn build_bed_plate(w: f32, d: f32, center: bool) -> Vec<f32> {
    let min_x = if center { -w * 0.5 } else { 0.0 };
    let max_x = if center { w * 0.5 } else { w };
    let min_y = if center { -d * 0.5 } else { 0.0 };
    let max_y = if center { d * 0.5 } else { d };
    let pz = -0.15;
    vec![
        min_x, min_y, pz, 0.0, 0.0, 1.0,
        max_x, min_y, pz, 0.0, 0.0, 1.0,
        max_x, max_y, pz, 0.0, 0.0, 1.0,
        min_x, min_y, pz, 0.0, 0.0, 1.0,
        max_x, max_y, pz, 0.0, 0.0, 1.0,
        min_x, max_y, pz, 0.0, 0.0, 1.0,
    ]
}

fn perspective_mat4(fov_deg: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (((fov_deg as f64) * PI / 360.0).tan() as f32);
    let nf = 1.0 / (near - far);
    let mut out = [0.0f32; 16];
    out[0] = f / aspect.max(1.0e-6);
    out[5] = f;
    out[10] = (far + near) * nf;
    out[11] = -1.0;
    out[14] = 2.0 * far * near * nf;
    out
}

fn mul_mat4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        let b0 = b[col * 4];
        let b1 = b[col * 4 + 1];
        let b2 = b[col * 4 + 2];
        let b3 = b[col * 4 + 3];
        out[col * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
        out[col * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
        out[col * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
        out[col * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
    out
}

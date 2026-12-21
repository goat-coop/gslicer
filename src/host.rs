//! Browser syscall boundary trait (`FrontendHost`), `wasm32` FFI host, and native `MockHost`.

pub const GL_BUF_BED: i32 = 0;
pub const GL_BUF_PLATE: i32 = 1;
pub const GL_BUF_MESH: i32 = 2;
pub const GL_BUF_TOOLPATH: i32 = 3;

pub const TAG_TOAST_HIDE: i32 = 1;
pub const TAG_WS_RECONNECT: i32 = 2;
pub const TAG_POST_UPLOAD_POLL: i32 = 3;
pub const TAG_BG_POLL: i32 = 4;
pub const TAG_PUMP_UPLOAD: i32 = 5;
pub(crate) const TAG_UPLOAD_WINDOW_RETRY: i32 = 6;

/// Browser platform syscall boundary implemented by `WasmHost` in WASM and `MockHost` in tests.
pub trait FrontendHost {
    fn dom_set_text(&mut self, id: &str, text: &str);
    fn dom_set_html(&mut self, id: &str, html: &str);
    fn dom_set_value(&mut self, id: &str, value: &str);
    fn dom_set_disabled(&mut self, id: &str, disabled: bool);
    fn dom_toggle_class(&mut self, id: &str, class: &str, present: bool);
    fn dom_set_class_name(&mut self, id: &str, class_name: &str);
    fn dom_set_style(&mut self, id: &str, prop: &str, value: &str);
    fn dom_set_attr(&mut self, id: &str, attr: &str, value: &str);

    fn dom_get_value(&mut self, id: &str) -> String;
    fn dom_get_checked(&mut self, id: &str) -> bool;

    fn now_ms(&mut self) -> f64;
    fn request_frame(&mut self);
    fn set_timeout(&mut self, tag: i32, delay_ms: i32);
    fn download_bytes(&mut self, filename: &str, bytes: &[u8]);

    fn ws_connect(&mut self);
    fn has_proxy(&self) -> bool {
        true
    }
    fn goat_notify_sliced(&mut self, _layer_count: usize) {}
    fn ws_send_text(&mut self, text: &str) -> bool;
    fn ws_send_binary(&mut self, bytes: &[u8]) -> bool;
    fn ws_buffered_amount(&mut self) -> u32;

    fn gl_upload_buffer(&mut self, slot: i32, data: &[f32], dynamic: bool);
    fn gl_append_toolpath(
        &mut self,
        full_data: &[f32],
        offset_floats: usize,
        delta_len: usize,
        capacity_floats: usize,
        reallocate: bool,
    );
    fn gl_canvas_aspect(&mut self) -> f32;
    #[allow(clippy::too_many_arguments)]
    fn gl_render(
        &mut self,
        mvp: &[f32; 16],
        looking_from_below: bool,
        show_mesh: bool,
        ghost_mesh: bool,
        bed_verts: i32,
        plate_verts: i32,
        mesh_verts: i32,
        tp_verts: i32,
    );
}

/// Real browser host backed by `extern "C"` imports supplied by `web/boot.js`.
#[derive(Debug, Default)]
pub struct WasmHost;

#[cfg(target_arch = "wasm32")]
mod ffi {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn host_dom_set_text(
            id_ptr: *const u8,
            id_len: usize,
            text_ptr: *const u8,
            text_len: usize,
        );
        pub fn host_dom_set_html(
            id_ptr: *const u8,
            id_len: usize,
            html_ptr: *const u8,
            html_len: usize,
        );
        pub fn host_dom_set_value(
            id_ptr: *const u8,
            id_len: usize,
            val_ptr: *const u8,
            val_len: usize,
        );
        pub fn host_dom_set_disabled(id_ptr: *const u8, id_len: usize, disabled: i32);
        pub fn host_dom_set_class(
            id_ptr: *const u8,
            id_len: usize,
            cls_ptr: *const u8,
            cls_len: usize,
            present: i32,
        );
        pub fn host_dom_set_style(
            id_ptr: *const u8,
            id_len: usize,
            prop_ptr: *const u8,
            prop_len: usize,
            val_ptr: *const u8,
            val_len: usize,
        );
        pub fn host_dom_set_attr(
            id_ptr: *const u8,
            id_len: usize,
            attr_ptr: *const u8,
            attr_len: usize,
            val_ptr: *const u8,
            val_len: usize,
        );
        pub fn host_dom_get_value(
            id_ptr: *const u8,
            id_len: usize,
            out_ptr: *mut u8,
            out_cap: usize,
        ) -> usize;
        pub fn host_dom_get_checked(id_ptr: *const u8, id_len: usize) -> i32;
        pub fn host_now_ms() -> f64;
        pub fn host_request_frame();
        pub fn host_set_timeout(tag: i32, delay_ms: i32);
        pub fn host_download_bytes(
            name_ptr: *const u8,
            name_len: usize,
            data_ptr: *const u8,
            data_len: usize,
        );
        pub fn host_ws_connect();
        pub fn host_has_proxy() -> i32;
        pub fn host_goat_notify_sliced(layer_count: usize);
        pub fn host_ws_send_text(ptr: *const u8, len: usize) -> i32;
        pub fn host_ws_send_binary(
            ptr: *const u8, len: usize, compressed: *const u8, compressed_len: usize,
        ) -> i32;
        pub fn host_ws_buffered_amount() -> u32;
        pub fn host_gl_upload_buffer(
            slot: i32,
            data_ptr: *const f32,
            float_len: usize,
            dynamic: i32,
        );
        pub fn host_gl_append_toolpath(
            full_ptr: *const f32,
            full_len: usize,
            offset_floats: usize,
            delta_len: usize,
            capacity_floats: usize,
            reallocate: i32,
        );
        pub fn host_gl_canvas_aspect() -> f32;
        pub fn host_gl_render(
            mvp_ptr: *const f32,
            looking_from_below: i32,
            show_mesh: i32,
            ghost_mesh: i32,
            bed_verts: i32,
            plate_verts: i32,
            mesh_verts: i32,
            tp_verts: i32,
        );
    }
}

#[cfg(target_arch = "wasm32")]
impl FrontendHost for WasmHost {
    fn dom_set_text(&mut self, id: &str, text: &str) {
        unsafe {
            ffi::host_dom_set_text(id.as_ptr(), id.len(), text.as_ptr(), text.len());
        }
    }

    fn dom_set_html(&mut self, id: &str, html: &str) {
        unsafe {
            ffi::host_dom_set_html(id.as_ptr(), id.len(), html.as_ptr(), html.len());
        }
    }

    fn dom_set_value(&mut self, id: &str, value: &str) {
        unsafe {
            ffi::host_dom_set_value(id.as_ptr(), id.len(), value.as_ptr(), value.len());
        }
    }

    fn dom_set_disabled(&mut self, id: &str, disabled: bool) {
        unsafe {
            ffi::host_dom_set_disabled(id.as_ptr(), id.len(), i32::from(disabled));
        }
    }

    fn dom_toggle_class(&mut self, id: &str, class: &str, present: bool) {
        unsafe {
            ffi::host_dom_set_class(
                id.as_ptr(),
                id.len(),
                class.as_ptr(),
                class.len(),
                i32::from(present),
            );
        }
    }

    fn dom_set_class_name(&mut self, id: &str, class_name: &str) {
        unsafe {
            ffi::host_dom_set_class(
                id.as_ptr(),
                id.len(),
                class_name.as_ptr(),
                class_name.len(),
                -1,
            );
        }
    }

    fn dom_set_style(&mut self, id: &str, prop: &str, value: &str) {
        unsafe {
            ffi::host_dom_set_style(
                id.as_ptr(),
                id.len(),
                prop.as_ptr(),
                prop.len(),
                value.as_ptr(),
                value.len(),
            );
        }
    }

    fn dom_set_attr(&mut self, id: &str, attr: &str, value: &str) {
        unsafe {
            ffi::host_dom_set_attr(
                id.as_ptr(),
                id.len(),
                attr.as_ptr(),
                attr.len(),
                value.as_ptr(),
                value.len(),
            );
        }
    }

    fn dom_get_value(&mut self, id: &str) -> String {
        let mut buf = [0u8; 1024];
        let written = unsafe {
            ffi::host_dom_get_value(id.as_ptr(), id.len(), buf.as_mut_ptr(), buf.len())
        };
        let n = written.min(buf.len());
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    fn dom_get_checked(&mut self, id: &str) -> bool {
        unsafe { ffi::host_dom_get_checked(id.as_ptr(), id.len()) != 0 }
    }

    fn now_ms(&mut self) -> f64 {
        unsafe { ffi::host_now_ms() }
    }

    fn request_frame(&mut self) {
        unsafe { ffi::host_request_frame() }
    }

    fn set_timeout(&mut self, tag: i32, delay_ms: i32) {
        unsafe { ffi::host_set_timeout(tag, delay_ms) }
    }

    fn download_bytes(&mut self, filename: &str, bytes: &[u8]) {
        unsafe {
            ffi::host_download_bytes(
                filename.as_ptr(),
                filename.len(),
                bytes.as_ptr(),
                bytes.len(),
            );
        }
    }

    fn ws_connect(&mut self) {
        unsafe { ffi::host_ws_connect() }
    }

    fn has_proxy(&self) -> bool {
        unsafe { ffi::host_has_proxy() != 0 }
    }

    fn goat_notify_sliced(&mut self, layer_count: usize) {
        unsafe { ffi::host_goat_notify_sliced(layer_count) }
    }

    fn ws_send_text(&mut self, text: &str) -> bool {
        unsafe { ffi::host_ws_send_text(text.as_ptr(), text.len()) != 0 }
    }

    fn ws_send_binary(&mut self, bytes: &[u8]) -> bool {
        // Keep the original frame for WebSocket routes and older JS hosts.
        // Tag 3 uses independent LZ4 blocks with exactly 8192 decoded bytes.
        let block = if bytes.len() == 2 + 8192 {
            lz4_flex::block::compress(&bytes[2..])
        } else {
            Vec::new()
        };
        unsafe {
            ffi::host_ws_send_binary(bytes.as_ptr(), bytes.len(), block.as_ptr(), block.len()) != 0
        }
    }

    fn ws_buffered_amount(&mut self) -> u32 {
        unsafe { ffi::host_ws_buffered_amount() }
    }

    fn gl_upload_buffer(&mut self, slot: i32, data: &[f32], dynamic: bool) {
        unsafe {
            ffi::host_gl_upload_buffer(slot, data.as_ptr(), data.len(), i32::from(dynamic));
        }
    }

    fn gl_append_toolpath(
        &mut self,
        full_data: &[f32],
        offset_floats: usize,
        delta_len: usize,
        capacity_floats: usize,
        reallocate: bool,
    ) {
        unsafe {
            ffi::host_gl_append_toolpath(
                full_data.as_ptr(),
                full_data.len(),
                offset_floats,
                delta_len,
                capacity_floats,
                i32::from(reallocate),
            );
        }
    }

    fn gl_canvas_aspect(&mut self) -> f32 {
        unsafe { ffi::host_gl_canvas_aspect() }
    }

    fn gl_render(
        &mut self,
        mvp: &[f32; 16],
        looking_from_below: bool,
        show_mesh: bool,
        ghost_mesh: bool,
        bed_verts: i32,
        plate_verts: i32,
        mesh_verts: i32,
        tp_verts: i32,
    ) {
        unsafe {
            ffi::host_gl_render(
                mvp.as_ptr(),
                i32::from(looking_from_below),
                i32::from(show_mesh),
                i32::from(ghost_mesh),
                bed_verts,
                plate_verts,
                mesh_verts,
                tp_verts,
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl FrontendHost for WasmHost {
    fn dom_set_text(&mut self, _id: &str, _text: &str) {}
    fn dom_set_html(&mut self, _id: &str, _html: &str) {}
    fn dom_set_value(&mut self, _id: &str, _value: &str) {}
    fn dom_set_disabled(&mut self, _id: &str, _disabled: bool) {}
    fn dom_toggle_class(&mut self, _id: &str, _class: &str, _present: bool) {}
    fn dom_set_class_name(&mut self, _id: &str, _class_name: &str) {}
    fn dom_set_style(&mut self, _id: &str, _prop: &str, _value: &str) {}
    fn dom_set_attr(&mut self, _id: &str, _attr: &str, _value: &str) {}
    fn dom_get_value(&mut self, _id: &str) -> String {
        String::new()
    }
    fn dom_get_checked(&mut self, _id: &str) -> bool {
        false
    }
    fn now_ms(&mut self) -> f64 {
        0.0
    }
    fn request_frame(&mut self) {}
    fn set_timeout(&mut self, _tag: i32, _delay_ms: i32) {}
    fn download_bytes(&mut self, _filename: &str, _bytes: &[u8]) {}
    fn ws_connect(&mut self) {}
    fn ws_send_text(&mut self, _text: &str) -> bool {
        false
    }
    fn ws_send_binary(&mut self, _bytes: &[u8]) -> bool {
        false
    }
    fn ws_buffered_amount(&mut self) -> u32 {
        0
    }
    fn gl_upload_buffer(&mut self, _slot: i32, _data: &[f32], _dynamic: bool) {}
    fn gl_append_toolpath(
        &mut self,
        _full_data: &[f32],
        _offset_floats: usize,
        _delta_len: usize,
        _capacity_floats: usize,
        _reallocate: bool,
    ) {
    }
    fn gl_canvas_aspect(&mut self) -> f32 {
        16.0 / 9.0
    }
    fn gl_render(
        &mut self,
        _mvp: &[f32; 16],
        _looking_from_below: bool,
        _show_mesh: bool,
        _ghost_mesh: bool,
        _bed_verts: i32,
        _plate_verts: i32,
        _mesh_verts: i32,
        _tp_verts: i32,
    ) {
    }
}

/// Recorded WebGL render call captured by [`MockHost`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq)]
pub struct RenderCall {
    pub mvp: [f32; 16],
    pub looking_from_below: bool,
    pub show_mesh: bool,
    pub ghost_mesh: bool,
    pub bed_verts: i32,
    pub plate_verts: i32,
    pub mesh_verts: i32,
    pub tp_verts: i32,
}

/// Recorded incremental toolpath buffer update captured by [`MockHost`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolpathAppendCall {
    pub offset_floats: usize,
    pub delta_len: usize,
    pub capacity_floats: usize,
    pub reallocate: bool,
}

/// Native test host capturing DOM, WebSocket, download, timer, and WebGL calls.
///
/// ```
/// use gslicer::host::{FrontendHost, MockHost};
/// let mut host = MockHost::default();
/// host.dom_set_text("hud-layers", "Layers: 40");
/// assert_eq!(host.texts.get("hud-layers").map(String::as_str), Some("Layers: 40"));
/// ```
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone)]
pub struct MockHost {
    pub texts: std::collections::BTreeMap<String, String>,
    pub htmls: std::collections::BTreeMap<String, String>,
    pub values: std::collections::BTreeMap<String, String>,
    pub checked: std::collections::BTreeMap<String, bool>,
    pub disabled: std::collections::BTreeMap<String, bool>,
    pub classes: std::collections::BTreeMap<String, Vec<String>>,
    pub class_names: std::collections::BTreeMap<String, String>,
    pub styles: std::collections::BTreeMap<(String, String), String>,
    pub attrs: std::collections::BTreeMap<(String, String), String>,
    pub now: f64,
    pub frame_requests: usize,
    pub timeouts: Vec<(i32, i32)>,
    pub downloads: Vec<(String, Vec<u8>)>,
    pub ws_connects: usize,
    pub proxy_enabled: bool,
    pub ws_ready: bool,
    pub ws_buffered: u32,
    pub ws_sent_text: Vec<String>,
    pub ws_sent_binary: Vec<Vec<u8>>,
    pub gl_buffers: std::collections::BTreeMap<i32, Vec<f32>>,
    pub gl_appends: Vec<ToolpathAppendCall>,
    pub render_calls: Vec<RenderCall>,
    pub canvas_aspect: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for MockHost {
    fn default() -> Self {
        Self {
            texts: Default::default(),
            htmls: Default::default(),
            values: Default::default(),
            checked: Default::default(),
            disabled: Default::default(),
            classes: Default::default(),
            class_names: Default::default(),
            styles: Default::default(),
            attrs: Default::default(),
            now: 0.0,
            frame_requests: 0,
            timeouts: Vec::new(),
            downloads: Vec::new(),
            ws_connects: 0,
            proxy_enabled: true,
            ws_ready: true,
            ws_buffered: 0,
            ws_sent_text: Vec::new(),
            ws_sent_binary: Vec::new(),
            gl_buffers: Default::default(),
            gl_appends: Vec::new(),
            render_calls: Vec::new(),
            canvas_aspect: 16.0 / 9.0,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MockHost {
    /// Creates a mock host configured for standalone download-only mode without a proxy.
    pub fn standalone() -> Self {
        Self {
            proxy_enabled: false,
            ..Self::default()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl FrontendHost for MockHost {
    fn dom_set_text(&mut self, id: &str, text: &str) {
        self.texts.insert(id.to_string(), text.to_string());
    }

    fn dom_set_html(&mut self, id: &str, html: &str) {
        self.htmls.insert(id.to_string(), html.to_string());
    }

    fn dom_set_value(&mut self, id: &str, value: &str) {
        self.values.insert(id.to_string(), value.to_string());
    }

    fn dom_set_disabled(&mut self, id: &str, disabled: bool) {
        self.disabled.insert(id.to_string(), disabled);
    }

    fn dom_toggle_class(&mut self, id: &str, class: &str, present: bool) {
        let list = self.classes.entry(id.to_string()).or_default();
        if present {
            if !list.iter().any(|c| c == class) {
                list.push(class.to_string());
            }
        } else {
            list.retain(|c| c != class);
        }
    }

    fn dom_set_class_name(&mut self, id: &str, class_name: &str) {
        self.class_names
            .insert(id.to_string(), class_name.to_string());
    }

    fn dom_set_style(&mut self, id: &str, prop: &str, value: &str) {
        let key = (id.to_string(), prop.to_string());
        if value.is_empty() {
            self.styles.remove(&key);
        } else {
            self.styles.insert(key, value.to_string());
        }
    }

    fn dom_set_attr(&mut self, id: &str, attr: &str, value: &str) {
        self.attrs
            .insert((id.to_string(), attr.to_string()), value.to_string());
    }

    fn dom_get_value(&mut self, id: &str) -> String {
        self.values.get(id).cloned().unwrap_or_default()
    }

    fn dom_get_checked(&mut self, id: &str) -> bool {
        self.checked.get(id).copied().unwrap_or(false)
    }

    fn now_ms(&mut self) -> f64 {
        self.now
    }

    fn request_frame(&mut self) {
        self.frame_requests += 1;
    }

    fn set_timeout(&mut self, tag: i32, delay_ms: i32) {
        self.timeouts.push((tag, delay_ms));
    }

    fn download_bytes(&mut self, filename: &str, bytes: &[u8]) {
        self.downloads.push((filename.to_string(), bytes.to_vec()));
    }

    fn ws_connect(&mut self) {
        self.ws_connects += 1;
    }

    fn has_proxy(&self) -> bool {
        self.proxy_enabled
    }

    fn ws_send_text(&mut self, text: &str) -> bool {
        if !self.ws_ready {
            return false;
        }
        self.ws_sent_text.push(text.to_string());
        true
    }

    fn ws_send_binary(&mut self, bytes: &[u8]) -> bool {
        if !self.ws_ready {
            return false;
        }
        self.ws_sent_binary.push(bytes.to_vec());
        true
    }

    fn ws_buffered_amount(&mut self) -> u32 {
        self.ws_buffered
    }

    fn gl_upload_buffer(&mut self, slot: i32, data: &[f32], _dynamic: bool) {
        self.gl_buffers.insert(slot, data.to_vec());
    }

    fn gl_append_toolpath(
        &mut self,
        full_data: &[f32],
        offset_floats: usize,
        delta_len: usize,
        capacity_floats: usize,
        reallocate: bool,
    ) {
        self.gl_buffers.insert(GL_BUF_TOOLPATH, full_data.to_vec());
        self.gl_appends.push(ToolpathAppendCall {
            offset_floats,
            delta_len,
            capacity_floats,
            reallocate,
        });
    }

    fn gl_canvas_aspect(&mut self) -> f32 {
        self.canvas_aspect
    }

    fn gl_render(
        &mut self,
        mvp: &[f32; 16],
        looking_from_below: bool,
        show_mesh: bool,
        ghost_mesh: bool,
        bed_verts: i32,
        plate_verts: i32,
        mesh_verts: i32,
        tp_verts: i32,
    ) {
        self.render_calls.push(RenderCall {
            mvp: *mvp,
            looking_from_below,
            show_mesh,
            ghost_mesh,
            bed_verts,
            plate_verts,
            mesh_verts,
            tp_verts,
        });
    }
}

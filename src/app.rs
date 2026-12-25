//! Pure-Rust GSlicer browser frontend controller: DOM state, live slicing, WebSocket proxy, and driver sessions.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::{
    AdhesionType, DriverAction, GCodeEmitter, MaterialPreset, PrinterModelInfo, PrinterProfile,
    PrinterStatus, SliceLayer, SliceSettings, SupportPlacement, SupportType,
};
use crate::drivers::{FlashForgeOp, FlashForgeSession};
use serde::{Deserialize, Serialize};

use crate::host::{
    FrontendHost, TAG_BG_POLL, TAG_POST_UPLOAD_POLL, TAG_PUMP_UPLOAD, TAG_TOAST_HIDE,
    TAG_UPLOAD_WINDOW_RETRY, TAG_WS_RECONNECT,
};
use crate::viewport::ViewportState;
use crate::{MeshLoadOpts, PackageJobRequest, WasmRuntime};

const BG_POLL_INTERVAL_MS: i32 = 10000;
const CHANNEL_STALE_TIMEOUT_MS: f64 = 10_000.0;
const WS_RECONNECT_MS: i32 = 2500;
const WS_BACKPRESSURE_BYTES: u32 = 65_536;
const UPLOAD_INFLIGHT_MIN_BYTES: u64 = 49_152;
const UPLOAD_M29_SETTLE_MS: f64 = 1500.0;
const UPLOAD_PROXY_PROGRESS_FALLBACK_MS: f64 = 5_000.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum PrinterPhaseView {
    Ready,
    Uploading {
        percent: u8,
        bytes_sent: u64,
        total_bytes: u64,
        filename: String,
    },
    Printing {
        percent: u8,
        progress_bytes: u64,
        total_bytes: u64,
        filename: String,
    },
    DoneNeedsClear {
        filename: String,
    },
    Error {
        message: String,
    },
}

impl Default for PrinterPhaseView {
    fn default() -> Self {
        Self::Ready
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PrinterEntryView {
    id: String,
    name: String,
    model: String,
    driver_id: String,
    host: String,
    port: u16,
    #[serde(default)]
    phase: PrinterPhaseView,
    #[serde(default)]
    nozzle_temp: i32,
    #[serde(default)]
    nozzle_target: i32,
    #[serde(default)]
    nozzle_temp_t1: i32,
    #[serde(default)]
    nozzle_target_t1: i32,
    #[serde(default)]
    bed_temp: i32,
    #[serde(default)]
    bed_target: i32,
    #[serde(default)]
    active_file: String,
    #[serde(default)]
    unit_code: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WsServerMsg {
    PrintersSnapshot {
        #[serde(default)]
        printers: Vec<PrinterEntryView>,
    },
    PrinterStatus {
        printer: Option<PrinterEntryView>,
    },
    ChannelOpened {
        channel_id: u16,
    },
    ChannelClosed {
        channel_id: u16,
        #[serde(default)]
        reason: String,
    },
    ChannelError {
        channel_id: u16,
        #[serde(default)]
        message: String,
    },
    Error {
        #[serde(default)]
        message: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum WsClientMsg<'a> {
    ListPrinters,
    RegisterPrinter {
        printer: NewPrinterPayload<'a>,
    },
    RemovePrinter {
        printer_id: &'a str,
    },
    OpenChannel {
        channel_id: u16,
        printer_id: &'a str,
        purpose: &'a str,
        filename: &'a str,
        total_bytes: u64,
    },
    CloseChannel {
        channel_id: u16,
    },
    ReportStatus {
        printer_id: &'a str,
        machine_status: &'a str,
        current_file: &'a str,
        nozzle_temp: i32,
        nozzle_target: i32,
        nozzle_temp_t1: i32,
        nozzle_target_t1: i32,
        bed_temp: i32,
        bed_target: i32,
        progress_bytes: u64,
        total_bytes: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<&'a str>,
    },
    ClearBed {
        printer_id: &'a str,
    },
    ClearError {
        printer_id: &'a str,
    },
}

#[derive(Debug, Serialize)]
struct NewPrinterPayload<'a> {
    id: &'a str,
    name: &'a str,
    model: &'a str,
    driver_id: &'a str,
    host: &'a str,
    port: u16,
}

#[derive(Debug, Clone)]
enum ChannelOpSpec {
    Control(&'static str),
    Upload {
        filename: String,
        data: Vec<u8>,
        start_after: bool,
    },
}

struct ActiveChannel {
    printer_id: String,
    printer_name: String,
    op_label: String,
    silent_error: bool,
    start_after: bool,
    op_kind: &'static str,
    op_spec: ChannelOpSpec,
    session: Option<FlashForgeSession>,
    ws_bytes_sent: u64,
    proxy_bytes_sent: u64,
    saw_proxy_progress: bool,
    last_ws_send_ms: f64,
    m29_not_before_ms: Option<f64>,
    last_activity_ms: f64,
}

/// Pure-Rust controller managing all GSlicer browser UI, slicing loop, WebGL viewport, and proxy protocol.
///
/// ```
/// use gslicer::app::FrontendApp;
/// use gslicer::host::MockHost;
///
/// let mut host = MockHost::default();
/// let mut app = FrontendApp::new();
/// app.init(&mut host);
/// assert_eq!(host.texts.get("wasm-status").map(String::as_str), Some("WASM: Ready"));
/// assert_eq!(host.ws_connects, 1);
/// ```
pub struct FrontendApp {
    pub runtime: WasmRuntime,
    pub viewport: ViewportState,
    models: Vec<PrinterModelInfo>,
    printers: Vec<PrinterEntryView>,
    selected_printer_id: Option<String>,
    active_profile: Option<PrinterProfile>,
    active_profile_key: String,
    mesh_loaded: bool,
    mesh_name: String,
    slicing: bool,
    slice_total_layers: usize,
    slice_rendered_layers: usize,
    slice_include_travel: bool,
    slice_pending_settings: Option<SliceSettings>,
    sliced_layers: usize,
    sliced_settings: Option<SliceSettings>,
    packaged_key: String,
    proxy_enabled: bool,
    standalone_model_id: String,
    ws_connected: bool,
    next_channel_id: u16,
    upload_retry_pending: bool,
    channels: BTreeMap<u16, ActiveChannel>,
    busy_printers: BTreeSet<String>,
    pending_upload: Option<PendingUpload>,
    toast_deadline_ms: f64,
    add_form_open: bool,
    show_mesh_pref: bool,
    show_travel_pref: bool,
    combing_pref: bool,
    fuzzy_skin_pref: bool,
    fuzzy_skin_inside_pref: bool,
    settings_overrides: Option<serde_json::Map<String, serde_json::Value>>,
    selected_retract_length: f64,
    selected_outer_perimeter_speed: f64,
    selected_exhaust_fan_speed: u8,
    selected_drool_level: f64,
}

#[derive(Debug, Clone)]
struct PendingUpload {
    printer_id: String,
    start_after: bool,
}

impl Default for FrontendApp {
    fn default() -> Self {
        Self::new()
    }
}

impl FrontendApp {
    /// Creates an uninitialized frontend controller.
    pub fn new() -> Self {
        Self {
            runtime: WasmRuntime::new(),
            viewport: ViewportState::new(),
            models: Vec::new(),
            printers: Vec::new(),
            selected_printer_id: None,
            active_profile: None,
            active_profile_key: String::new(),
            mesh_loaded: false,
            mesh_name: "model".into(),
            slicing: false,
            slice_total_layers: 0,
            slice_rendered_layers: 0,
            slice_include_travel: false,
            slice_pending_settings: None,
            sliced_layers: 0,
            sliced_settings: None,
            packaged_key: String::new(),
            proxy_enabled: true,
            standalone_model_id: "flashforge-adventurer-3-lite".into(),
            ws_connected: false,
            next_channel_id: 1,
            upload_retry_pending: false,
            channels: BTreeMap::new(),
            busy_printers: BTreeSet::new(),
            pending_upload: None,
            toast_deadline_ms: 0.0,
            add_form_open: false,
            show_mesh_pref: true,
            show_travel_pref: false,
            combing_pref: true,
            fuzzy_skin_pref: false,
            fuzzy_skin_inside_pref: false,
            settings_overrides: None,
            selected_retract_length: 0.8,
            selected_outer_perimeter_speed: 22.0,
            selected_exhaust_fan_speed: 0,
            selected_drool_level: 0.85,
        }
    }

    /// Initializes the UI, populates printer models and materials, starts WebSocket connection, and schedules background polling.
    pub fn init(&mut self, host: &mut impl FrontendHost) {
        self.models = self.runtime.registry.supported_models();
        self.proxy_enabled = host.has_proxy();
        self.show_mesh_pref = true;
        self.show_travel_pref = host.dom_get_checked("chk-show-travel");

        host.dom_set_text("wasm-status", "WASM: Ready");
        host.dom_set_class_name("wasm-status", "pill pill-ok");
        host.dom_set_text(
            "ws-status",
            if self.proxy_enabled {
                "Proxy: Connecting"
            } else {
                "Proxy: Standalone"
            },
        );
        host.dom_set_class_name(
            "ws-status",
            if self.proxy_enabled {
                "pill pill-warn"
            } else {
                "pill pill-muted"
            },
        );

        host.dom_toggle_class("standalone-printer-wrap", "hidden", self.proxy_enabled);
        host.dom_toggle_class("btn-toggle-add", "hidden", !self.proxy_enabled);
        host.dom_toggle_class("printer-list", "hidden", !self.proxy_enabled);
        host.dom_toggle_class("printer-actions", "hidden", !self.proxy_enabled);
        host.dom_toggle_class("btn-upload-print", "hidden", !self.proxy_enabled);
        host.dom_toggle_class("btn-upload-only", "hidden", !self.proxy_enabled);
        host.dom_set_text(
            "printers-sub-hint",
            if self.proxy_enabled {
                "(Shared Live Status)"
            } else {
                "(Download Only)"
            },
        );

        self.populate_models_dropdown(host);
        self.viewport.init_bed(host);
        if self.proxy_enabled {
            self.sync_active_profile_from_printer(host, None);
        } else {
            let model_id = self.standalone_model_id.clone();
            self.sync_active_profile_from_model(host, &model_id);
        }
        self.populate_materials_dropdown(host);
        if self.proxy_enabled {
            self.render_printers(host);
            host.ws_connect();
            host.set_timeout(TAG_BG_POLL, BG_POLL_INTERVAL_MS);
        }
        self.sync_controls(host);
        self.viewport.render_if_needed(host);
    }

    /// Handles button click events by DOM element ID.
    pub fn on_click(&mut self, host: &mut impl FrontendHost, id: &str) {
        match id {
            "btn-demo-cube" => self.load_demo_cube(host),
            "btn-calib-test" => self.load_calibration_test(host),
            "btn-extruder-test" => self.load_extruder_test(host),
            "btn-retract-test" => self.load_retract_test(host),
            "btn-slice" => self.start_slice(host),
            "btn-download" => self.download_job(host),
            "btn-upload-print" => self.start_upload(host, true),
            "btn-upload-only" => self.start_upload(host, false),
            "btn-reset-cam" => self.viewport.reset_camera(host),
            "btn-tilt-45" => {
                host.dom_set_value("set-rot-x", "45");
                host.dom_set_value("set-rot-y", "45");
                host.dom_set_value("set-rot-z", "0");
                if self.mesh_loaded && !self.slicing {
                    self.apply_mesh_transform(host);
                }
            }
            "btn-reset-pose" => {
                self.reset_pose_inputs(host);
                if self.mesh_loaded && !self.slicing {
                    self.apply_mesh_transform(host);
                }
            }
            "btn-toggle-add" => {
                self.add_form_open = !self.add_form_open;
                host.dom_toggle_class("add-printer-form", "hidden", !self.add_form_open);
            }
            "btn-cancel-add" => {
                self.add_form_open = false;
                host.dom_toggle_class("add-printer-form", "hidden", true);
            }
            "btn-poll-status" => {
                self.start_control_op(host, "fetch_status", "Poll Status", false)
            }
            "btn-pause" => self.start_control_op(host, "pause", "Pause", false),
            "btn-resume" => self.start_control_op(host, "resume", "Resume", false),
            "btn-cancel-print" => self.start_control_op(host, "cancel", "Cancel", false),
            "tab-btn-basic" => self.select_settings_tab(host, "basic"),
            "tab-btn-speed" => self.select_settings_tab(host, "speed"),
            "tab-btn-supports" => self.select_settings_tab(host, "supports"),
            "tab-btn-tools" => self.select_settings_tab(host, "tools"),
            "tab-btn-pose" => self.select_settings_tab(host, "pose"),
            "tab-btn-plugins" => self.select_settings_tab(host, "plugins"),
            "btn-remove-printer" => {
                if !self.ws_connected {
                    return;
                }
                if let Some(pid) = self.selected_printer_id.clone() {
                    self.send_ws_json(host, &WsClientMsg::RemovePrinter { printer_id: &pid });
                }
            }
            _ => {}
        }
    }

    /// Handles input/change events on checkboxes, sliders, and selects.
    pub fn on_input(&mut self, host: &mut impl FrontendHost, id: &str) {
        match id {
            "chk-show-mesh" => {
                self.show_mesh_pref = host.dom_get_checked("chk-show-mesh");
                self.viewport.set_show_mesh(host, self.show_mesh_pref);
            }
            "chk-show-travel" => {
                self.show_travel_pref = host.dom_get_checked("chk-show-travel");
                if !self.slicing {
                    self.refresh_toolpath_preview(host);
                }
            }
            "layer-slider" => {
                if !self.slicing {
                    self.refresh_toolpath_preview(host);
                }
            }
            "add-model" => {
                let model_id = host.dom_get_value("add-model");
                if let Some(m) = self.models.iter().find(|m| m.model_id == model_id) {
                    host.dom_set_value("add-port", &m.default_port.to_string());
                }
            }
            "standalone-model" => {
                let model_id = host.dom_get_value("standalone-model");
                if !model_id.is_empty() {
                    self.standalone_model_id = model_id.clone();
                    self.sync_active_profile_from_model(host, &model_id);
                    self.sync_controls(host);
                }
            }
            "set-material" => {
                let mat_id = host.dom_get_value("set-material");
                self.apply_material_preset(host, &mat_id);
            }
            "set-hotend-temp" | "set-bed-temp" | "set-print-speed"
            | "set-first-layer-speed" | "set-travel-speed" | "set-fan-speed" | "set-z-hop"
            | "set-flow" => {
                self.sync_material_dropdown(host);
            }
            "set-retract-length" => {
                let v = parse_f64(&host.dom_get_value("set-retract-length"), self.selected_retract_length);
                self.selected_retract_length = v.clamp(0.0, 10.0);
                self.sync_material_dropdown(host);
            }
            "set-rot-x" | "set-rot-y" | "set-rot-z" | "set-pos-x" | "set-pos-y" => {
                if self.mesh_loaded && !self.slicing {
                    self.apply_mesh_transform(host);
                }
            }
            "set-combing" => {
                self.combing_pref = host.dom_get_checked("set-combing");
            }
            "set-fuzzy-skin" => {
                self.fuzzy_skin_pref = host.dom_get_checked("set-fuzzy-skin");
            }
            "set-fuzzy-inside" => {
                self.fuzzy_skin_inside_pref = host.dom_get_checked("set-fuzzy-inside");
            }
            "set-cmyk-color" => {
                let hex = host.dom_get_value("set-cmyk-color");
                if let Some([c, m, y, k]) = SliceSettings::rgb_hex_to_cmyk(&hex) {
                    host.dom_set_value("set-cmyk-c", &format!("{:.0}", c * 100.0));
                    host.dom_set_value("set-cmyk-m", &format!("{:.0}", m * 100.0));
                    host.dom_set_value("set-cmyk-y", &format!("{:.0}", y * 100.0));
                    host.dom_set_value("set-cmyk-k", &format!("{:.0}", k * 100.0));
                }
            }
            "set-model-tool" => {
                if self.mesh_loaded && !self.slicing {
                    let default_tool = self.read_slice_settings(host).model_tool;
                    if let Some(mesh) = &self.runtime.mesh {
                        if mesh.triangle_tools.is_empty() {
                            let floats = mesh.to_vertex_normal_color_buffer(default_tool);
                            self.viewport.set_colored_mesh_floats(host, &floats);
                            self.viewport.render_if_needed(host);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Handles submitting the Add Printer form.
    pub fn on_submit_add_printer(&mut self, host: &mut impl FrontendHost) {
        if !self.ws_connected {
            self.show_toast(host, "Cannot register printer while proxy is offline", true, 3500);
            return;
        }
        let model_id = host.dom_get_value("add-model");
        let name = host.dom_get_value("add-name").trim().to_string();
        let host_ip = host.dom_get_value("add-host").trim().to_string();
        let port_raw = host.dom_get_value("add-port");
        let port = port_raw.trim().parse::<u16>().unwrap_or(0);

        let Some(model) = self.models.iter().find(|m| m.model_id == model_id).cloned() else {
            return;
        };
        if name.is_empty() {
            return;
        }

        let slug = slugify(&name);
        let stamp = (host.now_ms().max(0.0) as u64) % 1_000_000;
        let id = format!("{slug}-{stamp:x}");

        let ok = self.send_ws_json(
            host,
            &WsClientMsg::RegisterPrinter {
                printer: NewPrinterPayload {
                    id: &id,
                    name: &name,
                    model: &model.model_id,
                    driver_id: &model.driver_id,
                    host: &host_ip,
                    port,
                },
            },
        );
        if ok {
            self.selected_printer_id = Some(id);
            host.dom_set_value("add-name", "");
            host.dom_set_value("add-host", "");
            self.add_form_open = false;
            host.dom_toggle_class("add-printer-form", "hidden", true);
        }
    }

    /// Handles clicking a printer card (`select`), `clear-bed`, or `clear-error`.
    pub fn on_printer_action(&mut self, host: &mut impl FrontendHost, action: &str, printer_id: &str) {
        match action {
            "select" => {
                self.selected_printer_id = Some(printer_id.to_string());
                let selected = self.selected_printer();
                self.sync_active_profile_from_printer(host, selected.as_ref());
                self.render_printers(host);
                self.sync_controls(host);
            }
            "clear-bed" => {
                if !self.ws_connected {
                    self.show_toast(host, "Proxy WebSocket is not connected", true, 3500);
                    return;
                }
                self.send_ws_json(host, &WsClientMsg::ClearBed { printer_id });
            }
            "clear-error" => {
                if !self.ws_connected {
                    self.show_toast(host, "Proxy WebSocket is not connected", true, 3500);
                    return;
                }
                self.send_ws_json(host, &WsClientMsg::ClearError { printer_id });
            }
            _ => {}
        }
    }

    /// Parses and displays an uploaded or dropped STL or 3MF file on the bed.
    pub fn load_stl(&mut self, host: &mut impl FrontendHost, name: &str, bytes: &[u8]) {
        self.reset_pose_inputs(host);
        let opts = self.mesh_load_opts(name, 20.0);
        match self.runtime.load_stl(bytes, &opts) {
            Ok(stats) => {
                self.upload_loaded_mesh(host, &stats.name, stats.triangle_count, &stats.bounds.min, &stats.bounds.max);
                self.show_toast(
                    host,
                    &format!(
                        "Loaded {} ({} tris)",
                        stats.name,
                        format_with_commas(stats.triangle_count)
                    ),
                    false,
                    2500,
                );
            }
            Err(err) => {
                self.show_toast(host, &format!("Failed to load model: {err}"), true, 3500);
            }
        }
    }

    /// Loads raw `f32` triangle coordinates (`9 * N` floats) generated by a Python `goat` plugin.
    pub fn load_triangles_f32(
        &mut self,
        host: &mut impl FrontendHost,
        name: &str,
        floats: &[f32],
    ) -> i32 {
        self.load_triangles_tools_f32(host, name, floats, &[])
    }

    /// Loads raw `f32` triangle coordinates (`9 * N` floats) and optional per-triangle extruder tools (`N` bytes).
    pub fn load_triangles_tools_f32(
        &mut self,
        host: &mut impl FrontendHost,
        name: &str,
        floats: &[f32],
        tools: &[u8],
    ) -> i32 {
        self.reset_pose_inputs(host);
        self.runtime.last_error.clear();
        let opts = self.mesh_load_opts(name, 20.0);
        match self.runtime.load_triangles_tools_f32(floats, tools, &opts) {
            Ok(stats) => {
                self.upload_loaded_mesh(
                    host,
                    &stats.name,
                    stats.triangle_count,
                    &stats.bounds.min,
                    &stats.bounds.max,
                );
                0
            }
            Err(err) => {
                self.runtime.last_error = err.clone().into_bytes();
                self.show_toast(host, &format!("Script mesh error: {err}"), true, 3500);
                -1
            }
        }
    }

    /// Stores JSON `SliceSettings` overrides applied by active `goat` plugins (`""` or `"{}"` clears).
    pub fn apply_settings_overrides(&mut self, json: &str) -> i32 {
        self.runtime.last_error.clear();
        let trimmed = json.trim();
        if trimmed.is_empty() || trimmed == "null" {
            self.settings_overrides = None;
            return 0;
        }
        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(serde_json::Value::Object(map)) => {
                self.settings_overrides = if map.is_empty() { None } else { Some(map) };
                0
            }
            Ok(_) => {
                self.runtime.last_error = b"Settings override must be a JSON object".to_vec();
                -1
            }
            Err(err) => {
                self.runtime.last_error = err.to_string().into_bytes();
                -1
            }
        }
    }

    /// Rebuilds the WebGL toolpath buffers and re-packages G-code after `goat` layer hooks modify layers.
    pub fn repackage_sliced_layers(&mut self, host: &mut impl FrontendHost) -> i32 {
        self.runtime.last_error.clear();
        let total = self.runtime.layers.len();
        if total == 0 {
            self.runtime.last_error = b"No sliced layers to repackage".to_vec();
            return -1;
        }
        let settings = self
            .sliced_settings
            .clone()
            .unwrap_or_else(|| self.read_slice_settings(host));
        self.sliced_layers = total;
        self.slice_include_travel = host.dom_get_checked("chk-show-travel");
        self.refresh_toolpath_preview(host);
        self.packaged_key.clear();

        match self.ensure_packaged(host, &settings) {
            Ok(()) => {
                self.sync_controls(host);
                0
            }
            Err(err) => {
                self.runtime.last_error = err.clone().into_bytes();
                self.show_toast(host, &format!("Repackage error: {err}"), true, 3500);
                -1
            }
        }
    }

    /// Generates and displays the 20mm demo cube on the bed.
    pub fn load_demo_cube(&mut self, host: &mut impl FrontendHost) {
        self.reset_pose_inputs(host);
        let opts = self.mesh_load_opts("demo_cube", 20.0);
        let stats = self.runtime.load_demo_cube(&opts);
        self.upload_loaded_mesh(
            host,
            &stats.name,
            stats.triangle_count,
            &stats.bounds.min,
            &stats.bounds.max,
        );
    }

    /// Generates and displays the 4-layer hardware calibration test ready for download or upload.
    pub fn load_calibration_test(&mut self, host: &mut impl FrontendHost) {
        if self.slicing {
            return;
        }
        self.reset_pose_inputs(host);
        let profile = self.build_packaging_profile(host);
        let settings = self.read_slice_settings(host);
        match self.runtime.load_calibration_test(&profile, &settings) {
            Ok(pkg) => {
                self.mesh_loaded = false;
                self.mesh_name = "calibration_test".into();
                self.viewport.set_mesh_floats(host, &[]);
                self.viewport.set_ghost_mesh(host, false);
                host.dom_set_text(
                    "hud-model",
                    "Calibration Test · 5/10/20/35/50 mm/s · 0.1mm segs & 0.1/0.2mm raft",
                );
                host.dom_toggle_class("hud-model", "muted", false);

                let total = self.runtime.layers.len();
                self.sliced_layers = total;
                let mut calib_settings = settings;
                calib_settings.adhesion_type = AdhesionType::None;
                self.sliced_settings = Some(calib_settings);

                self.slice_include_travel = host.dom_get_checked("chk-show-travel");
                let mut floats = Vec::new();
                for layer in &self.runtime.layers {
                    if layer.index == 0 {
                        if let Some(s) = &self.sliced_settings {
                            self.append_purge_line_floats(layer, s, &mut floats);
                        }
                    }
                    layer.append_to_line_buffer_filtered(&mut floats, self.slice_include_travel);
                }
                self.viewport.set_toolpath_floats(host, &floats);

                host.dom_set_attr("layer-slider", "min", "1");
                host.dom_set_attr("layer-slider", "max", &total.max(1).to_string());
                host.dom_set_value("layer-slider", &total.max(1).to_string());
                host.dom_set_disabled("layer-slider", total == 0);
                host.dom_set_text("layer-label", &format!("{total} / {total}"));
                host.dom_set_text("hud-layers", &format!("Layers: {}", pkg.layers));
                host.dom_set_text(
                    "hud-filament",
                    &format!("Filament: {:.1} mm", pkg.filament_mm),
                );
                host.dom_set_text(
                    "hud-time",
                    &format!("Est. Time: {}", format_duration(pkg.print_time_sec)),
                );
                self.sync_controls(host);
                self.viewport.render_if_needed(host);
            }
            Err(err) => {
                self.show_toast(host, &format!("Calibration generation error: {err}"), true, 3500);
            }
        }
    }

    /// Generates and displays the 6-strip zero-retraction extruder motor diagnostic test.
    pub fn load_extruder_test(&mut self, host: &mut impl FrontendHost) {
        if self.slicing {
            return;
        }
        self.reset_pose_inputs(host);
        let profile = self.build_packaging_profile(host);
        let settings = self.read_slice_settings(host);
        match self.runtime.load_extruder_test(&profile, &settings) {
            Ok(pkg) => self.present_diagnostic_result(
                host,
                pkg,
                settings,
                "extruder_test",
                "Extruder Diagnostic · 6 strips · 0 retractions · ~65s",
                "Extruder Test ready: 1=G1 E only, 2=FlashPrint F+E 2x, 3/4=E+F F1200/F300, 5=M83, 6=F300 5x",
            ),
            Err(err) => {
                self.show_toast(host, &format!("Extruder diagnostic error: {err}"), true, 3500);
            }
        }
    }

    /// Generates and displays the 5-row Retraction & Resume-Dwell (`0/250/500/1000/1500 ms`) calibration test.
    pub fn load_retract_test(&mut self, host: &mut impl FrontendHost) {
        if self.slicing {
            return;
        }
        self.reset_pose_inputs(host);
        let profile = self.build_packaging_profile(host);
        let settings = self.read_slice_settings(host);
        let retract_v = if profile.dialect.eq_ignore_ascii_case("flashforge-gx") {
            settings.retract_speed.min(60.0)
        } else {
            settings.retract_speed
        };
        let retract_f = (retract_v * 60.0).round() as i32;
        let hud_label =
            format!("Retract & Dwell Test · 0.4mm · 100°C · {retract_v:.0} mm/s · F{retract_f} retract");
        let toast_msg = format!(
            "Retract & Dwell Test ready: 25 mm/s, 5.0mm @ {retract_v:.0}mm/s (F{retract_f}) retract, 0/250/500/1000/1500ms dwell, 120mm/s travel"
        );
        match self.runtime.load_retract_test(&profile, &settings) {
            Ok(pkg) => self.present_diagnostic_result(
                host,
                pkg,
                settings,
                "retract_dwell_test",
                &hud_label,
                &toast_msg,
            ),
            Err(err) => {
                self.show_toast(host, &format!("Retract test error: {err}"), true, 3500);
            }
        }
    }

    fn present_diagnostic_result(
        &mut self,
        host: &mut impl FrontendHost,
        pkg: crate::PackageJobResult,
        mut settings: SliceSettings,
        mesh_name: &str,
        hud_label: &str,
        toast_msg: &str,
    ) {
        self.mesh_loaded = false;
        self.mesh_name = mesh_name.into();
        self.viewport.set_mesh_floats(host, &[]);
        self.viewport.set_ghost_mesh(host, false);
        host.dom_set_text("hud-model", hud_label);
        host.dom_toggle_class("hud-model", "muted", false);

        let total = self.runtime.layers.len();
        self.sliced_layers = total;
        settings.adhesion_type = AdhesionType::None;
        settings.purge_line = false;
        self.sliced_settings = Some(settings);

        self.slice_include_travel = host.dom_get_checked("chk-show-travel");
        let mut floats = Vec::new();
        for layer in &self.runtime.layers {
            layer.append_to_line_buffer_filtered(&mut floats, self.slice_include_travel);
        }
        self.viewport.set_toolpath_floats(host, &floats);

        host.dom_set_attr("layer-slider", "min", "1");
        host.dom_set_attr("layer-slider", "max", &total.max(1).to_string());
        host.dom_set_value("layer-slider", &total.max(1).to_string());
        host.dom_set_disabled("layer-slider", total == 0);
        host.dom_set_text("layer-label", &format!("{total} / {total}"));
        let filament_d = self
            .active_profile
            .as_ref()
            .map_or(1.75, |p| p.filament_diameter)
            .max(0.1);
        let radius = filament_d * 0.5;
        let grams = (pkg.filament_mm.max(0.0) * std::f64::consts::PI * radius * radius / 1000.0) * 1.24;
        self.runtime.last_filament_grams = grams;
        host.dom_set_text("hud-layers", &format!("Layers: {}", pkg.layers));
        host.dom_set_text(
            "hud-filament",
            &format!("Filament: {:.1} g ({:.0} mm)", grams, pkg.filament_mm),
        );
        host.dom_set_text(
            "hud-time",
            &format!("Est. Time: {}", format_duration(pkg.print_time_sec)),
        );
        self.sync_controls(host);
        self.viewport.render_if_needed(host);
        self.show_toast(host, toast_msg, false, 5000);
    }

    fn reset_pose_inputs(&self, host: &mut impl FrontendHost) {
        host.dom_set_value("set-rot-x", "0");
        host.dom_set_value("set-rot-y", "0");
        host.dom_set_value("set-rot-z", "0");
        host.dom_set_value("set-pos-x", "0");
        host.dom_set_value("set-pos-y", "0");
    }

    fn apply_mesh_transform(&mut self, host: &mut impl FrontendHost) {
        let (bed_w, bed_d) = match &self.active_profile {
            Some(p) => (p.bed_width, p.bed_depth),
            None => (150.0, 150.0),
        };
        let rot_x = parse_f64(&host.dom_get_value("set-rot-x"), 0.0).clamp(-360.0, 360.0);
        let rot_y = parse_f64(&host.dom_get_value("set-rot-y"), 0.0).clamp(-360.0, 360.0);
        let rot_z = parse_f64(&host.dom_get_value("set-rot-z"), 0.0).clamp(-360.0, 360.0);
        let pos_x = parse_f64(&host.dom_get_value("set-pos-x"), 0.0).clamp(-bed_w * 0.5, bed_w * 0.5);
        let pos_y = parse_f64(&host.dom_get_value("set-pos-y"), 0.0).clamp(-bed_d * 0.5, bed_d * 0.5);
        let opts = self.mesh_load_opts(&self.mesh_name.clone(), 20.0);
        if let Ok(stats) = self
            .runtime
            .transform_mesh(rot_x, rot_y, rot_z, pos_x, pos_y, &opts)
        {
            self.upload_loaded_mesh(
                host,
                &stats.name,
                stats.triangle_count,
                &stats.bounds.min,
                &stats.bounds.max,
            );
        }
    }

    /// Forwards pointer/wheel events into the 3D viewport.
    pub fn on_pointer(
        &mut self,
        host: &mut impl FrontendHost,
        kind: i32,
        x: f64,
        y: f64,
        button: i32,
        shift: bool,
    ) {
        self.viewport.on_pointer(host, kind, x, y, button, shift);
    }

    /// Marks the viewport dirty after canvas resize.
    pub fn on_resize(&mut self, host: &mut impl FrontendHost) {
        self.viewport.mark_dirty(host);
    }

    /// Runs one animation frame: advances live slicing (if active) and renders the 3D viewport.
    pub fn on_frame(&mut self, host: &mut impl FrontendHost) {
        if self.slicing {
            let start = host.now_ms();
            self.step_slicing_frame(host, start);
        }
        self.viewport.render_if_needed(host);
    }

    /// Dispatches scheduled browser timer callbacks by tag.
    pub fn on_timeout(&mut self, host: &mut impl FrontendHost, tag: i32) {
        match tag {
            TAG_TOAST_HIDE => {
                if host.now_ms() + 10.0 >= self.toast_deadline_ms {
                    host.dom_toggle_class("toast-bar", "hidden", true);
                }
            }
            TAG_WS_RECONNECT => {
                if self.proxy_enabled && !self.ws_connected {
                    host.dom_set_text("ws-status", "Proxy: Connecting");
                    host.dom_set_class_name("ws-status", "pill pill-warn");
                    host.ws_connect();
                }
            }
            TAG_POST_UPLOAD_POLL => {
                if let Some(p) = self.selected_printer() {
                    if p.driver_id == "flashforge"
                        && !p.host.is_empty()
                        && p.port > 0
                        && !self.busy_printers.contains(&p.id)
                    {
                        self.start_control_op(host, "fetch_status", "Poll Status", true);
                    }
                }
            }
            TAG_BG_POLL => {
                if !self.proxy_enabled {
                    return;
                }
                if self.ws_connected {
                    let now = host.now_ms();
                    let stale: Vec<(u16, bool)> = self
                        .channels
                        .iter()
                        .filter(|(_, ch)| {
                            (ch.silent_error || ch.session.is_none())
                                && now - ch.last_activity_ms >= CHANNEL_STALE_TIMEOUT_MS
                        })
                        .map(|(&cid, ch)| (cid, ch.silent_error))
                        .collect();
                    for (cid, silent) in stale {
                        let msg = if silent {
                            None
                        } else {
                            Some("Timed out waiting for bridge")
                        };
                        self.close_channel(host, cid, msg);
                    }
                    if let Some(p) = self.selected_printer() {
                        let busy = self.busy_printers.contains(&p.id);
                        let skip = matches!(
                            p.phase,
                            PrinterPhaseView::Uploading { .. } | PrinterPhaseView::Error { .. }
                        );
                        if p.driver_id == "flashforge"
                            && !p.host.is_empty()
                            && p.port > 0
                            && !busy
                            && !skip
                        {
                            self.start_control_op(host, "fetch_status", "Poll Status", true);
                        }
                    }
                }
                host.set_timeout(TAG_BG_POLL, BG_POLL_INTERVAL_MS);
            }
            TAG_PUMP_UPLOAD | TAG_UPLOAD_WINDOW_RETRY => {
                if tag == TAG_UPLOAD_WINDOW_RETRY {
                    self.upload_retry_pending = false;
                }
                let cids: Vec<u16> = self.channels.keys().copied().collect();
                for cid in cids {
                    if self.channels.contains_key(&cid) {
                        self.pump_channel(host, cid);
                    }
                }
            }
            _ => {}
        }
    }

    /// Handles WebSocket connection opening.
    pub fn on_ws_open(&mut self, host: &mut impl FrontendHost) {
        self.ws_connected = true;
        host.dom_set_text("ws-status", "Proxy: Connected");
        host.dom_set_class_name("ws-status", "pill pill-ok");
        self.send_ws_json(host, &WsClientMsg::ListPrinters);
        self.sync_controls(host);
    }

    /// Handles WebSocket disconnection and schedules automatic reconnect.
    pub fn on_ws_close(&mut self, host: &mut impl FrontendHost) {
        self.ws_connected = false;
        if !self.proxy_enabled {
            return;
        }
        host.dom_set_text("ws-status", "Proxy: Offline");
        host.dom_set_class_name("ws-status", "pill pill-err");

        let cids: Vec<u16> = self.channels.keys().copied().collect();
        for cid in cids {
            if let Some(ch) = self.channels.remove(&cid) {
                self.busy_printers.remove(&ch.printer_id);
            }
        }
        self.sync_controls(host);
        host.set_timeout(TAG_WS_RECONNECT, WS_RECONNECT_MS);
    }

    /// Handles incoming JSON control messages from the proxy WebSocket.
    pub fn on_ws_text(&mut self, host: &mut impl FrontendHost, text: &str) {
        let Ok(msg) = serde_json::from_str::<WsServerMsg>(text) else {
            return;
        };
        match msg {
            WsServerMsg::PrintersSnapshot { printers } => {
                self.printers = printers;
                let keep = self
                    .selected_printer_id
                    .as_ref()
                    .is_some_and(|id| self.printers.iter().any(|p| &p.id == id));
                if !keep {
                    self.selected_printer_id = self.printers.first().map(|p| p.id.clone());
                }
                let selected = self.selected_printer();
                self.sync_active_profile_from_printer(host, selected.as_ref());
                self.render_printers(host);
                self.sync_controls(host);
                self.maybe_start_pending_upload(host);
            }
            WsServerMsg::PrinterStatus { printer: Some(p) } => {
                let mut resume_cids = Vec::new();
                if let PrinterPhaseView::Uploading { bytes_sent, .. } = p.phase {
                    for (&cid, ch) in &mut self.channels {
                        if ch.printer_id == p.id {
                            ch.proxy_bytes_sent = ch.proxy_bytes_sent.max(bytes_sent);
                            if bytes_sent > 0 {
                                ch.saw_proxy_progress = true;
                            }
                            resume_cids.push(cid);
                        }
                    }
                }
                if let Some(existing) = self.printers.iter_mut().find(|cur| cur.id == p.id) {
                    *existing = p.clone();
                } else {
                    self.printers.push(p.clone());
                }
                if self.selected_printer_id.is_none() {
                    self.selected_printer_id = Some(p.id.clone());
                }
                if self.selected_printer_id.as_deref() == Some(&p.id) {
                    self.sync_active_profile_from_printer(host, Some(&p));
                }
                self.render_printers(host);
                self.sync_controls(host);
                for cid in resume_cids {
                    if self.channels.contains_key(&cid) {
                        self.pump_channel(host, cid);
                    }
                }
                self.maybe_start_pending_upload(host);
            }
            WsServerMsg::PrinterStatus { printer: None } => {}
            WsServerMsg::ChannelOpened { channel_id } => {
                self.activate_channel(host, channel_id);
            }
            WsServerMsg::ChannelClosed { channel_id, reason } => {
                if let Some(ch) = self.channels.remove(&channel_id) {
                    self.busy_printers.remove(&ch.printer_id);
                    if let Some(sess) = ch.session.as_ref().filter(|s| s.is_post_commit_closing()) {
                        if ch.op_kind == "upload_last_package" {
                            let msg = sess.done_message();
                            let toast = if msg.is_empty() {
                                "Upload complete".to_string()
                            } else {
                                msg.to_string()
                            };
                            self.show_toast(host, &toast, false, 3500);
                            if ch.start_after {
                                host.set_timeout(TAG_POST_UPLOAD_POLL, 3000);
                            }
                        } else if ch.op_kind != "fetch_status" {
                            let msg = sess.done_message();
                            let toast = if msg.is_empty() {
                                format!("{} sent", ch.op_label)
                            } else {
                                msg.to_string()
                            };
                            self.show_toast(host, &toast, false, 3500);
                            self.start_control_op(host, "fetch_status", "Poll Status", true);
                        }
                        self.sync_controls(host);
                        return;
                    }
                    let base = if reason.is_empty() {
                        "Channel closed".to_string()
                    } else {
                        reason
                    };
                    let err_msg = format_channel_error_detail(&base, Some(&ch));
                    if !ch.silent_error {
                        self.report_error_to_proxy(host, &ch.printer_id, &err_msg);
                        self.show_toast(host, &format!("{} failed: {err_msg}", ch.op_label), true, 8000);
                    }
                    self.sync_controls(host);
                }
            }
            WsServerMsg::ChannelError {
                channel_id,
                message,
            } => {
                let msg_text = if message.is_empty() {
                    "Channel error".to_string()
                } else {
                    message
                };
                if let Some(ch) = self.channels.remove(&channel_id) {
                    self.busy_printers.remove(&ch.printer_id);
                    let detail = format_channel_error_detail(&msg_text, Some(&ch));
                    if !ch.silent_error {
                        self.report_error_to_proxy(host, &ch.printer_id, &detail);
                        self.show_toast(
                            host,
                            &format!("{} failed: {detail}", ch.op_label),
                            true,
                            8000,
                        );
                    }
                    self.sync_controls(host);
                } else {
                    self.show_toast(host, &msg_text, true, 8000);
                }
            }
            WsServerMsg::Error { message } => {
                if !message.is_empty() {
                    self.show_toast(host, &message, true, 3500);
                }
            }
        }
    }

    /// Handles incoming multiplexed binary channel frames `[channel_id: u16 BE][payload]`.
    pub fn on_ws_binary(&mut self, host: &mut impl FrontendHost, bytes: &[u8]) {
        if bytes.len() < 2 {
            return;
        }
        let cid = u16::from_be_bytes([bytes[0], bytes[1]]);
        let payload = &bytes[2..];
        let now = host.now_ms();
        let Some(ch) = self.channels.get_mut(&cid) else {
            return;
        };
        ch.last_activity_ms = now;
        if let Some(session) = ch.session.as_mut() {
            session.feed(payload);
            self.pump_channel(host, cid);
        }
    }

    fn upload_loaded_mesh(
        &mut self,
        host: &mut impl FrontendHost,
        name: &str,
        tri_count: usize,
        bmin: &[f64; 3],
        bmax: &[f64; 3],
    ) {
        self.mesh_loaded = true;
        self.mesh_name = if name.is_empty() {
            "model".into()
        } else {
            name.to_string()
        };
        let default_tool = self.read_slice_settings(host).model_tool;
        if let Some(mesh) = &self.runtime.mesh {
            let floats = mesh.to_vertex_normal_color_buffer(default_tool);
            self.viewport.set_colored_mesh_floats(host, &floats);
        }
        let sx = bmax[0] - bmin[0];
        let sy = bmax[1] - bmin[1];
        let sz = bmax[2] - bmin[2];
        host.dom_set_text(
            "hud-model",
            &format!(
                "{} · {} tris · {sx:.1}×{sy:.1}×{sz:.1} mm",
                self.mesh_name,
                format_with_commas(tri_count)
            ),
        );
        host.dom_toggle_class("hud-model", "muted", false);
        self.clear_slice_preview(host);
        self.viewport.render_if_needed(host);
    }

    fn clear_slice_preview(&mut self, host: &mut impl FrontendHost) {
        self.sliced_layers = 0;
        self.sliced_settings = None;
        self.packaged_key.clear();
        self.runtime.last_package = None;
        self.viewport.set_toolpath_floats(host, &[]);
        host.dom_set_attr("layer-slider", "min", "1");
        host.dom_set_attr("layer-slider", "max", "1");
        host.dom_set_value("layer-slider", "1");
        host.dom_set_disabled("layer-slider", true);
        host.dom_set_text("layer-label", "— / —");
        host.dom_set_text("hud-layers", "Layers: —");
        host.dom_set_text("hud-filament", "Filament: —");
        host.dom_set_text("hud-time", "Est. Time: —");
        self.sync_controls(host);
    }

    fn start_slice(&mut self, host: &mut impl FrontendHost) {
        if !self.mesh_loaded || self.slicing {
            return;
        }
        let settings = self.read_slice_settings(host);
        let total = match self.runtime.slice_begin(&settings) {
            Ok(n) => n.max(1),
            Err(err) => {
                self.show_toast(host, &format!("Slicing error: {err}"), true, 3500);
                return;
            }
        };

        self.slicing = true;
        self.pending_upload = None;
        self.sliced_layers = 0;
        self.sliced_settings = None;
        self.packaged_key.clear();
        self.runtime.last_package = None;
        self.slice_total_layers = total;
        self.slice_rendered_layers = 0;
        self.slice_include_travel = host.dom_get_checked("chk-show-travel");
        self.slice_pending_settings = Some(settings);

        self.sync_controls(host);
        self.viewport.set_toolpath_floats(host, &[]);
        self.viewport.set_show_mesh(host, self.show_mesh_pref);
        self.viewport.set_ghost_mesh(host, true);

        host.dom_toggle_class("btn-slice", "btn-slicing", true);
        host.dom_set_style("btn-slice", "--slice-progress", "0%");
        host.dom_set_text("btn-slice", &format!("Slicing 0/{total}"));

        host.dom_set_attr("layer-slider", "min", "1");
        host.dom_set_attr("layer-slider", "max", &total.to_string());
        host.dom_set_value("layer-slider", "1");
        host.dom_set_disabled("layer-slider", true);
        host.dom_set_text("layer-label", &format!("0 / {total}"));
        host.dom_set_text("hud-layers", &format!("Layers: 0 / {total}"));
        host.dom_set_text("hud-filament", "Filament: —");
        host.dom_set_text("hud-time", "Est. Time: —");

        self.viewport.mark_dirty(host);
    }

    fn step_slicing_frame(&mut self, host: &mut impl FrontendHost, frame_start_ms: f64) {
        let total = self.slice_total_layers.max(1);
        let step = loop {
            match self.runtime.slice_step(2) {
                Ok(step) => {
                    if step.finished || host.now_ms() - frame_start_ms >= 10.0 {
                        break step;
                    }
                }
                Err(err) => {
                    self.finish_slicing_cleanup(host);
                    self.show_toast(host, &format!("Slicing error: {err}"), true, 3500);
                    return;
                }
            }
        };
        let completed = step.completed_layers;
        let finished = step.finished;

        if completed > self.slice_rendered_layers {
            let purge_settings = self.slice_pending_settings.as_ref().cloned().unwrap_or_default();
            let slice_layers: &[SliceLayer] = if let Some(job) = &self.runtime.slice_job {
                job.layers()
            } else {
                &self.runtime.layers
            };
            let end = completed.min(slice_layers.len());
            let start = self.slice_rendered_layers.min(end);
            let mut delta = Vec::new();
            for layer in &slice_layers[start..end] {
                if layer.index == 0 {
                    self.append_purge_line_floats(layer, &purge_settings, &mut delta);
                }
                layer.append_to_line_buffer_filtered(&mut delta, self.slice_include_travel);
            }
            self.viewport.append_toolpath_floats(host, &delta);
            self.slice_rendered_layers = end;
        }

        let rendered = self.slice_rendered_layers;
        let pct = ((rendered as f64 / total as f64) * 100.0).min(100.0);
        host.dom_set_text("btn-slice", &format!("Slicing {rendered}/{total}"));
        host.dom_set_style("btn-slice", "--slice-progress", &format!("{pct:.1}%"));
        host.dom_set_value("layer-slider", &rendered.max(1).to_string());
        host.dom_set_text("layer-label", &format!("{rendered} / {total}"));
        host.dom_set_text("hud-layers", &format!("Layers: {rendered} / {total}"));

        if !finished {
            host.request_frame();
            return;
        }

        let settings = self.slice_pending_settings.take().unwrap_or_default();
        self.sliced_layers = rendered;
        self.sliced_settings = Some(settings.clone());
        self.finish_slicing_cleanup(host);

        if rendered > 0 {
            host.dom_set_attr("layer-slider", "min", "1");
            host.dom_set_attr("layer-slider", "max", &rendered.to_string());
            host.dom_set_value("layer-slider", &rendered.to_string());
            host.dom_set_disabled("layer-slider", false);
            host.dom_set_text("layer-label", &format!("{rendered} / {rendered}"));

            if let Err(err) = self.ensure_packaged(host, &settings) {
                self.show_toast(host, &format!("Packaging error: {err}"), true, 3500);
            }
            host.goat_notify_sliced(rendered);
        }
        self.sync_controls(host);
    }

    fn finish_slicing_cleanup(&mut self, host: &mut impl FrontendHost) {
        self.slicing = false;
        self.viewport.set_ghost_mesh(host, false);
        self.viewport.set_show_mesh(host, self.show_mesh_pref);
        host.dom_toggle_class("btn-slice", "btn-slicing", false);
        host.dom_set_style("btn-slice", "--slice-progress", "");
        host.dom_set_text("btn-slice", "Slice");
        self.sync_controls(host);
    }

    fn refresh_toolpath_preview(&mut self, host: &mut impl FrontendHost) {
        if self.sliced_layers == 0 {
            return;
        }
        let raw = host.dom_get_value("layer-slider");
        let parsed = raw.trim().parse::<usize>().unwrap_or(self.sliced_layers);
        let layer_num = parsed.clamp(1, self.sliced_layers);
        let include_travel = host.dom_get_checked("chk-show-travel");
        self.show_travel_pref = include_travel;

        let end = layer_num.min(self.runtime.layers.len());
        let settings = self
            .sliced_settings
            .clone()
            .unwrap_or_else(|| self.read_slice_settings(host));
        let mut floats = Vec::new();
        for (i, layer) in self.runtime.layers[..end].iter().enumerate() {
            if i == 0 {
                self.append_purge_line_floats(layer, &settings, &mut floats);
            }
            layer.append_to_line_buffer_filtered(&mut floats, include_travel);
        }
        self.viewport.set_toolpath_floats(host, &floats);
        host.dom_set_text("layer-label", &format!("{layer_num} / {}", self.sliced_layers));
        self.viewport.render_if_needed(host);
    }

    fn append_purge_line_floats(
        &self,
        layer0: &SliceLayer,
        settings: &SliceSettings,
        out: &mut Vec<f32>,
    ) {
        let fallback_profile;
        let profile = match &self.active_profile {
            Some(p) => p,
            None => {
                fallback_profile = self
                    .runtime
                    .registry
                    .create_profile("flashforge-adventurer-3-lite", "local", "", "", 0)
                    .unwrap_or_default();
                &fallback_profile
            }
        };
        let Some(pts) = GCodeEmitter::compute_purge_line(layer0, profile, settings) else {
            return;
        };
        let zf = layer0.z as f32;
        let (r, g, b) = (0.98f32, 0.80f32, 0.15f32);
        for w in pts.windows(2) {
            out.extend_from_slice(&[
                w[0].x as f32,
                w[0].y as f32,
                zf,
                r,
                g,
                b,
                w[1].x as f32,
                w[1].y as f32,
                zf,
                r,
                g,
                b,
            ]);
        }
    }

    fn ensure_packaged(
        &mut self,
        host: &mut impl FrontendHost,
        settings: &SliceSettings,
    ) -> Result<(), String> {
        let profile = self.build_packaging_profile(host);
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.active_profile_key,
            self.mesh_name,
            self.sliced_layers,
            profile.hotend_temp,
            profile.second_hotend_temp,
            profile.bed_temp,
            serde_json::to_string(settings).unwrap_or_default(),
        );
        if self.runtime.last_package.is_some() && self.packaged_key == key {
            return Ok(());
        }
        let filament_d = profile.filament_diameter.max(0.1);
        let pkg = self.runtime.package_job(PackageJobRequest {
            profile,
            settings: settings.clone(),
            filename: self.mesh_name.clone(),
        })?;
        self.packaged_key = key;
        let radius = filament_d * 0.5;
        let grams = (pkg.filament_mm.max(0.0) * std::f64::consts::PI * radius * radius / 1000.0) * 1.24;
        self.runtime.last_filament_grams = grams;
        host.dom_set_text("hud-layers", &format!("Layers: {}", pkg.layers));
        host.dom_set_text(
            "hud-filament",
            &format!("Filament: {:.1} g ({:.0} mm)", grams, pkg.filament_mm),
        );
        host.dom_set_text(
            "hud-time",
            &format!("Est. Time: {}", format_duration(pkg.print_time_sec)),
        );
        Ok(())
    }

    fn download_job(&mut self, host: &mut impl FrontendHost) {
        if self.sliced_layers == 0 {
            self.show_toast(host, "Slice the model first", true, 3500);
            return;
        }
        let settings = self
            .sliced_settings
            .clone()
            .unwrap_or_else(|| self.read_slice_settings(host));
        match self.ensure_packaged(host, &settings) {
            Ok(()) => {
                if let Some((name, bytes)) = &self.runtime.last_package {
                    host.download_bytes(name, bytes);
                } else {
                    host.download_bytes("print.gcode", &self.runtime.last_binary);
                }
            }
            Err(err) => {
                self.show_toast(host, &format!("Download error: {err}"), true, 3500);
            }
        }
    }

    fn start_upload(&mut self, host: &mut impl FrontendHost, start_after: bool) {
        if !self.proxy_enabled {
            self.show_toast(
                host,
                "Direct printing requires a GSlicer proxy; use Download instead",
                true,
                3500,
            );
            return;
        }
        let Some(printer) = self.selected_printer() else {
            self.show_toast(host, "Select a printer first", true, 3500);
            return;
        };
        if !self.ws_connected {
            self.show_toast(host, "Proxy WebSocket is not connected", true, 3500);
            return;
        }
        let printer_cids: Vec<u16> = self
            .channels
            .iter()
            .filter(|(_, ch)| ch.printer_id == printer.id)
            .map(|(&cid, _)| cid)
            .collect();
        if !printer_cids.is_empty()
            && printer_cids.iter().all(|cid| {
                self.channels
                    .get(cid)
                    .is_some_and(|ch| ch.silent_error && ch.op_kind == "fetch_status")
            })
        {
            for cid in printer_cids {
                self.close_channel(host, cid, None);
            }
        }
        if self.busy_printers.contains(&printer.id) {
            self.show_toast(
                host,
                &format!("Printer '{}' is busy with another command", printer.name),
                true,
                3500,
            );
            return;
        }
        if self.sliced_layers == 0 {
            self.show_toast(host, "Slice the model first", true, 3500);
            return;
        }
        let settings = self
            .sliced_settings
            .clone()
            .unwrap_or_else(|| self.read_slice_settings(host));
        if let Err(err) = self.ensure_packaged(host, &settings) {
            self.show_toast(host, &format!("Upload failed: {err}"), true, 3500);
            return;
        }
        if matches!(
            printer.phase,
            PrinterPhaseView::Printing { .. }
                | PrinterPhaseView::Uploading { .. }
                | PrinterPhaseView::DoneNeedsClear { .. }
        ) {
            self.pending_upload = Some(PendingUpload {
                printer_id: printer.id.clone(),
                start_after,
            });
            self.show_toast(
                host,
                &format!("Printer '{}' is busy — waiting to print once ready", printer.name),
                false,
                4000,
            );
            self.sync_controls(host);
            return;
        }
        let Some((filename, data)) = self.runtime.last_package.clone() else {
            self.show_toast(host, "No packaged job available", true, 3500);
            return;
        };
        let total_bytes = data.len() as u64;
        let fname_ref = filename.clone();
        self.open_channel_session(
            host,
            &printer,
            "upload",
            "Upload",
            false,
            start_after,
            &fname_ref,
            total_bytes,
            ChannelOpSpec::Upload {
                filename,
                data,
                start_after,
            },
        );
    }

    fn maybe_start_pending_upload(&mut self, host: &mut impl FrontendHost) {
        let Some(pending) = self.pending_upload.clone() else {
            return;
        };
        if !self.ws_connected || self.busy_printers.contains(&pending.printer_id) {
            return;
        }
        let is_ready = self
            .printers
            .iter()
            .any(|p| p.id == pending.printer_id && matches!(p.phase, PrinterPhaseView::Ready));
        if is_ready {
            self.pending_upload = None;
            self.selected_printer_id = Some(pending.printer_id);
            self.start_upload(host, pending.start_after);
        }
    }

    fn start_control_op(
        &mut self,
        host: &mut impl FrontendHost,
        op: &'static str,
        label: &str,
        silent_error: bool,
    ) {
        let Some(printer) = self.selected_printer() else {
            return;
        };
        if !self.ws_connected || self.busy_printers.contains(&printer.id) {
            return;
        }
        self.open_channel_session(
            host,
            &printer,
            "control",
            label,
            silent_error,
            false,
            "",
            0,
            ChannelOpSpec::Control(op),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_channel_session(
        &mut self,
        host: &mut impl FrontendHost,
        printer: &PrinterEntryView,
        purpose: &str,
        op_label: &str,
        silent_error: bool,
        start_after: bool,
        filename: &str,
        total_bytes: u64,
        op_spec: ChannelOpSpec,
    ) {
        let Some(cid) = self.alloc_channel_id() else {
            self.show_toast(host, "Exhausted WebSocket channel IDs", true, 3500);
            return;
        };
        let op_kind = match &op_spec {
            ChannelOpSpec::Control(op) => *op,
            ChannelOpSpec::Upload { .. } => "upload_last_package",
        };
        let now = host.now_ms();
        self.busy_printers.insert(printer.id.clone());
        self.channels.insert(
            cid,
            ActiveChannel {
                printer_id: printer.id.clone(),
                printer_name: printer.name.clone(),
                op_label: op_label.to_string(),
                silent_error,
                start_after,
                op_kind,
                op_spec,
                session: None,
                ws_bytes_sent: 0,
                proxy_bytes_sent: 0,
                saw_proxy_progress: false,
                last_ws_send_ms: 0.0,
                m29_not_before_ms: None,
                last_activity_ms: now,
            },
        );
        self.sync_controls(host);

        let sent = self.send_ws_json(
            host,
            &WsClientMsg::OpenChannel {
                channel_id: cid,
                printer_id: &printer.id,
                purpose,
                filename,
                total_bytes,
            },
        );
        if !sent {
            self.channels.remove(&cid);
            self.busy_printers.remove(&printer.id);
            self.sync_controls(host);
        }
    }

    fn activate_channel(&mut self, host: &mut impl FrontendHost, cid: u16) {
        let now = host.now_ms();
        let Some(ch) = self.channels.get_mut(&cid) else {
            return;
        };
        ch.last_activity_ms = now;
        let op = match &ch.op_spec {
            ChannelOpSpec::Control("fetch_info") => FlashForgeOp::FetchInfo,
            ChannelOpSpec::Control("fetch_status") => FlashForgeOp::FetchStatus,
            ChannelOpSpec::Control("list_files") => FlashForgeOp::ListFiles,
            ChannelOpSpec::Control("pause") => FlashForgeOp::Pause,
            ChannelOpSpec::Control("resume") => FlashForgeOp::Resume,
            ChannelOpSpec::Control("cancel") => FlashForgeOp::Cancel,
            ChannelOpSpec::Upload {
                filename,
                data,
                start_after,
            } => FlashForgeOp::Upload {
                filename: filename.clone(),
                data: data.clone(),
                start_after: *start_after,
            },
            ChannelOpSpec::Control(other) => {
                let err_msg = format!("Unknown operation: {other}");
                let pid = ch.printer_id.clone();
                let silent = ch.silent_error;
                self.channels.remove(&cid);
                self.busy_printers.remove(&pid);
                if !silent {
                    self.show_toast(host, &err_msg, true, 3500);
                }
                self.sync_controls(host);
                return;
            }
        };
        ch.session = Some(FlashForgeSession::new(op));
        self.pump_channel(host, cid);
    }

    fn pump_channel(&mut self, host: &mut impl FrontendHost, cid: u16) {
        enum PumpOutcome {
            Proceed(DriverAction),
            DeferMs(i32),
        }

        let mut send_count = 0usize;
        loop {
            let now = host.now_ms();
            let outcome = {
                let Some(ch) = self.channels.get_mut(&cid) else {
                    return;
                };
                let Some(session) = ch.session.as_mut() else {
                    return;
                };
                if session.is_raw_upload_streaming() {
                    // Cap in-flight upload bytes to 48 KB so direct WebRTC cannot overflow ESP32-C6 heap;
                    // gprint ACKs progress directly every 16 KB (and broadcasts every 1%).
                    let window = UPLOAD_INFLIGHT_MIN_BYTES;
                    let inflight = ch.ws_bytes_sent.saturating_sub(ch.proxy_bytes_sent);
                    let fallback_elapsed = !ch.saw_proxy_progress
                        && now - ch.last_ws_send_ms >= UPLOAD_PROXY_PROGRESS_FALLBACK_MS;
                    if inflight >= window && !fallback_elapsed {
                        // Progress ACKs resume the pump immediately. Keep one
                        // fallback across all channels so each ACK cannot start
                        // another repeating timer while the window is full.
                        if !self.upload_retry_pending {
                            self.upload_retry_pending = true;
                            host.set_timeout(TAG_UPLOAD_WINDOW_RETRY, 250);
                        }
                        return;
                    } else {
                        PumpOutcome::Proceed(session.poll())
                    }
                } else if session.is_awaiting_raw_m29() {
                    // Hold ~M29 until the bridge flushes the final data chunk so smoltcp cannot coalesce them.
                    let proxy_caught_up = ch.proxy_bytes_sent >= ch.ws_bytes_sent
                        || (!ch.saw_proxy_progress
                            && now - ch.last_ws_send_ms >= UPLOAD_PROXY_PROGRESS_FALLBACK_MS);
                    if !proxy_caught_up {
                        PumpOutcome::DeferMs(200)
                    } else {
                        match ch.m29_not_before_ms {
                            None => {
                                ch.m29_not_before_ms = Some(now + UPLOAD_M29_SETTLE_MS);
                                PumpOutcome::DeferMs(UPLOAD_M29_SETTLE_MS as i32)
                            }
                            Some(deadline) if now < deadline => {
                                let rem = ((deadline - now).ceil() as i32)
                                    .clamp(20, UPLOAD_M29_SETTLE_MS as i32);
                                PumpOutcome::DeferMs(rem)
                            }
                            Some(_) => PumpOutcome::Proceed(session.poll()),
                        }
                    }
                } else {
                    PumpOutcome::Proceed(session.poll())
                }
            };

            let action = match outcome {
                PumpOutcome::Proceed(act) => act,
                PumpOutcome::DeferMs(delay_ms) => {
                    host.set_timeout(TAG_PUMP_UPLOAD, delay_ms);
                    return;
                }
            };

            match action {
                DriverAction::SendBytes { bytes, .. } => {
                    let mut frame = Vec::with_capacity(2 + bytes.len());
                    frame.extend_from_slice(&cid.to_be_bytes());
                    frame.extend_from_slice(&bytes);
                    if !host.ws_send_binary(&frame) {
                        self.close_channel(host, cid, Some("Proxy WebSocket disconnected"));
                        return;
                    }
                    if let Some(ch) = self.channels.get_mut(&cid) {
                        ch.ws_bytes_sent = ch.ws_bytes_sent.saturating_add(bytes.len() as u64);
                        ch.last_ws_send_ms = now;
                        ch.last_activity_ms = now;
                    }
                    send_count += 1;
                    if host.ws_buffered_amount() > WS_BACKPRESSURE_BYTES || send_count >= 2 {
                        host.set_timeout(TAG_PUMP_UPLOAD, 0);
                        return;
                    }
                }
                DriverAction::NeedInput => return,
                DriverAction::Progress { .. } => {}
                DriverAction::Status { status } => {
                    if let Some(ch) = self.channels.get(&cid) {
                        let pid = ch.printer_id.clone();
                        self.report_printer_status(host, &pid, &status);
                    }
                }
                DriverAction::Info { info } => {
                    if let Some(ch) = self.channels.get(&cid) {
                        let model = if info.machine_type.is_empty() {
                            "Connected"
                        } else {
                            &info.machine_type
                        };
                        let name = ch.printer_name.clone();
                        self.show_toast(host, &format!("{name}: {model}"), false, 3500);
                    }
                }
                DriverAction::Files { files } => {
                    if let Some(ch) = self.channels.get(&cid) {
                        let name = ch.printer_name.clone();
                        self.show_toast(
                            host,
                            &format!("{name}: {} files on storage", files.len()),
                            false,
                            3500,
                        );
                    }
                }
                DriverAction::Done { message, .. } => {
                    let Some(ch) = self.channels.remove(&cid) else {
                        return;
                    };
                    self.busy_printers.remove(&ch.printer_id);
                    self.send_ws_json(host, &WsClientMsg::CloseChannel { channel_id: cid });
                    self.sync_controls(host);

                    if ch.op_kind == "upload_last_package" {
                        let toast = if message.is_empty() {
                            "Upload complete".to_string()
                        } else {
                            message
                        };
                        self.show_toast(host, &toast, false, 3500);
                        if ch.start_after {
                            host.set_timeout(TAG_POST_UPLOAD_POLL, 3000);
                        }
                    } else if ch.op_kind != "fetch_status" {
                        let toast = if message.is_empty() {
                            format!("{} sent", ch.op_label)
                        } else {
                            message
                        };
                        self.show_toast(host, &toast, false, 3500);
                        self.start_control_op(host, "fetch_status", "Poll Status", true);
                    }
                    return;
                }
                DriverAction::Error { message } => {
                    self.close_channel(host, cid, Some(&message));
                    return;
                }
            }
        }
    }

    fn close_channel(&mut self, host: &mut impl FrontendHost, cid: u16, err_msg: Option<&str>) {
        if let Some(ch) = self.channels.remove(&cid) {
            self.busy_printers.remove(&ch.printer_id);
            self.send_ws_json(host, &WsClientMsg::CloseChannel { channel_id: cid });
            if let Some(msg) = err_msg {
                let detail = format_channel_error_detail(msg, Some(&ch));
                if !ch.silent_error {
                    self.report_error_to_proxy(host, &ch.printer_id, &detail);
                    self.show_toast(host, &format!("{} failed: {detail}", ch.op_label), true, 8000);
                }
            }
            self.sync_controls(host);
        }
    }

    fn report_printer_status(
        &mut self,
        host: &mut impl FrontendHost,
        printer_id: &str,
        status: &PrinterStatus,
    ) {
        self.send_ws_json(
            host,
            &WsClientMsg::ReportStatus {
                printer_id,
                machine_status: &status.machine_status,
                current_file: &status.current_file,
                nozzle_temp: status.nozzle_temp,
                nozzle_target: status.nozzle_target,
                nozzle_temp_t1: status.nozzle_temp_t1,
                nozzle_target_t1: status.nozzle_target_t1,
                bed_temp: status.bed_temp,
                bed_target: status.bed_target,
                progress_bytes: status.progress_bytes,
                total_bytes: status.total_bytes,
                error: None,
            },
        );
    }

    fn report_error_to_proxy(&mut self, host: &mut impl FrontendHost, printer_id: &str, err: &str) {
        self.send_ws_json(
            host,
            &WsClientMsg::ReportStatus {
                printer_id,
                machine_status: "",
                current_file: "",
                nozzle_temp: 0,
                nozzle_target: 0,
                nozzle_temp_t1: 0,
                nozzle_target_t1: 0,
                bed_temp: 0,
                bed_target: 0,
                progress_bytes: 0,
                total_bytes: 0,
                error: Some(err),
            },
        );
    }

    fn alloc_channel_id(&mut self) -> Option<u16> {
        for _ in 0..65535 {
            let cid = self.next_channel_id;
            self.next_channel_id = if self.next_channel_id == u16::MAX {
                1
            } else {
                self.next_channel_id + 1
            };
            if !self.channels.contains_key(&cid) {
                return Some(cid);
            }
        }
        None
    }

    fn send_ws_json<T: Serialize>(&self, host: &mut impl FrontendHost, msg: &T) -> bool {
        if !self.ws_connected {
            return false;
        }
        let Ok(json) = serde_json::to_string(msg) else {
            return false;
        };
        host.ws_send_text(&json)
    }

    fn populate_materials_dropdown(&mut self, host: &mut impl FrontendHost) {
        let mut html = String::new();
        for p in MaterialPreset::builtins() {
            let _ = write!(
                html,
                "<option value=\"{}\">{}</option>",
                escape_html(p.id),
                escape_html(p.display_name)
            );
        }
        html.push_str("<option value=\"custom\">Custom</option>");
        host.dom_set_html("set-material", &html);
        host.dom_set_value("set-material", "petg");
        self.apply_material_preset(host, "petg");
    }

    fn effective_preset_fan(&self, preset: &MaterialPreset) -> u32 {
        let binary_fan = self.active_profile.as_ref().is_some_and(|p| p.binary_fan);
        preset.effective_fan_percent(binary_fan)
    }

    fn preset_temperatures(&self, preset: &MaterialPreset) -> (i32, i32) {
        self.active_profile.as_ref().map_or((preset.hotend_temp, preset.bed_temp), |p| {
            (preset.hotend_temp.min(p.max_hotend_temp), preset.bed_temp.min(p.max_bed_temp))
        })
    }

    /// Returns the active material's drool level in `[0.0, 1.0]` for MicroPython tools.
    pub fn drool_level(&self) -> f64 {
        self.settings_overrides
            .as_ref()
            .and_then(|m| m.get("drool_level"))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(self.selected_drool_level)
            .clamp(0.0, 1.0)
    }

    fn apply_material_preset(&mut self, host: &mut impl FrontendHost, id: &str) {
        let Some(preset) = MaterialPreset::find(id) else {
            return;
        };
        let (hotend, bed) = self.preset_temperatures(preset);
        host.dom_set_value("set-hotend-temp", &hotend.to_string());
        host.dom_set_value("set-hotend-temp-t1", &hotend.to_string());
        host.dom_set_value("set-bed-temp", &bed.to_string());
        host.dom_set_value("set-print-speed", &preset.print_speed.to_string());
        host.dom_set_value(
            "set-first-layer-speed",
            &preset.first_layer_speed.to_string(),
        );
        host.dom_set_value("set-travel-speed", &preset.travel_speed.to_string());
        host.dom_set_value("set-fan-speed", &self.effective_preset_fan(preset).to_string());
        host.dom_set_value("set-z-hop", &preset.z_hop.to_string());
        host.dom_set_value("set-coast-distance", &format!("{:.1}", preset.recommended_coast_mm()));
        let default_retract = self
            .active_profile
            .as_ref()
            .map_or(0.8, |p| p.default_retract_length);
        self.selected_retract_length = preset.effective_retract_length(default_retract);
        host.dom_set_value(
            "set-retract-length",
            &format!("{:.1}", self.selected_retract_length),
        );
        host.dom_set_value("set-retract-speed", "45");
        host.dom_set_value(
            "set-flow",
            &format!("{:.0}", preset.flow_multiplier * 100.0),
        );
        self.selected_outer_perimeter_speed = preset.outer_perimeter_speed;
        self.selected_exhaust_fan_speed = preset.exhaust_fan_speed;
        self.selected_drool_level = preset.drool_level;
    }

    fn select_settings_tab(&self, host: &mut impl FrontendHost, active_tab: &str) {
        const TABS: [&str; 6] = ["basic", "speed", "supports", "tools", "pose", "plugins"];
        for tab in TABS {
            let is_active = tab == active_tab;
            host.dom_toggle_class(&format!("tab-btn-{tab}"), "active", is_active);
            host.dom_toggle_class(&format!("tab-pane-{tab}"), "hidden", !is_active);
        }
    }

    fn sync_material_dropdown(&self, host: &mut impl FrontendHost) {
        let cur_id = host.dom_get_value("set-material");
        let Some(preset) = MaterialPreset::find(&cur_id) else {
            return;
        };
        let hotend = parse_f64(&host.dom_get_value("set-hotend-temp"), -1.0).round() as i32;
        let bed = parse_f64(&host.dom_get_value("set-bed-temp"), -1.0).round() as i32;
        let print_speed = parse_f64(&host.dom_get_value("set-print-speed"), -1.0);
        let first_speed = parse_f64(&host.dom_get_value("set-first-layer-speed"), -1.0);
        let travel_speed = parse_f64(&host.dom_get_value("set-travel-speed"), -1.0);
        let fan = parse_f64(&host.dom_get_value("set-fan-speed"), -1.0).round() as i32;
        let z_hop = parse_f64(&host.dom_get_value("set-z-hop"), -1.0);
        let flow_pct = parse_f64(
            &host.dom_get_value("set-flow"),
            preset.flow_multiplier * 100.0,
        );
        let retract = parse_f64(
            &host.dom_get_value("set-retract-length"),
            self.selected_retract_length,
        );
        let default_retract = self
            .active_profile
            .as_ref()
            .map_or(0.8, |p| p.default_retract_length);
        let expected_retract = preset.effective_retract_length(default_retract);

        let matches = (hotend, bed) == self.preset_temperatures(preset)
            && (print_speed - preset.print_speed).abs() < 1.0e-3
            && (first_speed - preset.first_layer_speed).abs() < 1.0e-3
            && (travel_speed - preset.travel_speed).abs() < 1.0e-3
            && fan == self.effective_preset_fan(preset) as i32
            && (z_hop - preset.z_hop).abs() < 1.0e-3
            && ((flow_pct / 100.0) - preset.flow_multiplier).abs() < 1.0e-3
            && (retract - expected_retract).abs() < 1.0e-3;
        if !matches {
            host.dom_set_value("set-material", "custom");
        }
    }

    fn populate_models_dropdown(&mut self, host: &mut impl FrontendHost) {
        let mut html = String::new();
        for m in &self.models {
            let _ = write!(
                html,
                "<option value=\"{}\" title=\"{}\">{} — {}{}</option>",
                escape_html(&m.model_id),
                escape_html(&m.description),
                escape_html(&m.manufacturer),
                escape_html(&m.display_name),
                if m.description.contains("preview only") { " (preview only)" } else { "" }
            );
        }
        host.dom_set_html("add-model", &html);
        host.dom_set_html("standalone-model", &html);

        let default = self
            .models
            .iter()
            .find(|m| m.model_id == "flashforge-adventurer-3-lite")
            .or_else(|| self.models.first());
        if let Some(m) = default {
            self.standalone_model_id = m.model_id.clone();
            host.dom_set_value("add-model", &m.model_id);
            host.dom_set_value("add-port", &m.default_port.to_string());
            host.dom_set_value("standalone-model", &m.model_id);
        }
    }

    fn sync_active_profile_from_model(&mut self, host: &mut impl FrontendHost, model_id: &str) {
        let target_model = self
            .models
            .iter()
            .find(|m| m.model_id == model_id)
            .map(|m| m.model_id.as_str())
            .or_else(|| self.models.first().map(|m| m.model_id.as_str()))
            .unwrap_or("reprap-generic")
            .to_string();
        let key = format!("standalone|{target_model}");
        self.apply_active_profile(host, &key, &target_model, "local", "", "", 0);
    }

    fn sync_active_profile_from_printer(
        &mut self,
        host: &mut impl FrontendHost,
        printer: Option<&PrinterEntryView>,
    ) {
        let key = match printer {
            Some(p) => format!("{}|{}|{}|{}|{}", p.id, p.model, p.driver_id, p.host, p.port),
            None => "default".into(),
        };
        let target_model = printer
            .and_then(|p| {
                self.models
                    .iter()
                    .find(|m| m.model_id == p.model)
                    .map(|m| m.model_id.as_str())
                    .or_else(|| {
                        self.models
                            .iter()
                            .find(|m| m.driver_id == p.driver_id)
                            .map(|m| m.model_id.as_str())
                    })
            })
            .or_else(|| {
                self.models
                    .iter()
                    .find(|m| m.model_id == "flashforge-adventurer-3-lite")
                    .map(|m| m.model_id.as_str())
            })
            .or_else(|| self.models.first().map(|m| m.model_id.as_str()))
            .unwrap_or("reprap-generic")
            .to_string();

        let req_id = printer.map(|p| p.id.as_str()).unwrap_or("local");
        let req_name = printer.map(|p| p.name.as_str()).unwrap_or("");
        let req_host = printer.map(|p| p.host.as_str()).unwrap_or("");
        let req_port = printer.map(|p| p.port).unwrap_or(0);
        self.apply_active_profile(host, &key, &target_model, req_id, req_name, req_host, req_port);
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_active_profile(
        &mut self,
        host: &mut impl FrontendHost,
        key: &str,
        target_model: &str,
        req_id: &str,
        req_name: &str,
        req_host: &str,
        req_port: u16,
    ) {
        if key == self.active_profile_key && self.active_profile.is_some() {
            return;
        }

        match self
            .runtime
            .registry
            .create_profile(target_model, req_id, req_name, req_host, req_port)
        {
            Ok(profile) => {
                self.active_profile_key = key.to_string();
                let center = profile.uses_center_origin();
                let origin_label = if center { "Center" } else { "Corner" };
                host.dom_set_text(
                    "hud-bed",
                    &format!(
                        "Bed: {} × {} × {} mm · {origin_label}",
                        profile.bed_width, profile.bed_depth, profile.bed_height
                    ),
                );
                if !self.proxy_enabled {
                    host.dom_set_text(
                        "standalone-printer-meta",
                        &format!(
                            "Format: {} · {} × {} × {} mm · {} · No proxy connected",
                            profile.file_extension(),
                            profile.bed_width,
                            profile.bed_depth,
                            profile.bed_height,
                            origin_label
                        ),
                    );
                }
                self.viewport.set_bed(
                    host,
                    profile.bed_width,
                    profile.bed_depth,
                    profile.bed_height,
                    center,
                );
                host.dom_toggle_class("dual-extruder-panel", "hidden", profile.extruder_count <= 1);
                self.active_profile = Some(profile);

                let cur_mat = host.dom_get_value("set-material");
                if !cur_mat.is_empty() && cur_mat != "custom" {
                    self.apply_material_preset(host, &cur_mat);
                }

                if self.mesh_loaded {
                    self.apply_mesh_transform(host);
                }
            }
            Err(err) => {
                self.show_toast(host, &format!("Profile error: {err}"), true, 3500);
            }
        }
    }

    fn render_printers(&self, host: &mut impl FrontendHost) {
        if self.printers.is_empty() {
            host.dom_set_html(
                "printer-list",
                "<div class=\"empty-state\">No printers registered. Click <strong>+ Add</strong> to register one.</div>",
            );
            return;
        }

        let mut html = String::new();
        for p in &self.printers {
            let selected = if self.selected_printer_id.as_deref() == Some(&p.id) {
                " selected"
            } else {
                ""
            };
            let endpoint = if !p.host.is_empty() && p.port > 0 {
                format!("{}:{}", p.host, p.port)
            } else {
                "local / no TCP".into()
            };
            let temps = if p.nozzle_temp_t1 > 0 || p.nozzle_target_t1 > 0 {
                format!(
                    "R: {}/{}°C · L: {}/{}°C · Bed: {}/{}°C",
                    p.nozzle_temp,
                    p.nozzle_target,
                    p.nozzle_temp_t1,
                    p.nozzle_target_t1,
                    p.bed_temp,
                    p.bed_target
                )
            } else {
                format!(
                    "Nozzle: {}/{}°C · Bed: {}/{}°C",
                    p.nozzle_temp, p.nozzle_target, p.bed_temp, p.bed_target
                )
            };

            let (badge_class, badge_text, body_html) = match &p.phase {
                PrinterPhaseView::Uploading {
                    percent,
                    bytes_sent,
                    total_bytes,
                    filename,
                } => {
                    let fname = if filename.is_empty() {
                        if p.active_file.is_empty() {
                            "job"
                        } else {
                            &p.active_file
                        }
                    } else {
                        filename
                    };
                    (
                        "badge-uploading",
                        format!("UPLOADING {percent}%"),
                        format!(
                            "<div class=\"progress-track\"><div class=\"progress-fill uploading\" style=\"width:{percent}%\"></div></div>\
                             <div class=\"printer-detail\"><span>{}</span><span>{} / {}</span></div>",
                            escape_html(fname),
                            format_bytes(*bytes_sent),
                            format_bytes(*total_bytes),
                        ),
                    )
                }
                PrinterPhaseView::Printing {
                    percent, filename, ..
                } => {
                    let fname = if filename.is_empty() {
                        if p.active_file.is_empty() {
                            "printing"
                        } else {
                            &p.active_file
                        }
                    } else {
                        filename
                    };
                    (
                        "badge-printing",
                        format!("PRINTING {percent}%"),
                        format!(
                            "<div class=\"progress-track\"><div class=\"progress-fill printing\" style=\"width:{percent}%\"></div></div>\
                             <div class=\"printer-detail\"><span>{}</span><span>{temps}</span></div>",
                            escape_html(fname),
                        ),
                    )
                }
                PrinterPhaseView::DoneNeedsClear { filename } => {
                    let fname = if filename.is_empty() {
                        if p.active_file.is_empty() {
                            "print"
                        } else {
                            &p.active_file
                        }
                    } else {
                        filename
                    };
                    (
                        "badge-done",
                        "DONE — CLEAR BED".into(),
                        format!(
                            "<div class=\"printer-detail\"><span>Finished: {}</span><span>{temps}</span></div>\
                             <button class=\"btn btn-clear-bed\" type=\"button\" data-action=\"clear-bed\" data-id=\"{}\">Clear Bed</button>",
                            escape_html(fname),
                            escape_html(&p.id),
                        ),
                    )
                }
                PrinterPhaseView::Error { message } => {
                    let msg = if message.is_empty() {
                        "Printer error"
                    } else {
                        message
                    };
                    (
                        "badge-error",
                        "ERROR".into(),
                        format!(
                            "<div class=\"printer-error-msg\">{}</div>\
                             <button class=\"btn btn-clear-err\" type=\"button\" data-action=\"clear-error\" data-id=\"{}\">Clear Error</button>",
                            escape_html(msg),
                            escape_html(&p.id),
                        ),
                    )
                }
                PrinterPhaseView::Ready => {
                    let body = if p.nozzle_temp > 0
                        || p.nozzle_temp_t1 > 0
                        || p.bed_temp > 0
                        || p.nozzle_target > 0
                        || p.nozzle_target_t1 > 0
                        || p.bed_target > 0
                    {
                        format!("<div class=\"printer-detail\"><span>{temps}</span></div>")
                    } else {
                        String::new()
                    };
                    ("badge-ready", "READY".into(), body)
                }
            };

            let _ = write!(
                html,
                "<div class=\"printer-card{selected}\" data-printer-id=\"{}\">\
                 <div class=\"printer-card-top\">\
                 <div><div class=\"printer-name\">{}</div>\
                 <div class=\"printer-meta\">{} · {}</div></div>\
                 <span class=\"status-badge {badge_class}\">{badge_text}</span>\
                 </div>{body_html}</div>",
                escape_html(&p.id),
                escape_html(&p.name),
                escape_html(&p.model),
                escape_html(&endpoint),
            );
        }
        host.dom_set_html("printer-list", &html);
    }

    fn sync_controls(&self, host: &mut impl FrontendHost) {
        let printer = self.selected_printer();
        let has_net_ff = printer.as_ref().is_some_and(|p| {
            p.driver_id == "flashforge" && !p.host.is_empty() && p.port > 0
        });
        let is_busy = printer.as_ref().is_some_and(|p| {
            self.channels
                .values()
                .any(|ch| ch.printer_id == p.id && !ch.silent_error)
        });
        let blocked_phase = printer.as_ref().is_some_and(|p| {
            !matches!(p.phase, PrinterPhaseView::Ready)
        });

        host.dom_set_disabled("btn-demo-cube", self.slicing);
        host.dom_set_disabled("btn-calib-test", self.slicing);
        host.dom_set_disabled("btn-extruder-test", self.slicing);
        host.dom_set_disabled("btn-retract-test", self.slicing);
        host.dom_set_disabled("btn-tilt-45", !self.mesh_loaded || self.slicing);
        host.dom_set_disabled("btn-reset-pose", !self.mesh_loaded || self.slicing);
        host.dom_set_disabled("btn-slice", !self.mesh_loaded || self.slicing);
        host.dom_set_disabled("btn-download", self.sliced_layers == 0 || self.slicing);

        let can_upload = self.proxy_enabled
            && self.sliced_layers > 0
            && !self.slicing
            && self.ws_connected
            && has_net_ff
            && !is_busy
            && !blocked_phase;
        host.dom_set_disabled("btn-upload-print", !can_upload);
        host.dom_set_disabled("btn-upload-only", !can_upload);

        let can_control = self.proxy_enabled && self.ws_connected && has_net_ff && !is_busy;
        host.dom_set_disabled("btn-poll-status", !can_control);
        host.dom_set_disabled("btn-pause", !can_control);
        host.dom_set_disabled("btn-resume", !can_control);
        host.dom_set_disabled("btn-cancel-print", !can_control);
        host.dom_set_disabled(
            "btn-remove-printer",
            !self.ws_connected || printer.is_none() || is_busy,
        );
    }

    fn selected_printer(&self) -> Option<PrinterEntryView> {
        let id = self.selected_printer_id.as_ref()?;
        self.printers.iter().find(|p| &p.id == id).cloned()
    }

    fn mesh_load_opts(&self, name: &str, size: f64) -> MeshLoadOpts {
        let (bed_width, bed_depth, center_origin) = match &self.active_profile {
            Some(p) => (p.bed_width, p.bed_depth, p.uses_center_origin()),
            None => (150.0, 150.0, false),
        };
        MeshLoadOpts {
            name: name.to_string(),
            size,
            bed_width,
            bed_depth,
            center_origin,
        }
    }

    fn read_slice_settings(&self, host: &mut impl FrontendHost) -> SliceSettings {
        let layer_height = parse_f64(&host.dom_get_value("set-layer-height"), 0.2).max(0.05);
        let first_layer_height = parse_f64(&host.dom_get_value("set-first-layer"), 0.2).max(0.05);
        let perimeters = (parse_f64(&host.dom_get_value("set-perimeters"), 2.0).round() as i64)
            .max(1) as u32;
        let solid_layers = (parse_f64(&host.dom_get_value("set-solid-layers"), 3.0).round() as i64)
            .clamp(0, 20) as usize;
        let infill_percent = (parse_f64(&host.dom_get_value("set-infill"), 20.0).round() as i64)
            .clamp(0, 100) as u32;
        let print_speed = parse_f64(&host.dom_get_value("set-print-speed"), 35.0).max(5.0);
        let first_layer_speed =
            parse_f64(&host.dom_get_value("set-first-layer-speed"), 5.0).max(1.0);
        let travel_speed = parse_f64(&host.dom_get_value("set-travel-speed"), 120.0).max(10.0);
        let fan_speed_percent = (parse_f64(&host.dom_get_value("set-fan-speed"), 0.0).round()
            as i64)
            .clamp(0, 100) as u32;
        let adhesion_type = AdhesionType::from_str_lossy(&host.dom_get_value("set-adhesion"));
        let z_hop = parse_f64(&host.dom_get_value("set-z-hop"), 0.0).clamp(0.0, 5.0);
        let support_type = SupportType::from_str_lossy(&host.dom_get_value("set-support-type"));
        let support_placement =
            SupportPlacement::from_str_lossy(&host.dom_get_value("set-support-placement"));
        let support_overhang_angle =
            parse_f64(&host.dom_get_value("set-support-angle"), 45.0).clamp(5.0, 85.0);
        let support_max_span =
            parse_f64(&host.dom_get_value("set-support-span"), 5.5).clamp(1.5, 50.0);
        let retract_length = parse_f64(
            &host.dom_get_value("set-retract-length"),
            self.selected_retract_length,
        )
        .clamp(0.0, 10.0);
        let retract_speed = parse_f64(&host.dom_get_value("set-retract-speed"), 45.0).clamp(5.0, 100.0);
        let flow_multiplier =
            (parse_f64(&host.dom_get_value("set-flow"), 100.0) / 100.0).clamp(0.2, 3.0);
        let cmyk_mix = if host.dom_get_checked("set-cmyk-enable") {
            let c = parse_f64(&host.dom_get_value("set-cmyk-c"), 0.0).clamp(0.0, 100.0) / 100.0;
            let m = parse_f64(&host.dom_get_value("set-cmyk-m"), 0.0).clamp(0.0, 100.0) / 100.0;
            let y = parse_f64(&host.dom_get_value("set-cmyk-y"), 0.0).clamp(0.0, 100.0) / 100.0;
            let k = parse_f64(&host.dom_get_value("set-cmyk-k"), 0.0).clamp(0.0, 100.0) / 100.0;
            let sum = c + m + y + k;
            (sum > 1.0e-6).then_some([c / sum, m / sum, y / sum, k / sum])
        } else {
            None
        };
        let is_dual = self
            .active_profile
            .as_ref()
            .is_some_and(|p| p.extruder_count > 1);
        let (model_tool, support_tool, swap_at_layer, tool_change_retract, tool_standby_temp_drop) =
            if is_dual {
                let mt = host
                    .dom_get_value("set-model-tool")
                    .trim()
                    .parse::<u8>()
                    .unwrap_or(0)
                    .min(7);
                let st_raw = host.dom_get_value("set-support-tool");
                let st = st_raw.trim().parse::<u8>().ok().filter(|&t| t < 8);
                let swap_n = (parse_f64(&host.dom_get_value("set-swap-layer"), 0.0).round() as i64)
                    .clamp(0, 5000) as usize;
                let swap = (swap_n > 0).then_some(swap_n);
                let tr = parse_f64(&host.dom_get_value("set-tool-retract"), 6.0).clamp(0.0, 20.0);
                let drop = (parse_f64(&host.dom_get_value("set-standby-drop"), 50.0).round() as i64)
                    .clamp(0, 100) as i32;
                (mt, st, swap, tr, drop)
            } else {
                (0, None, None, 6.0, 0)
            };

        let mut base = SliceSettings {
            layer_height,
            first_layer_height,
            perimeters,
            infill_percent,
            bottom_solid_layers: solid_layers,
            top_solid_layers: solid_layers,
            print_speed,
            outer_perimeter_speed: self.selected_outer_perimeter_speed.clamp(1.0, print_speed),
            first_layer_speed,
            travel_speed,
            min_layer_time_sec: 8.0,
            fan_speed_percent,
            fan_disable_layers: 4,
            exhaust_fan_speed: self.selected_exhaust_fan_speed,
            extrusion_width: self.active_profile.as_ref().map_or(0.42, |p| p.nozzle_diameter * 1.05),
            flow_multiplier,
            retract_length,
            retract_speed,
            retract_pause_ms: 0,
            retract_resume_dwell_ms: 0,
            retract_min_travel: 1.5,
            retract_min_extrusion: 0.25,
            coast_distance: parse_f64(&host.dom_get_value("set-coast-distance"), 1.0).clamp(0.0, 25.0),
            bridge_flow: parse_f64(&host.dom_get_value("set-bridge-flow"), 85.0).clamp(50.0, 120.0) / 100.0,
            bridge_flow_lead_in: parse_f64(&host.dom_get_value("set-bridge-lead-in"), 2.0).clamp(0.0, 20.0),
            z_hop,
            combing: self.combing_pref,
            drool_level: self.selected_drool_level,
            fuzzy_skin: self.fuzzy_skin_pref,
            fuzzy_skin_thickness: parse_f64(&host.dom_get_value("set-fuzzy-thickness"), 0.2)
                .clamp(0.0, 2.0),
            fuzzy_skin_point_dist: parse_f64(&host.dom_get_value("set-fuzzy-point-dist"), 0.2)
                .clamp(0.1, 10.0),
            fuzzy_skin_inside: self.fuzzy_skin_inside_pref,
            pause_layers: SliceSettings::parse_pause_layers(&host.dom_get_value("set-pause-layers")),
            cmyk_mix,
            purge_line: true,
            adhesion_type,
            skirt_loops: 2,
            skirt_distance: 3.0,
            brim_width: 5.0,
            raft_layers: 3,
            raft_margin: 5.0,
            raft_air_gap: 0.10,
            min_bed_contact_area: 64.0,
            support_type,
            support_placement,
            support_overhang_angle,
            support_max_span,
            support_density: 15,
            support_z_gap: layer_height,
            model_tool,
            support_tool,
            swap_at_layer,
            prime_tower: false,
            prime_and_wipe: false,
            prime_tower_size: 15.0,
            tool_change_retract,
            tool_standby_temp_drop,
        };
        if let Some(overrides) = &self.settings_overrides {
            if let Ok(serde_json::Value::Object(mut obj)) = serde_json::to_value(&base) {
                for (k, v) in overrides {
                    obj.insert(k.clone(), v.clone());
                }
                if let Ok(merged) = serde_json::from_value::<SliceSettings>(serde_json::Value::Object(obj)) {
                    if merged.validate() {
                        base = merged;
                    }
                }
            }
        }
        base
    }

    fn build_packaging_profile(&self, host: &mut impl FrontendHost) -> PrinterProfile {
        let mut base = self.active_profile.clone().unwrap_or_else(|| {
            self.runtime
                .registry
                .create_profile("flashforge-adventurer-3-lite", "local", "", "", 0)
                .unwrap_or_default()
        });
        if let Ok(hotend) = host.dom_get_value("set-hotend-temp").trim().parse::<f64>() {
            if hotend.is_finite() {
                base.hotend_temp = (hotend.round() as i32).clamp(0, base.max_hotend_temp.max(0));
            }
        }
        if base.extruder_count > 1 {
            if let Ok(hotend1) = host.dom_get_value("set-hotend-temp-t1").trim().parse::<f64>() {
                if hotend1.is_finite() {
                    base.second_hotend_temp =
                        (hotend1.round() as i32).clamp(0, base.max_hotend_temp.max(0));
                }
            }
        }
        if let Ok(bed) = host.dom_get_value("set-bed-temp").trim().parse::<f64>() {
            if bed.is_finite() {
                base.bed_temp = (bed.round() as i32).clamp(0, base.max_bed_temp.max(0));
            }
        }
        base
    }

    fn show_toast(
        &mut self,
        host: &mut impl FrontendHost,
        message: &str,
        is_error: bool,
        duration_ms: i32,
    ) {
        host.dom_set_text("toast-bar", message);
        host.dom_toggle_class("toast-bar", "toast-error", is_error);
        host.dom_toggle_class("toast-bar", "hidden", false);
        if duration_ms > 0 {
            self.toast_deadline_ms = host.now_ms() + f64::from(duration_ms);
            host.set_timeout(TAG_TOAST_HIDE, duration_ms);
        } else {
            self.toast_deadline_ms = f64::INFINITY;
        }
    }
}

fn format_channel_error_detail(base: &str, ch: Option<&ActiveChannel>) -> String {
    let Some(ch) = ch else {
        return base.to_string();
    };
    let Some(session) = ch.session.as_ref() else {
        return base.to_string();
    };
    let phase = session.phase_label();
    if let Some((sent, total)) = session.upload_progress() {
        if ch.saw_proxy_progress {
            format!(
                "{base} [during {phase}, {sent}/{total} bytes, proxy {}/{} bytes]",
                ch.proxy_bytes_sent, ch.ws_bytes_sent
            )
        } else {
            format!("{base} [during {phase}, {sent}/{total} bytes]")
        }
    } else {
        format!("{base} [during {phase}]")
    }
}

fn parse_f64(raw: &str, default: f64) -> f64 {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn format_duration(total_sec: u32) -> String {
    let h = total_sec / 3600;
    let m = (total_sec % 3600) / 60;
    let s = total_sec % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn format_with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().enumerate() {
        if idx > 0 && (s.len() - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "printer".into()
    } else {
        out
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::host::MockHost;

    #[test]
    fn demo_cube_live_slice_and_download_flow() {
        let mut host = MockHost::default();
        host.values.insert("set-layer-height".into(), "0.5".into());
        host.values.insert("set-first-layer".into(), "0.5".into());
        host.values.insert("set-support-type".into(), "tree".into());

        let mut app = FrontendApp::new();
        app.init(&mut host);
        assert_eq!(host.texts.get("wasm-status").map(String::as_str), Some("WASM: Ready"));
        assert!(host.htmls.get("add-model").unwrap().contains("flashforge-adventurer-3-lite"));
        assert_eq!(host.values.get("set-material").map(String::as_str), Some("petg"));
        assert_eq!(host.values.get("set-hotend-temp").map(String::as_str), Some("240"));
        assert_eq!(host.values.get("set-bed-temp").map(String::as_str), Some("80"));
        assert_eq!(host.values.get("set-print-speed").map(String::as_str), Some("35"));
        assert_eq!(host.values.get("set-travel-speed").map(String::as_str), Some("120"));
        assert_eq!(host.values.get("set-fan-speed").map(String::as_str), Some("0"));
        assert_eq!(host.values.get("set-first-layer-speed").map(String::as_str), Some("5"));
        assert_eq!(host.values.get("set-z-hop").map(String::as_str), Some("0"));
        assert_eq!(host.values.get("set-flow").map(String::as_str), Some("100"));

        app.on_click(&mut host, "btn-demo-cube");
        assert!(app.mesh_loaded);
        assert_eq!(host.disabled.get("btn-slice"), Some(&false));

        app.on_click(&mut host, "btn-slice");
        assert!(app.slicing);
        assert!(app.viewport.show_mesh);
        assert!(app.viewport.ghost_mesh);
        assert!(host
            .classes
            .get("btn-slice")
            .unwrap()
            .contains(&"btn-slicing".to_string()));

        // Drive live slicing across multiple frames by advancing MockHost time past 10ms per frame.
        let mut frames = 0;
        while app.slicing {
            host.now += 15.0;
            app.on_frame(&mut host);
            let last_render = host.render_calls.last().unwrap();
            assert!(last_render.show_mesh);
            assert!(last_render.ghost_mesh);
            frames += 1;
            assert!(frames < 100);
        }
        assert!(!app.viewport.ghost_mesh);
        assert!(frames >= 1);
        assert_eq!(app.sliced_layers, 40);
        assert_eq!(host.texts.get("hud-layers").map(String::as_str), Some("Layers: 40"));
        assert_eq!(host.disabled.get("btn-download"), Some(&false));
        assert_eq!(host.values.get("layer-slider").map(String::as_str), Some("40"));

        // Verify packaged .gx G-code includes 3-row purge line, 5.0 mm Bowden retraction, standalone Z-hop,
        // M652 exhaust off, first-layer F300, layer 1 speed ramp (F900/F1800), skirt on layer 0, M107, and no M106.
        assert!(app.runtime.layers[0]
            .toolpaths
            .iter()
            .any(|tp| tp.kind == crate::MoveKind::Skirt));
        let (_, pkg_bytes) = app.runtime.last_package.as_ref().unwrap();
        let gx_text = String::from_utf8_lossy(pkg_bytes);
        assert!(gx_text.contains(";PURGE_LINE"));
        assert!(gx_text.contains("\nM652\n"));
        assert!(!gx_text.contains("M651"));
        // FlashPrint/Orca-style M82 extrusion: 5.0 mm retract at F2700 (45 mm/s), M203 E60, M204 S50, G92 E0 resets, F before E, and no negative E.
        assert!(gx_text.contains("M203 X150 Y150 Z20 E60"));
        assert!(gx_text.contains("M204 S50"));
        let body = gx_text.split(";PURGE_LINE").nth(1).unwrap();
        let retract_line = body
            .lines()
            .find(|l| l.starts_with("G1 E") && !l.contains('X') && !l.contains('Y'))
            .unwrap();
        assert!(retract_line.contains("F2700"), "Expected F2700 retract, got {retract_line}");
        assert!(!body.contains("G4 "));
        assert!(!gx_text.contains("E-"));
        assert!(body.matches("G92 E0").count() >= 39);
        assert!(body.contains("F900 E"));
        assert!(!gx_text.contains("G1 Z0.850 F1200"));
        for line in gx_text.lines().filter(|l| l.starts_with("G1 ") && l.contains(" Z")) {
            assert!(!line.contains(" X") && !line.contains(" Y"), "Z-hop must stay standalone: {line}");
        }
        let l0 = gx_text.split(";LAYER:0").nth(1).unwrap().split(";LAYER:1").next().unwrap();
        assert!(l0.contains("\nM107\n"));
        assert!(l0.contains("F300"));
        assert!(!l0.contains("F4800"));
        assert!(!l0.contains("F7200"));
        let l1 = gx_text.split(";LAYER:1").nth(1).unwrap().split(";LAYER:2").next().unwrap();
        assert!(l1.contains("F900"));
        assert!(!l1.contains("F4800"));
        assert!(!gx_text.contains("\nM106"));

        // Scrub to layer 10 and toggle travel preview.
        host.values.insert("layer-slider".into(), "10".into());
        app.on_input(&mut host, "layer-slider");
        assert_eq!(host.texts.get("layer-label").map(String::as_str), Some("10 / 40"));

        host.checked.insert("chk-show-travel".into(), true);
        app.on_input(&mut host, "chk-show-travel");

        // Download packaged job.
        app.on_click(&mut host, "btn-download");
        assert_eq!(host.downloads.len(), 1);
        assert!(host.downloads[0].0.ends_with(".gx"));
        assert_eq!(&host.downloads[0].1[..12], b"xgcode 1.0\n\0");

        // Verify Raft + BuildPlateOnly support settings round-trip cleanly.
        host.values.insert("set-adhesion".into(), "raft".into());
        host.values
            .insert("set-support-placement".into(), "buildplate_only".into());
        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }
        assert_eq!(app.sliced_layers, 43);
        assert!(app.runtime.layers[0]
            .toolpaths
            .iter()
            .any(|tp| tp.kind == crate::MoveKind::Skirt));
        assert_eq!(app.runtime.layers[3].index, 3);
        assert!((app.runtime.layers[3].z - 2.1).abs() < 1.0e-6);
        assert!(app.runtime.layers[3]
            .toolpaths
            .iter()
            .any(|tp| tp.kind == crate::MoveKind::SolidInfill));

        // Exercise 45 deg X+Y tilt, manual X/Y placement, auto-flooring, and reset pose.
        app.on_click(&mut host, "btn-tilt-45");
        assert_eq!(host.values.get("set-rot-x").map(String::as_str), Some("45"));
        assert_eq!(host.values.get("set-rot-y").map(String::as_str), Some("45"));
        let tilted_bounds = app.runtime.mesh.as_ref().unwrap().bounds();
        assert!(tilted_bounds.min.z.abs() < 1.0e-6);
        assert!(tilted_bounds.size().z > 25.0);

        host.values.insert("set-pos-x".into(), "10".into());
        host.values.insert("set-pos-y".into(), "-6".into());
        app.on_input(&mut host, "set-pos-x");
        let moved_bounds = app.runtime.mesh.as_ref().unwrap().bounds();
        assert!((moved_bounds.center().x - 10.0).abs() < 1.0e-6);
        assert!((moved_bounds.center().y - (-6.0)).abs() < 1.0e-6);
        assert!(moved_bounds.min.z.abs() < 1.0e-6);

        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }
        assert!(app.sliced_layers > 55);
        assert!((app.runtime.layers[3].z - 2.1).abs() < 1.0e-6);

        app.on_click(&mut host, "btn-reset-pose");
        assert_eq!(host.values.get("set-rot-x").map(String::as_str), Some("0"));
        assert_eq!(host.values.get("set-pos-x").map(String::as_str), Some("0"));
        let reset_bounds = app.runtime.mesh.as_ref().unwrap().bounds();
        assert!((reset_bounds.size().z - 20.0).abs() < 1.0e-6);

        // Exercise 4-layer hardware Calibration Test button flow.
        app.on_click(&mut host, "btn-calib-test");
        assert_eq!(app.sliced_layers, 4);
        assert_eq!(host.texts.get("hud-layers").map(String::as_str), Some("Layers: 4"));
        assert_eq!(host.disabled.get("btn-download"), Some(&false));
        let (calib_name, calib_bytes) = app.runtime.last_package.as_ref().unwrap();
        assert!(calib_name.ends_with(".gx"));
        assert_eq!(&calib_bytes[..12], b"xgcode 1.0\n\0");

        // Exercise 6-strip zero-retraction Extruder Test button flow.
        app.on_click(&mut host, "btn-extruder-test");
        assert_eq!(app.sliced_layers, 1);
        assert_eq!(host.texts.get("hud-layers").map(String::as_str), Some("Layers: 1"));
        assert_eq!(host.disabled.get("btn-download"), Some(&false));
        let (diag_name, diag_bytes) = app.runtime.last_package.as_ref().unwrap();
        assert!(diag_name.ends_with(".gx"));
        assert_eq!(&diag_bytes[..12], b"xgcode 1.0\n\0");
        let diag_text = String::from_utf8_lossy(&diag_bytes[14512..]);
        assert!(diag_text.contains("; Strip 1:"));
        assert!(diag_text.contains("; Strip 6:"));
        assert!(!diag_text.contains("E-"));

        // Exercise 5-row Retract & Resume-Dwell Test button (pause/dwell inputs removed from settings UI).
        assert_eq!(app.read_slice_settings(&mut host).retract_pause_ms, 0);
        assert_eq!(app.read_slice_settings(&mut host).retract_resume_dwell_ms, 0);
        app.on_click(&mut host, "btn-retract-test");
        assert_eq!(app.sliced_layers, 1);
        assert_eq!(host.texts.get("hud-layers").map(String::as_str), Some("Layers: 1"));
        assert_eq!(host.disabled.get("btn-download"), Some(&false));
        let (ret_name, ret_bytes) = app.runtime.last_package.as_ref().unwrap();
        assert!(ret_name.ends_with(".gx"));
        assert_eq!(&ret_bytes[..12], b"xgcode 1.0\n\0");
        let ret_text = String::from_utf8_lossy(&ret_bytes[14512..]);
        assert_eq!(i16::from_le_bytes([ret_bytes[50], ret_bytes[51]]), 100);
        assert!(ret_text.contains("M140 S100 T0"));
        assert!(ret_text.contains("Nozzle: 0.40 mm"));
        assert!(ret_text.contains("100% flow"));
        assert!(ret_text.contains("G4 P250"));
        assert!(ret_text.contains("G4 P500"));
        assert!(ret_text.contains("G4 P1000"));
        assert!(ret_text.contains("G4 P1500"));
        assert!(ret_text.contains("G1 E5.0000 F2700"));
        assert!(ret_text.contains("F1500 E"));
        assert!(ret_text.contains("F7200"));
        assert!(!ret_text.contains("E-"));
    }

    #[test]
    fn material_preset_switching_and_custom_fallback() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);

        assert_eq!(host.values.get("set-flow").map(String::as_str), Some("100"));

        host.values.insert("set-material".into(), "tpu".into());
        app.on_input(&mut host, "set-material");
        assert_eq!(host.values.get("set-hotend-temp").map(String::as_str), Some("225"));
        assert_eq!(host.values.get("set-bed-temp").map(String::as_str), Some("50"));
        assert_eq!(host.values.get("set-print-speed").map(String::as_str), Some("22"));
        assert_eq!(host.values.get("set-travel-speed").map(String::as_str), Some("70"));
        assert_eq!(host.values.get("set-fan-speed").map(String::as_str), Some("0"));
        assert_eq!(host.values.get("set-flow").map(String::as_str), Some("100"));
        assert!((app.selected_retract_length - 2.5).abs() < 1.0e-9);
        assert_eq!(host.values.get("set-retract-length").map(String::as_str), Some("2.5"));

        host.values.insert("set-material".into(), "pla".into());
        app.on_input(&mut host, "set-material");
        assert_eq!(host.values.get("set-hotend-temp").map(String::as_str), Some("205"));
        assert_eq!(host.values.get("set-bed-temp").map(String::as_str), Some("60"));
        assert_eq!(host.values.get("set-print-speed").map(String::as_str), Some("45"));
        assert_eq!(host.values.get("set-travel-speed").map(String::as_str), Some("120"));
        assert_eq!(host.values.get("set-fan-speed").map(String::as_str), Some("100"));

        host.values.insert("set-material".into(), "abs".into());
        app.on_input(&mut host, "set-material");
        assert_eq!(host.values.get("set-hotend-temp").map(String::as_str), Some("240"));
        assert_eq!(host.values.get("set-bed-temp").map(String::as_str), Some("100"));
        assert_eq!(host.values.get("set-fan-speed").map(String::as_str), Some("0"));

        // Manual edit switches material dropdown to Custom.
        host.values.insert("set-fan-speed".into(), "20".into());
        app.on_input(&mut host, "set-fan-speed");
        assert_eq!(host.values.get("set-material").map(String::as_str), Some("custom"));
    }

    #[test]
    fn ws_printer_snapshot_and_upload_session_pump() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        assert_eq!(host.texts.get("ws-status").map(String::as_str), Some("Proxy: Connected"));

        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "ff1",
                "name": "Lab Adv3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.1.50",
                "port": 8899,
                "phase": { "state": "ready" },
                "nozzle_temp": 25,
                "nozzle_target": 0,
                "bed_temp": 24,
                "bed_target": 0,
                "active_file": ""
            }]
        }"#;
        app.on_ws_text(&mut host, snap);
        assert!(host.htmls.get("printer-list").unwrap().contains("Lab Adv3"));

        // Load & slice a fast cube so Upload & Print becomes enabled.
        host.values.insert("set-layer-height".into(), "2.0".into());
        host.values.insert("set-first-layer".into(), "2.0".into());
        app.on_click(&mut host, "btn-demo-cube");
        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }
        assert_eq!(host.disabled.get("btn-upload-print"), Some(&false));

        // Click Upload & Print -> sends open_channel.
        host.ws_sent_text.clear();
        app.on_click(&mut host, "btn-upload-print");
        assert_eq!(host.ws_sent_text.len(), 1);
        assert!(host.ws_sent_text[0].contains("\"type\":\"open_channel\""));

        // Proxy confirms channel 1 opened -> FlashForgeSession starts sending M601.
        app.on_ws_text(&mut host, r#"{"type":"channel_opened","channel_id":1}"#);
        assert_eq!(host.ws_sent_binary.len(), 1);
        assert_eq!(&host.ws_sent_binary[0][..2], &[0, 1]);
        assert!(String::from_utf8_lossy(&host.ws_sent_binary[0][2..]).contains("~M601"));

        // Feed V2.1 M601 reply -> session emits ~M28.
        let mut reply = vec![0u8, 1];
        reply.extend_from_slice(b"Control Success V2.1.\nok\n");
        app.on_ws_binary(&mut host, &reply);
        assert_eq!(host.ws_sent_binary.len(), 2);
        assert!(String::from_utf8_lossy(&host.ws_sent_binary[1][2..]).contains("~M28"));
    }

    #[test]
    fn solid_layers_ui_input_updates_slice_settings() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        assert_eq!(app.read_slice_settings(&mut host).bottom_solid_layers, 3);
        assert_eq!(app.read_slice_settings(&mut host).top_solid_layers, 3);

        host.values.insert("set-solid-layers".into(), "5".into());
        let updated = app.read_slice_settings(&mut host);
        assert_eq!(updated.bottom_solid_layers, 5);
        assert_eq!(updated.top_solid_layers, 5);
    }

    #[test]
    fn dual_extruder_panel_toggles_with_dreamer_and_reads_dual_settings() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);

        let is_panel_hidden = |h: &MockHost| {
            h.classes
                .get("dual-extruder-panel")
                .is_some_and(|c| c.iter().any(|cls| cls == "hidden"))
        };
        assert!(is_panel_hidden(&host));

        app.on_ws_open(&mut host);
        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [
                {
                    "id": "drm1",
                    "name": "Lab Dreamer",
                    "model": "flashforge-dreamer",
                    "driver_id": "flashforge",
                    "host": "192.168.1.60",
                    "port": 8899,
                    "phase": { "state": "ready" },
                    "nozzle_temp": 205,
                    "nozzle_target": 205,
                    "nozzle_temp_t1": 195,
                    "nozzle_target_t1": 195,
                    "bed_temp": 60,
                    "bed_target": 60,
                    "active_file": ""
                },
                {
                    "id": "adv1",
                    "name": "Lab Adv3",
                    "model": "flashforge-adventurer-3-lite",
                    "driver_id": "flashforge",
                    "host": "192.168.1.50",
                    "port": 8899,
                    "phase": { "state": "ready" }
                }
            ]
        }"#;
        app.on_ws_text(&mut host, snap);
        assert!(!is_panel_hidden(&host));
        assert!(host.htmls.get("printer-list").unwrap().contains("R: 205/205°C · L: 195/195°C"));

        host.values.insert("set-model-tool".into(), "0".into());
        host.values.insert("set-support-tool".into(), "1".into());
        host.values.insert("set-hotend-temp-t1".into(), "205".into());
        host.values.insert("set-swap-layer".into(), "12".into());
        host.values.insert("set-standby-drop".into(), "25".into());
        let s = app.read_slice_settings(&mut host);
        assert_eq!(s.model_tool, 0);
        assert_eq!(s.support_tool, Some(1));
        assert_eq!(s.swap_at_layer, Some(12));
        assert_eq!(s.tool_standby_temp_drop, 25);
        assert_eq!(app.build_packaging_profile(&mut host).second_hotend_temp, 205);

        app.on_printer_action(&mut host, "select", "adv1");
        assert!(is_panel_hidden(&host));
        let single = app.read_slice_settings(&mut host);
        assert_eq!(single.model_tool, 0);
        assert_eq!(single.support_tool, None);
        assert_eq!(single.swap_at_layer, None);
    }

    #[test]
    fn standalone_mode_selects_printer_without_proxy_and_downloads_job() {
        let mut host = MockHost::standalone();
        let mut app = FrontendApp::new();
        app.init(&mut host);

        assert_eq!(host.ws_connects, 0);
        assert_eq!(host.texts.get("printers-sub-hint").map(String::as_str), Some("(Download Only)"));
        assert_eq!(host.disabled.get("btn-upload-print"), Some(&true));
        assert_eq!(host.disabled.get("btn-upload-only"), Some(&true));
        assert!(host
            .classes
            .get("btn-upload-print")
            .is_some_and(|c| c.iter().any(|cls| cls == "hidden")));
        assert!(!host
            .classes
            .get("standalone-printer-wrap")
            .is_some_and(|c| c.iter().any(|cls| cls == "hidden")));

        // Default model downloads .gx without needing a WebSocket proxy.
        app.on_click(&mut host, "btn-demo-cube");
        app.on_click(&mut host, "btn-slice");
        for i in 1..200 {
            if !app.slicing {
                break;
            }
            host.now = f64::from(i) * 16.0;
            app.on_frame(&mut host);
        }
        assert!(!app.slicing);
        assert_eq!(host.disabled.get("btn-download"), Some(&false));
        assert_eq!(host.disabled.get("btn-upload-print"), Some(&true));

        app.on_click(&mut host, "btn-download");
        assert_eq!(host.downloads.len(), 1);
        assert!(host.downloads[0].0.ends_with(".gx"));

        // Selecting a Dreamer enables the dual-extruder panel and updates bed dimensions.
        host.values.insert("standalone-model".into(), "flashforge-dreamer".into());
        app.on_input(&mut host, "standalone-model");
        assert!(host.texts.get("hud-bed").unwrap().contains("230 × 150 × 140"));
        assert!(!host
            .classes
            .get("dual-extruder-panel")
            .is_some_and(|c| c.iter().any(|cls| cls == "hidden")));

        // Switching to a RepRap model re-centers the mesh and downloads .gcode after slicing.
        host.values.insert("standalone-model".into(), "reprap-generic".into());
        app.on_input(&mut host, "standalone-model");
        app.on_click(&mut host, "btn-slice");
        for i in 1..200 {
            if !app.slicing {
                break;
            }
            host.now = f64::from(i) * 16.0;
            app.on_frame(&mut host);
        }
        assert!(!app.slicing);
        app.on_click(&mut host, "btn-download");
        assert_eq!(host.downloads.len(), 2);
        assert!(host.downloads[1].0.ends_with(".gcode"));
    }

    #[test]
    fn mobile_tabs_eight_tools_and_cmyk_mix_update_settings() {
        let mut app = FrontendApp::new();
        let mut host = MockHost::default();
        app.init(&mut host);

        app.on_click(&mut host, "tab-btn-tools");
        assert!(!host
            .classes
            .get("tab-pane-tools")
            .is_some_and(|c| c.iter().any(|cls| cls == "hidden")));
        assert!(host
            .classes
            .get("tab-pane-basic")
            .is_some_and(|c| c.iter().any(|cls| cls == "hidden")));

        host.values.insert("standalone-model".into(), "flashforge-dreamer".into());
        app.on_input(&mut host, "standalone-model");
        host.values.insert("set-model-tool".into(), "7".into());
        host.values.insert("set-support-tool".into(), "5".into());
        host.checked.insert("set-cmyk-enable".into(), true);
        host.values.insert("set-cmyk-color".into(), "#00ffff".into());
        app.on_input(&mut host, "set-cmyk-color");
        host.values.insert("set-pause-layers".into(), "6, 12, 18, 24".into());

        let settings = app.read_slice_settings(&mut host);
        assert_eq!(settings.pause_layers, vec![6, 12, 18, 24]);
        assert_eq!(settings.model_tool, 7);
        assert_eq!(settings.support_tool, Some(5));
        let mix = settings.cmyk_mix.expect("CMYK mix should be populated");
        assert!((mix[0] - 1.0).abs() < 1.0e-6);
        assert!(settings.combing);
        assert!((settings.coast_distance - 4.4).abs() < 1.0e-6);
        assert!((settings.bridge_flow - 0.85).abs() < 1.0e-6);
        assert!((settings.bridge_flow_lead_in - 2.0).abs() < 1.0e-6);
        assert!(!settings.fuzzy_skin);
        assert!((settings.fuzzy_skin_thickness - 0.2).abs() < 1.0e-6);
        assert!((settings.fuzzy_skin_point_dist - 0.2).abs() < 1.0e-6);
        assert!(!settings.fuzzy_skin_inside);
        host.checked.insert("set-fuzzy-inside".into(), true);
        app.on_input(&mut host, "set-fuzzy-inside");
        assert!(app.read_slice_settings(&mut host).fuzzy_skin_inside);

        assert_eq!(app.apply_settings_overrides(r#"{"fuzzy_skin": true, "fuzzy_skin_thickness": 0.45}"#), 0);
        let overridden = app.read_slice_settings(&mut host);
        assert!(overridden.fuzzy_skin);
        assert!((overridden.fuzzy_skin_thickness - 0.45).abs() < 1.0e-6);
        assert_eq!(app.apply_settings_overrides("{}"), 0);
    }

    #[test]
    fn post_commit_channel_closed_completes_cleanly_and_mid_upload_error_reports_detail() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "ff1",
                "name": "Lab Adv3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.1.50",
                "port": 8899,
                "phase": { "state": "ready" },
                "nozzle_temp": 25,
                "nozzle_target": 0,
                "bed_temp": 24,
                "bed_target": 0,
                "active_file": ""
            }]
        }"#;
        app.on_ws_text(&mut host, snap);
        host.values.insert("set-layer-height".into(), "2.0".into());
        host.values.insert("set-first-layer".into(), "2.0".into());
        app.on_click(&mut host, "btn-demo-cube");
        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }

        // Advance upload all the way through M23 -> WaitStartM119, then simulate printer closing TCP early.
        app.on_click(&mut host, "btn-upload-print");
        app.on_ws_text(&mut host, r#"{"type":"channel_opened","channel_id":1}"#);
        let ok = |msg: &[u8]| {
            let mut v = vec![0u8, 1];
            v.extend_from_slice(msg);
            v
        };
        app.on_ws_binary(&mut host, &ok(b"Control Success V2.1.\nok\n")); // M601 -> M28
        app.on_ws_binary(&mut host, &ok(b"ok\n")); // M28 -> start data stream
        while !host
            .ws_sent_binary
            .iter()
            .any(|b| String::from_utf8_lossy(&b[2..]).contains("~M29"))
        {
            host.now += 500.0;
            app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        }
        app.on_ws_binary(&mut host, &ok(b"ok\n")); // M29 -> M23
        app.on_ws_binary(&mut host, &ok(b"ok\n")); // M23 -> M119 (post-commit)

        host.ws_sent_text.clear();
        app.on_ws_text(
            &mut host,
            r#"{"type":"channel_closed","channel_id":1,"reason":"printer closed TCP connection (EOF)"}"#,
        );
        // Must NOT report error to proxy; should toast "Started print ..." cleanly.
        assert!(!host.ws_sent_text.iter().any(|m| m.contains("\"report_status\"") && m.contains("\"error\"")));
        assert!(host.texts.get("toast-bar").is_some_and(|t| t.contains("Started print")));

        // Now verify mid-upload error includes phase and byte progress.
        app.on_click(&mut host, "btn-upload-print");
        app.on_ws_text(&mut host, r#"{"type":"channel_opened","channel_id":2}"#);
        app.on_ws_text(
            &mut host,
            r#"{"type":"channel_error","channel_id":2,"message":"printer TCP write failed (TimedOut) at 0/100 bytes"}"#,
        );
        let reported = host.ws_sent_text.iter().rfind(|m| m.contains("\"report_status\"")).unwrap();
        assert!(reported.contains("M601 login"), "expected phase in error report: {reported}");
        assert!(reported.contains("bytes]"), "expected byte progress in error report: {reported}");
    }

    #[test]
    fn raw_upload_paces_to_proxy_progress_and_delays_m29_until_drained() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "ff1",
                "name": "Lab Adv3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.1.50",
                "port": 8899,
                "phase": { "state": "ready" }
            }]
        }"#;
        app.on_ws_text(&mut host, snap);

        let payload = vec![b'G'; 260_000];
        let total_len = payload.len() as u64;
        app.open_channel_session(
            &mut host,
            &app.printers[0].clone(),
            "upload",
            "Upload",
            false,
            true,
            "big.gx",
            total_len,
            ChannelOpSpec::Upload {
                filename: "big.gx".into(),
                data: payload,
                start_after: true,
            },
        );
        app.on_ws_text(&mut host, r#"{"type":"channel_opened","channel_id":1}"#);
        let ok = |msg: &[u8]| {
            let mut v = vec![0u8, 1];
            v.extend_from_slice(msg);
            v
        };
        app.on_ws_binary(&mut host, &ok(b"Control Success V2.1.\nok\n"));
        app.on_ws_binary(&mut host, &ok(b"ok\n"));

        // Pump without proxy progress: must stop once in-flight >= UPLOAD_INFLIGHT_MIN_BYTES (49,152).
        for _ in 0..20 {
            host.now += 10.0;
            app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        }
        let sent_before_progress = app.channels.get(&1).unwrap().ws_bytes_sent;
        assert!(sent_before_progress >= UPLOAD_INFLIGHT_MIN_BYTES);
        assert!(sent_before_progress < total_len);
        let retries = |host: &MockHost| {
            host.timeouts.iter().filter(|&&(tag, _)| tag == TAG_UPLOAD_WINDOW_RETRY).count()
        };
        assert_eq!(retries(&host), 1);
        assert_eq!(host.timeouts.last().copied(), Some((TAG_UPLOAD_WINDOW_RETRY, 250)));
        app.on_timeout(&mut host, TAG_UPLOAD_WINDOW_RETRY);
        assert_eq!(retries(&host), 2);
        assert_eq!(app.channels[&1].ws_bytes_sent, sent_before_progress);

        // Feeding PrinterStatus Uploading progress must immediately resume sending chunks.
        let status_mid = format!(
            r#"{{"type":"printer_status","printer":{{"id":"ff1","name":"Lab Adv3","model":"flashforge-adventurer-3-lite","driver_id":"flashforge","host":"192.168.1.50","port":8899,"phase":{{"state":"uploading","percent":50,"bytes_sent":{sent_before_progress},"total_bytes":{total_len},"filename":"big.gx"}}}}}}"#
        );
        app.on_ws_text(&mut host, &status_mid);
        assert!(app.channels.get(&1).unwrap().ws_bytes_sent > sent_before_progress);

        // Pump the remaining data chunks, keeping proxy progress 1 byte behind total ws_bytes_sent.
        for _ in 0..30 {
            let acked = app.channels.get(&1).unwrap().ws_bytes_sent.saturating_sub(1);
            let status_step = format!(
                r#"{{"type":"printer_status","printer":{{"id":"ff1","name":"Lab Adv3","model":"flashforge-adventurer-3-lite","driver_id":"flashforge","host":"192.168.1.50","port":8899,"phase":{{"state":"uploading","percent":80,"bytes_sent":{acked},"total_bytes":{total_len},"filename":"big.gx"}}}}}}"#
            );
            app.on_ws_text(&mut host, &status_step);
            host.now += 10.0;
            app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        }
        assert!(app.channels.get(&1).unwrap().session.as_ref().unwrap().is_awaiting_raw_m29());
        assert!(!host.ws_sent_binary.iter().any(|b| String::from_utf8_lossy(&b[2..]).contains("~M29")));

        // Mark proxy caught up: must still defer ~M29 by UPLOAD_M29_SETTLE_MS (1500 ms).
        let final_ws_bytes = app.channels.get(&1).unwrap().ws_bytes_sent;
        let status_done = format!(
            r#"{{"type":"printer_status","printer":{{"id":"ff1","name":"Lab Adv3","model":"flashforge-adventurer-3-lite","driver_id":"flashforge","host":"192.168.1.50","port":8899,"phase":{{"state":"uploading","percent":100,"bytes_sent":{final_ws_bytes},"total_bytes":{total_len},"filename":"big.gx"}}}}}}"#
        );
        app.on_ws_text(&mut host, &status_done);
        assert!(!host.ws_sent_binary.iter().any(|b| String::from_utf8_lossy(&b[2..]).contains("~M29")));

        // Before 1500 ms elapses, ~M29 stays held.
        host.now += 750.0;
        app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        assert!(!host.ws_sent_binary.iter().any(|b| String::from_utf8_lossy(&b[2..]).contains("~M29")));

        // Once 1500 ms settle window completes, ~M29\r\n is emitted.
        host.now += 750.0;
        app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        assert!(host.ws_sent_binary.iter().any(|b| &b[2..] == b"~M29\r\n"));
    }

    #[test]
    fn raw_upload_does_not_resend_m29_during_slow_flash_sync() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "ff1",
                "name": "Lab Adv3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.1.50",
                "port": 8899,
                "phase": { "state": "ready" }
            }]
        }"#;
        app.on_ws_text(&mut host, snap);

        let payload = b"G28\n".to_vec();
        let total_len = payload.len() as u64;
        app.open_channel_session(
            &mut host,
            &app.printers[0].clone(),
            "upload",
            "Upload",
            false,
            true,
            "big.gx",
            total_len,
            ChannelOpSpec::Upload {
                filename: "big.gx".into(),
                data: payload,
                start_after: true,
            },
        );
        app.on_ws_text(&mut host, r#"{"type":"channel_opened","channel_id":1}"#);
        let ok = |msg: &[u8]| {
            let mut v = vec![0u8, 1];
            v.extend_from_slice(msg);
            v
        };
        app.on_ws_binary(&mut host, &ok(b"Control Success V2.1.\nok\n"));
        app.on_ws_binary(&mut host, &ok(b"ok\n"));

        // Mark proxy caught up and elapse settle window so ~M29\r\n is emitted once.
        let final_ws_bytes = app.channels.get(&1).unwrap().ws_bytes_sent;
        let status_done = format!(
            r#"{{"type":"printer_status","printer":{{"id":"ff1","name":"Lab Adv3","model":"flashforge-adventurer-3-lite","driver_id":"flashforge","host":"192.168.1.50","port":8899,"phase":{{"state":"uploading","percent":100,"bytes_sent":{final_ws_bytes},"total_bytes":{total_len},"filename":"big.gx"}}}}}}"#
        );
        app.on_ws_text(&mut host, &status_done);
        host.now += UPLOAD_M29_SETTLE_MS;
        app.on_timeout(&mut host, TAG_PUMP_UPLOAD);

        let m29_count = |sent: &[Vec<u8>]| sent.iter().filter(|b| &b[2..] == b"~M29\r\n").count();
        assert_eq!(m29_count(&host.ws_sent_binary), 1);

        // Slow flash sync (> 16 s) must not emit duplicate ~M29\r\n commands that can truncate to Size: 0.
        host.now += 20_000.0;
        app.on_timeout(&mut host, TAG_PUMP_UPLOAD);
        assert_eq!(m29_count(&host.ws_sent_binary), 1);

        // Printer answers M29 -> emits ~M23 0:/user/big.gx\r\n.
        app.on_ws_binary(&mut host, &ok(b"CMD M29 Received.\nok\n"));
        assert!(host.ws_sent_binary.iter().any(|b| &b[2..] == b"~M23 0:/user/big.gx\r\n"));

        // Actual M23 reply advances to ~M119 verify start.
        app.on_ws_binary(&mut host, &ok(b"CMD M23 Received.\nFile opened: big.gx Size: 4 File selected\nok\n"));
        assert!(host.ws_sent_binary.iter().any(|b| &b[2..] == b"~M119\r\n"));
    }

    #[test]
    fn upload_preempts_background_poll_and_bg_poll_expires_stale_channels() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        let snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "adv3",
                "name": "Adventure 3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.4.18",
                "port": 8899,
                "phase": { "state": "ready" }
            }]
        }"#;
        app.on_ws_text(&mut host, snap);

        app.load_demo_cube(&mut host);
        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }

        // Background poll leaves adv3 marked busy while awaiting channel_opened.
        app.on_timeout(&mut host, TAG_BG_POLL);
        assert!(app.busy_printers.contains("adv3"));
        assert_eq!(app.channels.len(), 1);

        // Explicit Upload & Print preempts the silent poll instead of failing with "busy".
        app.on_click(&mut host, "btn-upload-print");
        assert_eq!(app.channels.len(), 1);
        let upload_ch = app.channels.values().next().unwrap();
        assert_eq!(upload_ch.op_kind, "upload_last_package");

        // After CHANNEL_STALE_TIMEOUT_MS with no channel_opened, TAG_BG_POLL clears the stale upload channel.
        host.now += CHANNEL_STALE_TIMEOUT_MS + 10.0;
        app.on_timeout(&mut host, TAG_BG_POLL);
        assert!(!app.channels.contains_key(&2));
        let last_toast = host.texts.get("toast-bar").map(String::as_str).unwrap_or("");
        assert!(last_toast.contains("Timed out waiting for bridge"), "unexpected toast: {last_toast}");
    }

    #[test]
    fn upload_waits_while_printer_is_printing_and_starts_when_ready() {
        let mut host = MockHost::default();
        let mut app = FrontendApp::new();
        app.init(&mut host);
        app.on_ws_open(&mut host);
        let printing_snap = r#"{
            "type": "printers_snapshot",
            "printers": [{
                "id": "adv3",
                "name": "Adventure 3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.4.18",
                "port": 8899,
                "phase": {
                    "state": "printing",
                    "percent": 40,
                    "progress_bytes": 400,
                    "total_bytes": 1000,
                    "filename": "other.gx"
                }
            }]
        }"#;
        app.on_ws_text(&mut host, printing_snap);

        app.load_demo_cube(&mut host);
        app.on_click(&mut host, "btn-slice");
        while app.slicing {
            host.now += 20.0;
            app.on_frame(&mut host);
        }

        host.ws_sent_text.clear();
        app.on_click(&mut host, "btn-upload-print");
        assert!(app.pending_upload.is_some(), "Expected upload to wait while printer is printing");
        assert!(
            !host.ws_sent_text.iter().any(|m| m.contains("open_channel")),
            "Must not open an upload channel while printer is printing: {:?}",
            host.ws_sent_text
        );

        let ready_status = r#"{
            "type": "printer_status",
            "printer": {
                "id": "adv3",
                "name": "Adventure 3",
                "model": "flashforge-adventurer-3-lite",
                "driver_id": "flashforge",
                "host": "192.168.4.18",
                "port": 8899,
                "phase": { "state": "ready" }
            }
        }"#;
        app.on_ws_text(&mut host, ready_status);
        assert!(app.pending_upload.is_none(), "Pending upload should clear once started");
        assert!(
            host.ws_sent_text.iter().any(|m| m.contains("open_channel") && m.contains("upload")),
            "Expected pending upload to start automatically when printer becomes ready: {:?}",
            host.ws_sent_text
        );
    }
}

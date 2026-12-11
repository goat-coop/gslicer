//! Zero-`wasm-bindgen` WebAssembly bridge and pure-Rust browser frontend (`app`, `viewport`, `host`).

pub mod app;
pub mod host;
pub mod viewport;

use std::collections::BTreeMap;
use std::slice;
use std::sync::{Mutex, OnceLock};

use app::FrontendApp;
use gslicer_core::{
    AdhesionType, CalibrationPattern, DriverAction, GCodeEmitter, Mesh, MoveKind, PrinterProfile,
    SliceJob, SliceLayer, SliceSettings, StlParser, ToolpathSegment, Triangle, Vec2, Vec3,
};
use gslicer_drivers::{DriverRegistry, FlashForgeOp, FlashForgeSession};
use host::WasmHost;
use serde::{Deserialize, Serialize};

/// Lockstep ABI version shared with `micropython.wasm` (`goat` module).
pub const GSLICER_ABI_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolpathSegmentDto {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub kind: u8,
    #[serde(default)]
    pub speed_override: Option<f64>,
    #[serde(default)]
    pub tool: u8,
    #[serde(default)]
    pub cmyk_mix: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerHookDto {
    pub index: usize,
    pub z: f64,
    pub height: f64,
    pub toolpaths: Vec<ToolpathSegmentDto>,
}

fn move_kind_to_u8(kind: MoveKind) -> u8 {
    match kind {
        MoveKind::Travel => 0,
        MoveKind::Skirt => 1,
        MoveKind::Perimeter => 2,
        MoveKind::OuterPerimeter => 3,
        MoveKind::Infill => 4,
        MoveKind::SolidInfill => 5,
        MoveKind::Support => 6,
        MoveKind::PrimeTower => 7,
    }
}

fn move_kind_from_u8(code: u8) -> Result<MoveKind, String> {
    match code {
        0 => Ok(MoveKind::Travel),
        1 => Ok(MoveKind::Skirt),
        2 => Ok(MoveKind::Perimeter),
        3 => Ok(MoveKind::OuterPerimeter),
        4 => Ok(MoveKind::Infill),
        5 => Ok(MoveKind::SolidInfill),
        6 => Ok(MoveKind::Support),
        7 => Ok(MoveKind::PrimeTower),
        _ => Err(format!("Invalid MoveKind code {code}")),
    }
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct MeshLoadOpts {
    pub name: String,
    pub size: f64,
    pub bed_width: f64,
    pub bed_depth: f64,
    pub center_origin: bool,
}

impl Default for MeshLoadOpts {
    fn default() -> Self {
        Self {
            name: "model".into(),
            size: 20.0,
            bed_width: 150.0,
            bed_depth: 150.0,
            center_origin: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MeshBoundsSummary {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Debug, Serialize)]
pub struct MeshStats {
    pub name: String,
    pub triangle_count: usize,
    pub bounds: MeshBoundsSummary,
}

#[derive(Debug, Deserialize)]
pub struct CreateProfileRequest {
    pub model_id: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
}

#[derive(Debug, Serialize)]
pub struct SliceBeginResult {
    pub total_layers: usize,
}

#[derive(Debug, Serialize)]
pub struct SliceStepResult {
    pub completed_layers: usize,
    pub total_layers: usize,
    pub finished: bool,
}

#[derive(Debug, Serialize)]
pub struct ToolpathResult {
    pub layer_count: usize,
    pub vertex_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct PackageJobRequest {
    pub profile: PrinterProfile,
    pub settings: SliceSettings,
    #[serde(default)]
    pub filename: String,
}

#[derive(Debug, Serialize)]
pub struct PackageJobResult {
    pub filename: String,
    pub format: String,
    pub byte_length: usize,
    pub layers: usize,
    pub filament_mm: f64,
    pub print_time_sec: u32,
}

#[derive(Debug, Deserialize)]
pub struct SessionCreateRequest {
    pub driver_id: String,
    pub op: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub start_after: bool,
}

/// Stateful runtime backing the WASM linear-memory ABI (also directly testable in Rust).
///
/// ```
/// use gslicer_core::{PrinterProfile, SliceSettings};
/// use gslicer_wasm::{MeshLoadOpts, PackageJobRequest, SessionCreateRequest, WasmRuntime};
///
/// let mut rt = WasmRuntime::new();
/// rt.list_models().unwrap();
/// assert!(std::str::from_utf8(&rt.last_result).unwrap().contains("flashforge"));
/// rt.load_demo_cube(&MeshLoadOpts { size: 15.0, ..Default::default() });
/// let total = rt.slice_begin(&SliceSettings::default()).unwrap();
/// assert!(total > 0);
/// while !rt.slice_step(16).unwrap().finished {}
/// let pkg = rt.package_job(PackageJobRequest {
///     profile: PrinterProfile::default(),
///     settings: SliceSettings::default(),
///     filename: "cube".into(),
/// }).unwrap();
/// assert!(pkg.byte_length > 0);
/// assert!(pkg.filename.ends_with(".gcode"));
/// let handle = rt.session_create(SessionCreateRequest {
///     driver_id: "flashforge".into(),
///     op: "fetch_status".into(),
///     filename: String::new(),
///     start_after: false,
/// }).unwrap();
/// assert!(handle >= 1);
/// ```
pub struct WasmRuntime {
    pub registry: DriverRegistry,
    pub base_mesh: Option<Mesh>,
    pub mesh: Option<Mesh>,
    pub slice_job: Option<SliceJob>,
    pub layers: Vec<SliceLayer>,
    pub last_package: Option<(String, Vec<u8>)>,
    pub sessions: BTreeMap<u32, FlashForgeSession>,
    pub next_session_id: u32,
    pub last_result: Vec<u8>,
    pub last_binary: Vec<u8>,
    pub last_error: Vec<u8>,
}

impl Default for WasmRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmRuntime {
    /// Creates an isolated runtime with built-in drivers.
    pub fn new() -> Self {
        Self {
            registry: DriverRegistry::with_builtin_drivers(),
            base_mesh: None,
            mesh: None,
            slice_job: None,
            layers: Vec::new(),
            last_package: None,
            sessions: BTreeMap::new(),
            next_session_id: 1,
            last_result: Vec::new(),
            last_binary: Vec::new(),
            last_error: Vec::new(),
        }
    }

    pub fn list_models(&mut self) -> Result<(), String> {
        let models = self.registry.supported_models();
        self.set_json_result(&models)
    }

    pub fn create_profile(&mut self, req: CreateProfileRequest) -> Result<PrinterProfile, String> {
        let prof = self
            .registry
            .create_profile(&req.model_id, &req.id, &req.name, &req.host, req.port)
            .map_err(|e| e.to_string())?;
        self.set_json_result(&prof)?;
        Ok(prof)
    }

    pub fn load_stl(&mut self, stl_bytes: &[u8], opts: &MeshLoadOpts) -> Result<MeshStats, String> {
        let mut mesh = StlParser::parse_bytes(stl_bytes, &opts.name).map_err(|e| e.to_string())?;
        mesh.center_on_bed_with_origin(opts.bed_width, opts.bed_depth, opts.center_origin);
        self.base_mesh = Some(mesh.clone());
        self.store_mesh_and_buffers(mesh)
    }

    /// Builds a mesh from tightly packed `f32` triangle coordinates (`9 * N` floats),
    /// centers it on the bed, and prepares WebGL buffers.
    pub fn load_triangles_f32(
        &mut self,
        floats: &[f32],
        opts: &MeshLoadOpts,
    ) -> Result<MeshStats, String> {
        if floats.len() < 9 || floats.len() % 9 != 0 {
            return Err(format!(
                "Expected non-empty multiple of 9 floats, got {}",
                floats.len()
            ));
        }
        let name = if opts.name.trim().is_empty() {
            "script_mesh"
        } else {
            opts.name.trim()
        };
        let mut mesh = Mesh::new(name);
        for chunk in floats.chunks_exact(9) {
            if chunk.iter().any(|v| !v.is_finite()) {
                return Err("Triangle coordinate is non-finite".into());
            }
            mesh.add_triangle(Triangle::new(
                Vec3::new(chunk[0] as f64, chunk[1] as f64, chunk[2] as f64),
                Vec3::new(chunk[3] as f64, chunk[4] as f64, chunk[5] as f64),
                Vec3::new(chunk[6] as f64, chunk[7] as f64, chunk[8] as f64),
            ));
        }
        mesh.center_on_bed_with_origin(opts.bed_width, opts.bed_depth, opts.center_origin);
        self.base_mesh = Some(mesh.clone());
        self.store_mesh_and_buffers(mesh)
    }

    /// Exports one sliced layer's toolpaths as JSON into `last_result` for batch Python hooks.
    pub fn export_layer_json(&mut self, layer_idx: usize) -> Result<String, String> {
        let layer = self
            .layers
            .get(layer_idx)
            .ok_or_else(|| format!("Layer index {layer_idx} out of range"))?;
        let dto = LayerHookDto {
            index: layer.index,
            z: layer.z,
            height: layer.height,
            toolpaths: layer
                .toolpaths
                .iter()
                .map(|tp| ToolpathSegmentDto {
                    x0: tp.start.x,
                    y0: tp.start.y,
                    x1: tp.end.x,
                    y1: tp.end.y,
                    kind: move_kind_to_u8(tp.kind),
                    speed_override: tp.speed_override,
                    tool: tp.tool,
                    cmyk_mix: tp.cmyk_mix,
                })
                .collect(),
        };
        let json = serde_json::to_string(&dto).map_err(|e| e.to_string())?;
        self.last_result = json.as_bytes().to_vec();
        Ok(json)
    }

    /// Replaces one sliced layer's toolpaths from a JSON `LayerHookDto` payload.
    pub fn import_layer_json(&mut self, layer_idx: usize, json: &str) -> Result<usize, String> {
        let dto: LayerHookDto = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut parsed = Vec::with_capacity(dto.toolpaths.len());
        for seg in dto.toolpaths {
            if !seg.x0.is_finite()
                || !seg.y0.is_finite()
                || !seg.x1.is_finite()
                || !seg.y1.is_finite()
            {
                return Err("Toolpath coordinates must be finite".into());
            }
            let kind = move_kind_from_u8(seg.kind)?;
            let mut tp = ToolpathSegment::new(Vec2::new(seg.x0, seg.y0), Vec2::new(seg.x1, seg.y1), kind)
                .with_tool(seg.tool.min(7));
            tp.speed_override = seg.speed_override.filter(|v| v.is_finite() && *v > 0.0);
            if let Some(mix) = seg.cmyk_mix {
                if mix.iter().any(|v| !v.is_finite() || *v < 0.0) {
                    return Err("CMYK mix values must be finite and >= 0".into());
                }
                tp.cmyk_mix = Some(mix);
            }
            parsed.push(tp);
        }
        let layer = self
            .layers
            .get_mut(layer_idx)
            .ok_or_else(|| format!("Layer index {layer_idx} out of range"))?;
        layer.toolpaths = parsed;
        Ok(layer.toolpaths.len())
    }

    pub fn load_demo_cube(&mut self, opts: &MeshLoadOpts) -> MeshStats {
        let size = if opts.size > 0.1 { opts.size } else { 20.0 };
        let mut mesh = StlParser::build_unit_cube(size);
        if !opts.name.trim().is_empty() {
            mesh.name = opts.name.clone();
        }
        mesh.center_on_bed_with_origin(opts.bed_width, opts.bed_depth, opts.center_origin);
        self.base_mesh = Some(mesh.clone());
        self.store_mesh_and_buffers(mesh).unwrap()
    }

    /// Generates and packages a 4-layer universal hardware calibration pattern directly as sliced layers.
    pub fn load_calibration_test(
        &mut self,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Result<PackageJobResult, String> {
        let layers = CalibrationPattern::generate_layers(profile, settings);
        self.base_mesh = None;
        self.mesh = None;
        self.slice_job = None;
        self.layers = layers;
        let mut calib_settings = settings.clone();
        calib_settings.adhesion_type = AdhesionType::None;
        calib_settings.fan_disable_layers = 0;
        calib_settings.fan_speed_percent = 0;
        self.package_job(PackageJobRequest {
            profile: profile.clone(),
            settings: calib_settings,
            filename: "calibration_test".into(),
        })
    }

    /// Generates and packages the 6-strip zero-retraction extruder diagnostic test directly.
    pub fn load_extruder_test(
        &mut self,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Result<PackageJobResult, String> {
        let layers = CalibrationPattern::generate_extruder_diagnostic_layers(profile, settings);
        let gcode = CalibrationPattern::emit_extruder_diagnostic(profile, settings);
        self.package_diagnostic_layers(layers, gcode, profile, settings, "extruder_test", 65)
    }

    /// Generates and packages the 5-row Retraction & Resume-Dwell (`0/100/250/500/1000 ms`) test directly.
    pub fn load_retract_test(
        &mut self,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Result<PackageJobResult, String> {
        let test_profile = CalibrationPattern::retract_dwell_profile(profile);
        let layers = CalibrationPattern::generate_retract_dwell_layers(&test_profile, settings);
        let gcode = CalibrationPattern::emit_retract_dwell_test(&test_profile, settings);
        self.package_diagnostic_layers(
            layers,
            gcode,
            &test_profile,
            settings,
            "retract_dwell_test",
            60,
        )
    }

    fn package_diagnostic_layers(
        &mut self,
        layers: Vec<SliceLayer>,
        gcode: String,
        profile: &PrinterProfile,
        settings: &SliceSettings,
        stem: &str,
        print_time_sec: u32,
    ) -> Result<PackageJobResult, String> {
        self.base_mesh = None;
        self.mesh = None;
        self.slice_job = None;
        self.layers = layers;

        let mut diag_settings = settings.clone();
        diag_settings.adhesion_type = AdhesionType::None;
        diag_settings.fan_disable_layers = 0;
        diag_settings.fan_speed_percent = 0;

        let filament_mm = GCodeEmitter::estimate_filament_mm(&gcode);
        let payload = self
            .registry
            .package_payload(&self.layers, &gcode, profile, &diag_settings, None)
            .map_err(|e| e.to_string())?;
        let filename = if let Some(drv) = self.registry.find_driver_for_profile(profile) {
            drv.sanitize_remote_filename(stem, profile)
        } else {
            format!("{stem}{}", profile.file_extension())
        };
        let byte_length = payload.len();
        self.last_binary = payload.clone();
        self.last_package = Some((filename.clone(), payload));

        let res = PackageJobResult {
            filename,
            format: profile.output_format.clone(),
            byte_length,
            layers: self.layers.len(),
            filament_mm,
            print_time_sec,
        };
        self.set_json_result(&res)?;
        Ok(res)
    }

    /// Rotates the loaded base mesh by `(rot_x_deg, rot_y_deg, rot_z_deg)`, auto-floors `Z min = 0`,
    /// and places it at `(offset_x, offset_y)` relative to the bed center.
    pub fn transform_mesh(
        &mut self,
        rot_x_deg: f64,
        rot_y_deg: f64,
        rot_z_deg: f64,
        offset_x: f64,
        offset_y: f64,
        opts: &MeshLoadOpts,
    ) -> Result<MeshStats, String> {
        let mut mesh = self
            .base_mesh
            .clone()
            .or_else(|| self.mesh.take())
            .ok_or_else(|| "No mesh loaded".to_string())?;
        if rot_x_deg.abs() > 1.0e-6 || rot_y_deg.abs() > 1.0e-6 || rot_z_deg.abs() > 1.0e-6 {
            mesh.rotate_euler_deg(rot_x_deg, rot_y_deg, rot_z_deg);
        }
        mesh.place_on_bed(
            opts.bed_width,
            opts.bed_depth,
            opts.center_origin,
            offset_x,
            offset_y,
        );
        self.store_mesh_and_buffers(mesh)
    }

    pub fn recenter_mesh(&mut self, opts: &MeshLoadOpts) -> Result<MeshStats, String> {
        self.transform_mesh(0.0, 0.0, 0.0, 0.0, 0.0, opts)
    }

    pub fn slice_begin(&mut self, settings: &SliceSettings) -> Result<usize, String> {
        if !settings.validate() {
            return Err("Invalid slice settings".into());
        }
        let mesh = self
            .mesh
            .as_ref()
            .ok_or_else(|| "No mesh loaded".to_string())?;
        self.layers.clear();
        let job = SliceJob::new(mesh, settings);
        let total_layers = job.total_layers();
        self.slice_job = Some(job);
        self.set_json_result(&SliceBeginResult { total_layers })?;
        Ok(total_layers)
    }

    pub fn slice_step(&mut self, max_layers: u32) -> Result<SliceStepResult, String> {
        let job = self
            .slice_job
            .as_mut()
            .ok_or_else(|| "No active slice job".to_string())?;
        let completed_layers = job.step_layers(max_layers as usize);
        let total_layers = job.total_layers();
        let finished = job.is_finished();
        if finished {
            if let Some(done_job) = self.slice_job.take() {
                self.layers = done_job.into_layers();
            }
        }
        let res = SliceStepResult {
            completed_layers,
            total_layers,
            finished,
        };
        self.set_json_result(&res)?;
        Ok(res)
    }

    pub fn get_toolpath(&mut self, max_layer_idx: i32) -> Result<ToolpathResult, String> {
        let end_layer = if max_layer_idx < 0 {
            -1
        } else {
            max_layer_idx.saturating_add(1)
        };
        self.get_toolpath_range(0, end_layer, true)
    }

    pub fn get_toolpath_range(
        &mut self,
        start_layer: usize,
        end_layer: i32,
        include_travel: bool,
    ) -> Result<ToolpathResult, String> {
        let slice_layers = if let Some(job) = &self.slice_job {
            job.layers()
        } else {
            &self.layers
        };
        let end = if end_layer < 0 {
            slice_layers.len()
        } else {
            (end_layer as usize).min(slice_layers.len())
        };
        let start = start_layer.min(end);
        let mut floats = Vec::new();
        for layer in &slice_layers[start..end] {
            layer.append_to_line_buffer_filtered(&mut floats, include_travel);
        }
        let vertex_count = floats.len() / 6;
        self.write_f32_binary(&floats);
        let res = ToolpathResult {
            layer_count: end - start,
            vertex_count,
        };
        self.set_json_result(&res)?;
        Ok(res)
    }

    pub fn package_job(&mut self, req: PackageJobRequest) -> Result<PackageJobResult, String> {
        if self.layers.is_empty() {
            return Err("Slice model before packaging".into());
        }
        let gcode = GCodeEmitter::emit(&self.layers, &req.profile, &req.settings);
        let filament_mm = GCodeEmitter::estimate_filament_mm(&gcode);
        let print_time_sec = GCodeEmitter::estimate_print_time_sec(&self.layers, &req.settings);
        let payload = self
            .registry
            .package_payload(
                &self.layers,
                &gcode,
                &req.profile,
                &req.settings,
                self.mesh.as_ref(),
            )
            .map_err(|e| e.to_string())?;

        let raw_name = if req.filename.trim().is_empty() {
            self.mesh
                .as_ref()
                .map(|m| m.name.as_str())
                .unwrap_or("print")
        } else {
            req.filename.as_str()
        };
        let filename = if let Some(drv) = self.registry.find_driver_for_profile(&req.profile) {
            drv.sanitize_remote_filename(raw_name, &req.profile)
        } else {
            format!("{raw_name}{}", req.profile.file_extension())
        };

        let byte_length = payload.len();
        self.last_binary = payload.clone();
        self.last_package = Some((filename.clone(), payload));

        let res = PackageJobResult {
            filename,
            format: req.profile.output_format.clone(),
            byte_length,
            layers: self.layers.len(),
            filament_mm,
            print_time_sec,
        };
        self.set_json_result(&res)?;
        Ok(res)
    }

    pub fn session_create(&mut self, req: SessionCreateRequest) -> Result<u32, String> {
        if !req.driver_id.eq_ignore_ascii_case("flashforge") {
            return Err(format!("Driver '{}' has no TCP session support", req.driver_id));
        }
        let op = match req.op.as_str() {
            "fetch_info" => FlashForgeOp::FetchInfo,
            "fetch_status" => FlashForgeOp::FetchStatus,
            "list_files" => FlashForgeOp::ListFiles,
            "upload_last_package" => {
                let (pkg_name, data) = self
                    .last_package
                    .clone()
                    .ok_or_else(|| "No packaged job available".to_string())?;
                let filename = if req.filename.trim().is_empty() {
                    pkg_name
                } else {
                    req.filename
                };
                FlashForgeOp::Upload {
                    filename,
                    data,
                    start_after: req.start_after,
                }
            }
            "start_print" => FlashForgeOp::StartPrint {
                filename: req.filename,
            },
            "pause" => FlashForgeOp::Pause,
            "resume" => FlashForgeOp::Resume,
            "cancel" => FlashForgeOp::Cancel,
            other => return Err(format!("Unknown session operation: {other}")),
        };
        let id = self.next_session_id;
        self.next_session_id += 1;
        self.sessions.insert(id, FlashForgeSession::new(op));
        Ok(id)
    }

    pub fn session_feed(&mut self, handle: u32, bytes: &[u8]) -> Result<(), String> {
        let session = self
            .sessions
            .get_mut(&handle)
            .ok_or_else(|| format!("Unknown session handle {handle}"))?;
        session.feed(bytes);
        Ok(())
    }

    pub fn session_poll(&mut self, handle: u32) -> Result<DriverAction, String> {
        let session = self
            .sessions
            .get_mut(&handle)
            .ok_or_else(|| format!("Unknown session handle {handle}"))?;
        let action = session.poll();
        if let DriverAction::SendBytes { ref bytes, .. } = action {
            self.last_binary = bytes.clone();
        } else {
            self.last_binary.clear();
        }
        self.set_json_result(&action)?;
        Ok(action)
    }

    pub fn session_close(&mut self, handle: u32) {
        self.sessions.remove(&handle);
    }

    fn store_mesh_and_buffers(&mut self, mesh: Mesh) -> Result<MeshStats, String> {
        let floats = mesh.to_vertex_normal_buffer();
        self.write_f32_binary(&floats);
        let b = mesh.bounds();
        let stats = MeshStats {
            name: mesh.name.clone(),
            triangle_count: mesh.triangle_count(),
            bounds: MeshBoundsSummary {
                min: [b.min.x, b.min.y, b.min.z],
                max: [b.max.x, b.max.y, b.max.z],
            },
        };
        self.mesh = Some(mesh);
        self.layers.clear();
        self.slice_job = None;
        self.set_json_result(&stats)?;
        Ok(stats)
    }

    fn write_f32_binary(&mut self, floats: &[f32]) {
        self.last_binary.clear();
        self.last_binary.reserve(floats.len() * 4);
        for &v in floats {
            self.last_binary.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn set_json_result<T: Serialize>(&mut self, val: &T) -> Result<(), String> {
        self.last_result = serde_json::to_vec(val).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(feature = "legacy-abi")]
    fn set_error(&mut self, msg: &str) -> i32 {
        self.last_error = msg.as_bytes().to_vec();
        -1
    }
}

#[cfg(feature = "legacy-abi")]
static RUNTIME: OnceLock<Mutex<WasmRuntime>> = OnceLock::new();

#[cfg(feature = "legacy-abi")]
fn runtime() -> &'static Mutex<WasmRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(WasmRuntime::new()))
}

unsafe fn read_bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        slice::from_raw_parts(ptr, len)
    }
}

#[cfg(feature = "legacy-abi")]
fn with_rt<F>(f: F) -> i32
where
    F: FnOnce(&mut WasmRuntime) -> Result<i32, String>,
{
    let mut rt = runtime().lock().unwrap();
    rt.last_error.clear();
    match f(&mut rt) {
        Ok(code) => code,
        Err(msg) => rt.set_error(&msg),
    }
}

#[no_mangle]
pub extern "C" fn gslicer_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        drop(Vec::from_raw_parts(ptr, 0, len));
    }
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_result_ptr() -> *const u8 {
    let rt = runtime().lock().unwrap();
    rt.last_result.as_ptr()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_result_len() -> usize {
    let rt = runtime().lock().unwrap();
    rt.last_result.len()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_binary_ptr() -> *const u8 {
    let rt = runtime().lock().unwrap();
    rt.last_binary.as_ptr()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_binary_len() -> usize {
    let rt = runtime().lock().unwrap();
    rt.last_binary.len()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_error_ptr() -> *const u8 {
    let rt = runtime().lock().unwrap();
    rt.last_error.as_ptr()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_error_len() -> usize {
    let rt = runtime().lock().unwrap();
    rt.last_error.len()
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_list_models() -> i32 {
    with_rt(|rt| {
        rt.list_models()?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_create_profile(req_ptr: *const u8, req_len: usize) -> i32 {
    let bytes = read_bytes(req_ptr, req_len);
    with_rt(|rt| {
        let req: CreateProfileRequest =
            serde_json::from_slice(bytes).map_err(|e| format!("Bad profile request: {e}"))?;
        rt.create_profile(req)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_load_stl(
    stl_ptr: *const u8,
    stl_len: usize,
    opts_ptr: *const u8,
    opts_len: usize,
) -> i32 {
    let stl_bytes = read_bytes(stl_ptr, stl_len);
    let opts_bytes = read_bytes(opts_ptr, opts_len);
    with_rt(|rt| {
        let opts: MeshLoadOpts = if opts_bytes.is_empty() {
            MeshLoadOpts::default()
        } else {
            serde_json::from_slice(opts_bytes).map_err(|e| format!("Bad load options: {e}"))?
        };
        rt.load_stl(stl_bytes, &opts)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_load_demo_cube(opts_ptr: *const u8, opts_len: usize) -> i32 {
    let opts_bytes = read_bytes(opts_ptr, opts_len);
    with_rt(|rt| {
        let opts: MeshLoadOpts = if opts_bytes.is_empty() {
            MeshLoadOpts::default()
        } else {
            serde_json::from_slice(opts_bytes).map_err(|e| format!("Bad cube options: {e}"))?
        };
        rt.load_demo_cube(&opts);
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_recenter_mesh(opts_ptr: *const u8, opts_len: usize) -> i32 {
    let opts_bytes = read_bytes(opts_ptr, opts_len);
    with_rt(|rt| {
        let opts: MeshLoadOpts = if opts_bytes.is_empty() {
            MeshLoadOpts::default()
        } else {
            serde_json::from_slice(opts_bytes).map_err(|e| format!("Bad recenter options: {e}"))?
        };
        rt.recenter_mesh(&opts)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_slice_begin(settings_ptr: *const u8, settings_len: usize) -> i32 {
    let bytes = read_bytes(settings_ptr, settings_len);
    with_rt(|rt| {
        let settings: SliceSettings = if bytes.is_empty() {
            SliceSettings::default()
        } else {
            serde_json::from_slice(bytes).map_err(|e| format!("Bad slice settings: {e}"))?
        };
        rt.slice_begin(&settings)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_slice_step(max_layers: u32) -> i32 {
    with_rt(|rt| {
        rt.slice_step(max_layers)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_get_toolpath(max_layer_idx: i32) -> i32 {
    with_rt(|rt| {
        rt.get_toolpath(max_layer_idx)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_get_toolpath_range(
    start_layer: i32,
    end_layer: i32,
    include_travel: i32,
) -> i32 {
    with_rt(|rt| {
        let start = start_layer.max(0) as usize;
        rt.get_toolpath_range(start, end_layer, include_travel != 0)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_package_job(req_ptr: *const u8, req_len: usize) -> i32 {
    let bytes = read_bytes(req_ptr, req_len);
    with_rt(|rt| {
        let req: PackageJobRequest =
            serde_json::from_slice(bytes).map_err(|e| format!("Bad package request: {e}"))?;
        rt.package_job(req)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_session_create(req_ptr: *const u8, req_len: usize) -> i32 {
    let bytes = read_bytes(req_ptr, req_len);
    with_rt(|rt| {
        let req: SessionCreateRequest =
            serde_json::from_slice(bytes).map_err(|e| format!("Bad session request: {e}"))?;
        let handle = rt.session_create(req)?;
        Ok(handle as i32)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub unsafe extern "C" fn gslicer_session_feed(
    handle: u32,
    data_ptr: *const u8,
    data_len: usize,
) -> i32 {
    let bytes = read_bytes(data_ptr, data_len);
    with_rt(|rt| {
        rt.session_feed(handle, bytes)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_session_poll(handle: u32) -> i32 {
    with_rt(|rt| {
        rt.session_poll(handle)?;
        Ok(0)
    })
}

#[cfg(feature = "legacy-abi")]
#[no_mangle]
pub extern "C" fn gslicer_session_close(handle: u32) {
    let mut rt = runtime().lock().unwrap();
    rt.session_close(handle);
}

static APP: OnceLock<Mutex<FrontendApp>> = OnceLock::new();

fn app() -> &'static Mutex<FrontendApp> {
    APP.get_or_init(|| Mutex::new(FrontendApp::new()))
}

unsafe fn read_utf8<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(read_bytes(ptr, len)).unwrap_or("")
}

#[no_mangle]
pub extern "C" fn gslicer_app_init() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.init(&mut host);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_click(id_ptr: *const u8, id_len: usize) {
    let id = read_utf8(id_ptr, id_len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_click(&mut host, id);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_input(id_ptr: *const u8, id_len: usize) {
    let id = read_utf8(id_ptr, id_len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_input(&mut host, id);
}

#[no_mangle]
pub extern "C" fn gslicer_app_submit_add_printer() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_submit_add_printer(&mut host);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_printer_action(
    act_ptr: *const u8,
    act_len: usize,
    id_ptr: *const u8,
    id_len: usize,
) {
    let act = read_utf8(act_ptr, act_len);
    let id = read_utf8(id_ptr, id_len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_printer_action(&mut host, act, id);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_load_stl(
    name_ptr: *const u8,
    name_len: usize,
    bytes_ptr: *const u8,
    bytes_len: usize,
) {
    let name = read_utf8(name_ptr, name_len);
    let bytes = read_bytes(bytes_ptr, bytes_len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.load_stl(&mut host, name, bytes);
}

#[no_mangle]
pub extern "C" fn gslicer_app_pointer(kind: i32, x: f64, y: f64, button: i32, shift: i32) {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_pointer(&mut host, kind, x, y, button, shift != 0);
}

#[no_mangle]
pub extern "C" fn gslicer_app_resize() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_resize(&mut host);
}

#[no_mangle]
pub extern "C" fn gslicer_app_frame() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_frame(&mut host);
}

#[no_mangle]
pub extern "C" fn gslicer_app_timeout(tag: i32) {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_timeout(&mut host, tag);
}

#[no_mangle]
pub extern "C" fn gslicer_app_ws_open() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_ws_open(&mut host);
}

#[no_mangle]
pub extern "C" fn gslicer_app_ws_close() {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_ws_close(&mut host);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_ws_text(ptr: *const u8, len: usize) {
    let text = read_utf8(ptr, len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_ws_text(&mut host, text);
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_ws_binary(ptr: *const u8, len: usize) {
    let bytes = read_bytes(ptr, len);
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.on_ws_binary(&mut host, bytes);
}

#[no_mangle]
pub extern "C" fn gslicer_abi_version() -> u32 {
    GSLICER_ABI_VERSION
}

#[no_mangle]
pub extern "C" fn gslicer_app_result_ptr() -> *const u8 {
    let app = app().lock().unwrap();
    app.runtime.last_result.as_ptr()
}

#[no_mangle]
pub extern "C" fn gslicer_app_result_len() -> usize {
    let app = app().lock().unwrap();
    app.runtime.last_result.len()
}

#[no_mangle]
pub extern "C" fn gslicer_app_error_ptr() -> *const u8 {
    let app = app().lock().unwrap();
    app.runtime.last_error.as_ptr()
}

#[no_mangle]
pub extern "C" fn gslicer_app_error_len() -> usize {
    let app = app().lock().unwrap();
    app.runtime.last_error.len()
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_load_triangles_f32(
    name_ptr: *const u8,
    name_len: usize,
    floats_ptr: *const f32,
    float_len: usize,
) -> i32 {
    let name = read_utf8(name_ptr, name_len);
    let floats = if floats_ptr.is_null() || float_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(floats_ptr, float_len)
    };
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.load_triangles_f32(&mut host, name, floats)
}

#[no_mangle]
pub extern "C" fn gslicer_app_layer_count() -> usize {
    let app = app().lock().unwrap();
    app.runtime.layers.len()
}

#[no_mangle]
pub extern "C" fn gslicer_app_export_layer_json(layer_idx: usize) -> i32 {
    let mut app = app().lock().unwrap();
    app.runtime.last_error.clear();
    match app.runtime.export_layer_json(layer_idx) {
        Ok(_) => 0,
        Err(msg) => {
            app.runtime.last_error = msg.into_bytes();
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_import_layer_json(
    layer_idx: usize,
    json_ptr: *const u8,
    json_len: usize,
) -> i32 {
    let json = read_utf8(json_ptr, json_len);
    let mut app = app().lock().unwrap();
    app.runtime.last_error.clear();
    match app.runtime.import_layer_json(layer_idx, json) {
        Ok(n) => n as i32,
        Err(msg) => {
            app.runtime.last_error = msg.into_bytes();
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn gslicer_app_repackage() -> i32 {
    let mut app = app().lock().unwrap();
    let mut host = WasmHost;
    app.repackage_sliced_layers(&mut host)
}

#[no_mangle]
pub unsafe extern "C" fn gslicer_app_apply_settings_json(
    json_ptr: *const u8,
    json_len: usize,
) -> i32 {
    let json = read_utf8(json_ptr, json_len);
    let mut app = app().lock().unwrap();
    app.apply_settings_overrides(json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gslicer_drivers::FlashForge;

    #[test]
    fn full_wasm_runtime_lifecycle_and_gx_upload_session() {
        let mut rt = WasmRuntime::new();
        let prof = rt
            .create_profile(CreateProfileRequest {
                model_id: "flashforge-adventurer-3-lite".into(),
                id: "ff1".into(),
                name: "Lab Adv3".into(),
                host: "192.168.1.50".into(),
                port: 8899,
            })
            .unwrap();

        let stats = rt.load_demo_cube(&MeshLoadOpts {
            name: "demo_cube".into(),
            size: 20.0,
            bed_width: prof.bed_width,
            bed_depth: prof.bed_depth,
            center_origin: prof.uses_center_origin(),
        });
        assert_eq!(stats.triangle_count, 12);
        assert_eq!(rt.last_binary.len(), 12 * 18 * 4);

        let mut settings = SliceSettings::default();
        settings.layer_height = 0.5;
        settings.first_layer_height = 0.5;
        assert_eq!(rt.slice_begin(&settings).unwrap(), 40);
        while !rt.slice_step(15).unwrap().finished {}
        let tp = rt.get_toolpath(5).unwrap();
        assert_eq!(tp.layer_count, 6);
        assert!(tp.vertex_count > 0);

        let pkg = rt
            .package_job(PackageJobRequest {
                profile: prof,
                settings,
                filename: "demo_cube".into(),
            })
            .unwrap();
        assert_eq!(pkg.filename, "demo_cube.gx");
        assert!(pkg.byte_length > FlashForge::GX_GCODE_OFFSET);
        assert_eq!(&rt.last_binary[..12], b"xgcode 1.0\n\0");

        let handle = rt
            .session_create(SessionCreateRequest {
                driver_id: "flashforge".into(),
                op: "upload_last_package".into(),
                filename: String::new(),
                start_after: true,
            })
            .unwrap();
        assert!(matches!(rt.session_poll(handle).unwrap(), DriverAction::SendBytes { .. }));
        rt.session_feed(handle, b"Control Success V2.1.\nok\n").unwrap();
        assert!(matches!(rt.session_poll(handle).unwrap(), DriverAction::SendBytes { .. }));
        rt.session_close(handle);
    }

    #[test]
    fn incremental_toolpath_range_and_tree_supports() {
        use gslicer_core::{Mesh, SupportType, Triangle, Vec3};

        let mut mesh = Mesh::new("bridge");
        // Floating overhang shelf at z=6..8 above z=0 base so tree supports are generated.
        mesh.add_triangle(Triangle::new(
            Vec3::new(0.0, 0.0, 6.0),
            Vec3::new(10.0, 10.0, 6.0),
            Vec3::new(10.0, 0.0, 6.0),
        ));
        mesh.add_triangle(Triangle::new(
            Vec3::new(0.0, 0.0, 6.0),
            Vec3::new(0.0, 10.0, 6.0),
            Vec3::new(10.0, 10.0, 6.0),
        ));
        mesh.add_triangle(Triangle::new(
            Vec3::new(0.0, 0.0, 8.0),
            Vec3::new(10.0, 0.0, 8.0),
            Vec3::new(10.0, 10.0, 8.0),
        ));
        mesh.add_triangle(Triangle::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
        ));

        let mut rt = WasmRuntime::new();
        rt.store_mesh_and_buffers(mesh).unwrap();

        let mut settings = SliceSettings::default();
        settings.layer_height = 0.5;
        settings.first_layer_height = 0.5;
        settings.support_type = SupportType::Tree;

        let total = rt.slice_begin(&settings).unwrap();
        assert_eq!(total, 16);

        let step1 = rt.slice_step(4).unwrap();
        assert_eq!(step1.completed_layers, 4);
        assert!(!step1.finished);

        let r_no_travel = rt.get_toolpath_range(0, 4, false).unwrap();
        let r_with_travel = rt.get_toolpath_range(0, 4, true).unwrap();
        assert_eq!(r_no_travel.layer_count, 4);
        assert!(r_no_travel.vertex_count > 0);
        assert!(r_with_travel.vertex_count >= r_no_travel.vertex_count);

        while !rt.slice_step(4).unwrap().finished {}
        let tail = rt.get_toolpath_range(4, -1, false).unwrap();
        assert_eq!(tail.layer_count, 12);
    }

    #[test]
    fn abi_version_triangles_and_layer_json_roundtrip() {
        assert_eq!(gslicer_abi_version(), GSLICER_ABI_VERSION);
        let mut rt = WasmRuntime::new();
        let tris: Vec<f32> = vec![
            0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 0.0,
            0.0, 0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 10.0, 0.0,
            0.0, 0.0, 2.0, 10.0, 10.0, 2.0, 10.0, 0.0, 2.0,
            0.0, 0.0, 2.0, 0.0, 10.0, 2.0, 10.0, 10.0, 2.0,
            0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 0.0, 2.0,
            0.0, 0.0, 0.0, 10.0, 0.0, 2.0, 0.0, 0.0, 2.0,
            10.0, 0.0, 0.0, 10.0, 10.0, 0.0, 10.0, 10.0, 2.0,
            10.0, 0.0, 0.0, 10.0, 10.0, 2.0, 10.0, 0.0, 2.0,
            10.0, 10.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 2.0,
            10.0, 10.0, 0.0, 0.0, 10.0, 2.0, 10.0, 10.0, 2.0,
            0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0,
            0.0, 10.0, 0.0, 0.0, 0.0, 2.0, 0.0, 10.0, 2.0,
        ];
        let stats = rt
            .load_triangles_f32(&tris, &MeshLoadOpts { name: "py_box".into(), ..Default::default() })
            .unwrap();
        assert_eq!(stats.triangle_count, 12);
        let total = rt.slice_begin(&SliceSettings::default()).unwrap();
        assert!(total > 0);
        while !rt.slice_step(16).unwrap().finished {}
        let json = rt.export_layer_json(0).unwrap();
        let mut dto: LayerHookDto = serde_json::from_str(&json).unwrap();
        assert!(!dto.toolpaths.is_empty());
        dto.toolpaths[0].cmyk_mix = Some([0.2, 0.8, 0.0, 0.0]);
        let patched = serde_json::to_string(&dto).unwrap();
        let count = rt.import_layer_json(0, &patched).unwrap();
        assert_eq!(count, dto.toolpaths.len());
        assert_eq!(rt.layers[0].toolpaths[0].cmyk_mix, Some([0.2, 0.8, 0.0, 0.0]));
    }
}

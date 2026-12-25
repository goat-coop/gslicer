//! Printer hardware profiles and slicing parameters.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

/// Coordinate origin convention for a printer build plate.
///
/// ```
/// use gslicer::OriginMode;
/// assert_ne!(OriginMode::Corner, OriginMode::Center);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OriginMode {
    #[default]
    Corner,
    Center,
}

impl OriginMode {
    /// Serializes `OriginMode` to `"corner"` or `"center"`.
    ///
    /// ```
    /// use gslicer::OriginMode;
    /// assert_eq!(OriginMode::Center.as_str(), "center");
    /// assert_eq!(OriginMode::from_str_lossy("CENTER"), OriginMode::Center);
    /// assert_eq!(OriginMode::from_str_lossy("corner"), OriginMode::Corner);
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Corner => "corner",
            Self::Center => "center",
        }
    }

    /// Parses `OriginMode` from a string, defaulting to `Corner`.
    pub fn from_str_lossy(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("center") {
            Self::Center
        } else {
            Self::Corner
        }
    }
}

/// Support structure strategy for overhanging geometry.
///
/// ```
/// use gslicer::SupportType;
/// assert_eq!(SupportType::default(), SupportType::None);
/// assert_eq!(SupportType::Tree.as_str(), "tree");
/// assert_eq!(SupportType::from_str_lossy("NORMAL"), SupportType::Normal);
/// assert_eq!(SupportType::from_str_lossy("tree"), SupportType::Tree);
/// assert_eq!(SupportType::from_str_lossy("unknown"), SupportType::None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SupportType {
    #[default]
    None,
    Normal,
    Tree,
}

impl SupportType {
    /// Serializes `SupportType` to `"none"`, `"normal"`, or `"tree"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Normal => "normal",
            Self::Tree => "tree",
        }
    }

    /// Parses `SupportType` from a string, defaulting to `None`.
    pub fn from_str_lossy(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("normal") {
            Self::Normal
        } else if trimmed.eq_ignore_ascii_case("tree") {
            Self::Tree
        } else {
            Self::None
        }
    }
}

/// Support structure placement filter.
///
/// ```
/// use gslicer::SupportPlacement;
/// assert_eq!(SupportPlacement::default(), SupportPlacement::Everywhere);
/// assert_eq!(SupportPlacement::BuildPlateOnly.as_str(), "buildplate_only");
/// assert_eq!(SupportPlacement::from_str_lossy("buildplate_only"), SupportPlacement::BuildPlateOnly);
/// assert_eq!(SupportPlacement::from_str_lossy("raft"), SupportPlacement::BuildPlateOnly);
/// assert_eq!(SupportPlacement::from_str_lossy("everywhere"), SupportPlacement::Everywhere);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SupportPlacement {
    #[default]
    Everywhere,
    BuildPlateOnly,
}

impl SupportPlacement {
    /// Serializes `SupportPlacement` to `"everywhere"` or `"buildplate_only"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Everywhere => "everywhere",
            Self::BuildPlateOnly => "buildplate_only",
        }
    }

    /// Parses `SupportPlacement` from a string, defaulting to `Everywhere`.
    pub fn from_str_lossy(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("buildplate_only")
            || trimmed.eq_ignore_ascii_case("build_plate_only")
            || trimmed.eq_ignore_ascii_case("buildplate")
            || trimmed.eq_ignore_ascii_case("plate")
            || trimmed.eq_ignore_ascii_case("raft")
        {
            Self::BuildPlateOnly
        } else {
            Self::Everywhere
        }
    }
}

/// First-layer and ooze-shield build-plate adhesion strategy.
///
/// ```
/// use gslicer::AdhesionType;
/// assert_eq!(AdhesionType::default(), AdhesionType::Skirt);
/// assert_eq!(AdhesionType::WipeWall.as_str(), "wipe_wall");
/// assert_eq!(AdhesionType::Brim.as_str(), "brim");
/// assert_eq!(AdhesionType::Raft.as_str(), "raft");
/// assert_eq!(AdhesionType::from_str_lossy("wipe_wall"), AdhesionType::WipeWall);
/// assert_eq!(AdhesionType::from_str_lossy("BRIM"), AdhesionType::Brim);
/// assert_eq!(AdhesionType::from_str_lossy("RAFT"), AdhesionType::Raft);
/// assert_eq!(AdhesionType::from_str_lossy("none"), AdhesionType::None);
/// assert_eq!(AdhesionType::from_str_lossy("unknown"), AdhesionType::Skirt);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AdhesionType {
    None,
    #[default]
    Skirt,
    WipeWall,
    Brim,
    Raft,
}

impl AdhesionType {
    /// Serializes `AdhesionType` to `"none"`, `"skirt"`, `"wipe_wall"`, `"brim"`, or `"raft"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Skirt => "skirt",
            Self::WipeWall => "wipe_wall",
            Self::Brim => "brim",
            Self::Raft => "raft",
        }
    }

    /// Parses `AdhesionType` from a string, defaulting to `Skirt`.
    pub fn from_str_lossy(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("none") {
            Self::None
        } else if trimmed.eq_ignore_ascii_case("wipe_wall")
            || trimmed.eq_ignore_ascii_case("wipe-wall")
            || trimmed.eq_ignore_ascii_case("wipewall")
        {
            Self::WipeWall
        } else if trimmed.eq_ignore_ascii_case("brim") {
            Self::Brim
        } else if trimmed.eq_ignore_ascii_case("raft") {
            Self::Raft
        } else {
            Self::Skirt
        }
    }
}

fn default_extruder_count() -> u8 {
    1
}

/// Printer hardware profile and start/end G-code templates.
///
/// Dialect, output format, and transport identifiers are open strings so
/// drivers can define formats and protocols without modifying core types.
///
/// ```
/// use gslicer::{OriginMode, PrinterProfile};
/// let p = PrinterProfile::default();
/// assert_eq!(p.name, "RepRapFirmware DIY");
/// assert_eq!(p.bed_width, 150.0);
/// assert_eq!(p.origin_mode, OriginMode::Corner);
/// assert_eq!(p.dialect, "reprap");
/// assert_eq!(p.output_format, "gcode");
/// assert_eq!(p.transport, "none");
/// assert!(!p.use_g1_for_travel);
/// assert!(!p.relative_extrusion);
/// assert!(!p.binary_fan);
/// assert!((p.default_retract_length - 0.8).abs() < 1.0e-9);
/// assert_eq!(p.min_extrusion_step, 0.0);
/// assert!(p.validate());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterProfile {
    pub id: String,
    pub name: String,
    pub model: String,
    pub driver_id: String,
    #[serde(default = "default_extruder_count")]
    pub extruder_count: u8,
    pub bed_width: f64,
    pub bed_depth: f64,
    pub bed_height: f64,
    pub origin_mode: OriginMode,
    pub use_g1_for_travel: bool,
    pub relative_extrusion: bool,
    pub binary_fan: bool,
    /// Bed-edge priming is available on machines with a clear rectangular perimeter.
    pub allow_edge_purge: bool,
    pub default_retract_length: f64,
    /// Minimum cumulative extrusion (`mm`) required before emitting an `E` step; sub-step remainders carry across moves.
    pub min_extrusion_step: f64,
    pub dialect: String,
    pub output_format: String,
    pub transport: String,
    pub host: String,
    pub port: u16,
    pub nozzle_diameter: f64,
    pub filament_diameter: f64,
    pub hotend_temp: i32,
    #[serde(default)]
    pub second_hotend_temp: i32,
    pub bed_temp: i32,
    pub max_hotend_temp: i32,
    pub max_bed_temp: i32,
    pub start_gcode: String,
    pub end_gcode: String,
}

impl Default for PrinterProfile {
    fn default() -> Self {
        Self {
            id: "reprap-diy".into(),
            name: "RepRapFirmware DIY".into(),
            model: "reprap-generic".into(),
            driver_id: "reprap".into(),
            extruder_count: 1,
            bed_width: 150.0,
            bed_depth: 150.0,
            bed_height: 150.0,
            origin_mode: OriginMode::Corner,
            use_g1_for_travel: false,
            relative_extrusion: false,
            binary_fan: false,
            allow_edge_purge: true,
            default_retract_length: 0.8,
            min_extrusion_step: 0.0,
            dialect: "reprap".into(),
            output_format: "gcode".into(),
            transport: "none".into(),
            host: String::new(),
            port: 0,
            nozzle_diameter: 0.4,
            filament_diameter: 1.75,
            hotend_temp: 205,
            second_hotend_temp: 0,
            bed_temp: 60,
            max_hotend_temp: 300,
            max_bed_temp: 120,
            start_gcode: "G21 ; mm\nG90 ; absolute positioning\nM82 ; absolute extruder\nG28 ; home all axes\nM140 S{bed_temp}\nM104 S{hotend_temp}\nM190 S{bed_temp}\nM109 S{hotend_temp}\nG92 E0\n".into(),
            end_gcode: "M104 S0\nM140 S0\nG91\nG1 Z5 F600\nG90\nG1 X0 Y{bed_depth} F3000\nM84\n".into(),
        }
    }
}

impl PrinterProfile {
    /// Returns true when all physical dimensions and temperatures are valid.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// assert!(p.validate());
    /// p.bed_width = 0.0;
    /// assert!(!p.validate());
    /// p.bed_width = 150.0;
    /// p.hotend_temp = 350;
    /// assert!(!p.validate());
    /// ```
    pub fn validate(&self) -> bool {
        if self.extruder_count < 1 || self.extruder_count > 8 {
            return false;
        }
        if self.bed_width <= 0.0 || self.bed_depth <= 0.0 || self.bed_height <= 0.0 {
            return false;
        }
        if self.nozzle_diameter <= 0.0 || self.filament_diameter <= 0.0 {
            return false;
        }
        if !self.default_retract_length.is_finite()
            || self.default_retract_length < 0.0
            || !self.min_extrusion_step.is_finite()
            || self.min_extrusion_step < 0.0
        {
            return false;
        }
        if self.max_hotend_temp < 0 || self.max_bed_temp < 0 {
            return false;
        }
        if self.hotend_temp < 0 || self.second_hotend_temp < 0 || self.bed_temp < 0 {
            return false;
        }
        if self.hotend_temp > self.max_hotend_temp
            || self.second_hotend_temp > self.max_hotend_temp
            || self.bed_temp > self.max_bed_temp
        {
            return false;
        }
        true
    }

    /// Returns the target nozzle temperature for `tool` (`T0` uses `hotend_temp`; `T1+` uses `second_hotend_temp` or inherits `hotend_temp`).
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.hotend_temp = 215;
    /// assert_eq!(p.effective_tool_temp(0), 215);
    /// assert_eq!(p.effective_tool_temp(1), 215);
    /// p.second_hotend_temp = 195;
    /// assert_eq!(p.effective_tool_temp(1), 195);
    /// ```
    pub fn effective_tool_temp(&self, tool: u8) -> i32 {
        if tool == 0 {
            self.hotend_temp
        } else if self.second_hotend_temp > 0 {
            self.second_hotend_temp
        } else {
            self.hotend_temp
        }
    }

    /// Returns true when coordinate `(0, 0)` lies at the center of the bed.
    ///
    /// ```
    /// use gslicer::{OriginMode, PrinterProfile};
    /// let mut p = PrinterProfile::default();
    /// assert!(!p.uses_center_origin());
    /// p.origin_mode = OriginMode::Center;
    /// assert!(p.uses_center_origin());
    /// ```
    pub fn uses_center_origin(&self) -> bool {
        self.origin_mode == OriginMode::Center
    }

    /// Returns the preferred output file extension (e.g. `".gcode"` or `".gx"`).
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// assert_eq!(p.file_extension(), ".gcode");
    /// p.output_format = "gx".into();
    /// assert_eq!(p.file_extension(), ".gx");
    /// p.output_format = ".3mf".into();
    /// assert_eq!(p.file_extension(), ".3mf");
    /// ```
    pub fn file_extension(&self) -> String {
        let fmt = self.output_format.trim().to_ascii_lowercase();
        if fmt.is_empty() || fmt == "gcode" {
            ".gcode".into()
        } else if fmt.starts_with('.') {
            fmt
        } else {
            format!(".{fmt}")
        }
    }

    /// Returns true when a network transport, non-empty host, and non-zero port are configured.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// assert!(!p.has_network());
    /// p.transport = "flashforge-tcp".into();
    /// p.host = "192.168.1.50".into();
    /// p.port = 8899;
    /// assert!(p.has_network());
    /// ```
    pub fn has_network(&self) -> bool {
        let tr = self.transport.trim().to_ascii_lowercase();
        !tr.is_empty() && tr != "none" && !self.host.trim().is_empty() && self.port > 0
    }

    /// Formats `start_gcode` by substituting bed and temperature placeholders.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.hotend_temp = 210;
    /// p.bed_temp = 65;
    /// let g = p.format_start_gcode();
    /// assert!(g.contains("M104 S210"));
    /// assert!(g.contains("M140 S65"));
    /// p.start_gcode = "W={bed_width} D={bed_depth}".into();
    /// p.bed_width = 200.5;
    /// p.bed_depth = 180.0;
    /// assert_eq!(p.format_start_gcode(), "W=200.5 D=180.0");
    /// ```
    pub fn format_start_gcode(&self) -> String {
        self.format_start_gcode_with_bounds(0.0, 0.0, 0.0)
    }

    /// Formats `start_gcode` substituting bed, temperature, and bounding-box placeholders.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.start_gcode = "M118 X{bound_x} Y{bound_y} Z{bound_z} T0".into();
    /// assert_eq!(
    ///     p.format_start_gcode_with_bounds(12.5, 25.0, 10.25),
    ///     "M118 X12.50 Y25.00 Z10.25 T0"
    /// );
    /// ```
    pub fn format_start_gcode_with_bounds(
        &self,
        bound_x: f64,
        bound_y: f64,
        bound_z: f64,
    ) -> String {
        self.format_start_gcode_with_bounds_and_exhaust(bound_x, bound_y, bound_z, 0)
    }

    /// Formats `start_gcode` substituting bed, temperature, bounding-box, and exhaust fan placeholders.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.start_gcode = "{exhaust_fan_gcode}".into();
    /// assert_eq!(p.format_start_gcode_with_bounds_and_exhaust(1.0, 2.0, 3.0, 0), "M652");
    /// assert_eq!(p.format_start_gcode_with_bounds_and_exhaust(1.0, 2.0, 3.0, 255), "M651");
    /// assert_eq!(p.format_start_gcode_with_bounds_and_exhaust(1.0, 2.0, 3.0, 128), "M651 S128");
    /// ```
    pub fn format_start_gcode_with_bounds_and_exhaust(
        &self,
        bound_x: f64,
        bound_y: f64,
        bound_z: f64,
        exhaust_fan_speed: u8,
    ) -> String {
        self.format_start_gcode_for_tools(
            bound_x,
            bound_y,
            bound_z,
            exhaust_fan_speed,
            self.hotend_temp,
            0,
            0,
            "M6 T0",
        )
    }

    /// Formats `start_gcode` substituting bed, dual-tool temperatures, bounds, exhaust fan, initial tool, and wait commands.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.start_gcode = "T{initial_tool} A={hotend_temp_t0} B={hotend_temp_t1}\n{wait_tools_gcode}".into();
    /// let g = p.format_start_gcode_for_tools(10.0, 20.0, 5.0, 0, 210, 195, 1, "M6 T1");
    /// assert_eq!(g, "T1 A=210 B=195\nM6 T1");
    /// ```
    #[allow(clippy::too_many_arguments)]
    pub fn format_start_gcode_for_tools(
        &self,
        bound_x: f64,
        bound_y: f64,
        bound_z: f64,
        exhaust_fan_speed: u8,
        t0_temp: i32,
        t1_temp: i32,
        initial_tool: u8,
        wait_tools_gcode: &str,
    ) -> String {
        let exhaust_cmd = match exhaust_fan_speed {
            0 => "M652".to_string(),
            255 => "M651".to_string(),
            s => format!("M651 S{s}"),
        };
        self.format_template(&self.start_gcode)
            .replace("{bound_x}", &format!("{bound_x:.2}"))
            .replace("{bound_y}", &format!("{bound_y:.2}"))
            .replace("{bound_z}", &format!("{bound_z:.2}"))
            .replace("{exhaust_fan_gcode}", &exhaust_cmd)
            .replace("{hotend_temp_t0}", &t0_temp.to_string())
            .replace("{hotend_temp_t1}", &t1_temp.to_string())
            .replace("{initial_tool}", &initial_tool.to_string())
            .replace("{wait_tools_gcode}", wait_tools_gcode)
    }

    /// Formats `end_gcode` by substituting bed and temperature placeholders.
    ///
    /// ```
    /// use gslicer::PrinterProfile;
    /// let mut p = PrinterProfile::default();
    /// p.bed_depth = 175.5;
    /// let g = p.format_end_gcode();
    /// assert!(g.contains("G1 X0 Y175.5 F3000"));
    /// ```
    pub fn format_end_gcode(&self) -> String {
        self.format_template(&self.end_gcode)
    }

    fn format_template(&self, template: &str) -> String {
        template
            .replace("{bed_temp}", &self.bed_temp.to_string())
            .replace("{hotend_temp}", &self.hotend_temp.to_string())
            .replace("{bed_width}", &format!("{:.1}", self.bed_width))
            .replace("{bed_depth}", &format!("{:.1}", self.bed_depth))
    }
}

/// Slicing parameters controlling layer height, perimeters, infill, speed, fan, retraction, Z-hop, adhesion, purge line, and supports.
///
/// ```
/// use gslicer::{AdhesionType, SliceSettings, SupportPlacement, SupportType};
/// let s = SliceSettings::default();
/// assert_eq!(s.layer_height, 0.2);
/// assert_eq!(s.perimeters, 2);
/// assert_eq!(s.infill_percent, 20);
/// assert_eq!(s.bottom_solid_layers, 3);
/// assert_eq!(s.top_solid_layers, 3);
/// assert_eq!(s.print_speed, 35.0);
/// assert_eq!(s.outer_perimeter_speed, 22.0);
/// assert_eq!(s.first_layer_speed, 5.0);
/// assert_eq!(s.travel_speed, 120.0);
/// assert_eq!(s.retract_speed, 45.0);
/// assert_eq!(s.retract_pause_ms, 0);
/// assert_eq!(s.retract_resume_dwell_ms, 0);
/// assert!((s.flow_multiplier - 1.0).abs() < 1.0e-9);
/// assert!((s.min_layer_time_sec - 8.0).abs() < 1.0e-9);
/// assert!((s.retract_min_travel - 1.5).abs() < 1.0e-9);
/// assert!((s.retract_min_extrusion - 0.25).abs() < 1.0e-9);
/// assert!((s.coast_distance - 1.0).abs() < 1.0e-9);
/// assert!((s.bridge_flow - 0.85).abs() < 1.0e-9);
/// assert!((s.bridge_flow_lead_in - 2.0).abs() < 1.0e-9);
/// assert!(s.combing);
/// assert_eq!(s.z_hop, 0.0);
/// assert_eq!(s.exhaust_fan_speed, 0);
/// assert_eq!(s.fan_speed_percent, 50);
/// assert_eq!(s.fan_disable_layers, 4);
/// assert!(s.purge_line);
/// assert_eq!(s.adhesion_type, AdhesionType::Skirt);
/// assert_eq!(s.skirt_loops, 2);
/// assert_eq!(s.skirt_distance, 3.0);
/// assert_eq!(s.brim_width, 5.0);
/// assert_eq!(s.raft_layers, 3);
/// assert_eq!(s.raft_margin, 5.0);
/// assert!((s.raft_air_gap - 0.10).abs() < 1.0e-9);
/// assert!((s.min_bed_contact_area - 64.0).abs() < 1.0e-9);
/// assert_eq!(s.support_type, SupportType::None);
/// assert_eq!(s.support_placement, SupportPlacement::Everywhere);
/// assert!((s.support_max_span - 5.5).abs() < 1.0e-9);
/// assert!(s.validate());
/// ```
fn default_flow_multiplier() -> f64 {
    1.0
}

fn default_min_layer_time_sec() -> f64 {
    8.0
}

fn default_true() -> bool {
    true
}

fn default_prime_tower_size() -> f64 {
    15.0
}

fn default_drool_level() -> f64 {
    0.85
}

fn default_tool_change_retract() -> f64 {
    6.0
}

fn default_coast_distance() -> f64 {
    1.0
}

fn default_bridge_flow() -> f64 {
    0.85
}

fn default_bridge_flow_lead_in() -> f64 {
    2.0
}

fn default_fuzzy_skin_thickness() -> f64 {
    0.2
}

fn default_fuzzy_skin_point_dist() -> f64 {
    0.2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SliceSettings {
    pub layer_height: f64,
    pub first_layer_height: f64,
    pub perimeters: u32,
    pub infill_percent: u32,
    pub bottom_solid_layers: usize,
    pub top_solid_layers: usize,
    pub print_speed: f64,
    pub outer_perimeter_speed: f64,
    pub first_layer_speed: f64,
    pub travel_speed: f64,
    #[serde(default = "default_min_layer_time_sec")]
    pub min_layer_time_sec: f64,
    pub fan_speed_percent: u32,
    pub fan_disable_layers: usize,
    pub exhaust_fan_speed: u8,
    pub extrusion_width: f64,
    #[serde(default = "default_flow_multiplier")]
    pub flow_multiplier: f64,
    pub retract_length: f64,
    pub retract_speed: f64,
    pub retract_pause_ms: u32,
    pub retract_resume_dwell_ms: u32,
    pub retract_min_travel: f64,
    pub retract_min_extrusion: f64,
    /// Edge Wrap distance (mm): tight circular orbits around the hot edge after retract to wind up residual stringing before crossing a gap.
    #[serde(default = "default_coast_distance")]
    pub coast_distance: f64,
    /// Extrusion multiplier over bridges on layer 1 and up. Below 1.0 the thinner bead is pulled
    /// taut between its anchors, which reduces sag.
    #[serde(default = "default_bridge_flow")]
    pub bridge_flow: f64,
    /// Distance (mm) of extrusion before each bridge that already runs at `bridge_flow`, so the
    /// hot end's pressure has dropped by the time the nozzle leaves the support.
    #[serde(default = "default_bridge_flow_lead_in")]
    pub bridge_flow_lead_in: f64,
    pub z_hop: f64,
    #[serde(default)]
    pub combing: bool,
    /// Material ooze/stringing tendency in `[0.0, 1.0]` used to bound unwiped travel and interior combing.
    #[serde(default = "default_drool_level")]
    pub drool_level: f64,
    /// Enable random lateral perturbation along outer perimeters for a textured surface.
    #[serde(default)]
    pub fuzzy_skin: bool,
    /// Maximum lateral displacement (mm) for fuzzy skin outer perimeters.
    #[serde(default = "default_fuzzy_skin_thickness")]
    pub fuzzy_skin_thickness: f64,
    /// Target spacing (mm) between perturbed sample points along fuzzy skin outer perimeters.
    /// The slicer never places them closer than 3/4 of `extrusion_width`.
    #[serde(default = "default_fuzzy_skin_point_dist")]
    pub fuzzy_skin_point_dist: f64,
    /// Also texture the walls of holes and cavities, which are otherwise left smooth.
    #[serde(default)]
    pub fuzzy_skin_inside: bool,
    /// 1-based layer numbers (matching the Layer Preview slider) where the print parks off the
    /// model and emits `M25` before starting that layer so the user can change filament.
    #[serde(default)]
    pub pause_layers: Vec<usize>,
    #[serde(default)]
    pub cmyk_mix: Option<[f64; 4]>,
    pub purge_line: bool,
    pub adhesion_type: AdhesionType,
    pub skirt_loops: u32,
    pub skirt_distance: f64,
    pub brim_width: f64,
    pub raft_layers: usize,
    pub raft_margin: f64,
    pub raft_air_gap: f64,
    pub min_bed_contact_area: f64,
    pub support_type: SupportType,
    pub support_placement: SupportPlacement,
    pub support_overhang_angle: f64,
    pub support_max_span: f64,
    pub support_density: u32,
    pub support_z_gap: f64,
    #[serde(default)]
    pub model_tool: u8,
    #[serde(default)]
    pub support_tool: Option<u8>,
    #[serde(default)]
    pub swap_at_layer: Option<usize>,
    #[serde(default = "default_true")]
    pub prime_tower: bool,
    #[serde(default)]
    pub prime_and_wipe: bool,
    #[serde(default = "default_prime_tower_size")]
    pub prime_tower_size: f64,
    #[serde(default = "default_tool_change_retract")]
    pub tool_change_retract: f64,
    #[serde(default)]
    pub tool_standby_temp_drop: i32,
}

impl Default for SliceSettings {
    fn default() -> Self {
        Self {
            layer_height: 0.2,
            first_layer_height: 0.2,
            perimeters: 2,
            infill_percent: 20,
            bottom_solid_layers: 3,
            top_solid_layers: 3,
            print_speed: 35.0,
            outer_perimeter_speed: 22.0,
            first_layer_speed: 5.0,
            travel_speed: 120.0,
            min_layer_time_sec: 8.0,
            fan_speed_percent: 50,
            fan_disable_layers: 4,
            exhaust_fan_speed: 0,
            extrusion_width: 0.42,
            flow_multiplier: 1.0,
            retract_length: 0.8,
            retract_speed: 45.0,
            retract_pause_ms: 0,
            retract_resume_dwell_ms: 0,
            retract_min_travel: 1.5,
            retract_min_extrusion: 0.25,
            coast_distance: 1.0,
            bridge_flow: default_bridge_flow(),
            bridge_flow_lead_in: default_bridge_flow_lead_in(),
            z_hop: 0.0,
            combing: true,
            drool_level: default_drool_level(),
            fuzzy_skin: false,
            fuzzy_skin_thickness: default_fuzzy_skin_thickness(),
            fuzzy_skin_point_dist: default_fuzzy_skin_point_dist(),
            fuzzy_skin_inside: false,
            pause_layers: Vec::new(),
            cmyk_mix: None,
            purge_line: true,
            adhesion_type: AdhesionType::Skirt,
            skirt_loops: 2,
            skirt_distance: 3.0,
            brim_width: 5.0,
            raft_layers: 3,
            raft_margin: 5.0,
            raft_air_gap: 0.10,
            min_bed_contact_area: 64.0,
            support_type: SupportType::None,
            support_placement: SupportPlacement::Everywhere,
            support_overhang_angle: 45.0,
            support_max_span: 5.5,
            support_density: 15,
            support_z_gap: 0.2,
            model_tool: 0,
            support_tool: None,
            swap_at_layer: None,
            prime_tower: false,
            prime_and_wipe: false,
            prime_tower_size: 15.0,
            tool_change_retract: 6.0,
            tool_standby_temp_drop: 50,
        }
    }
}

impl SliceSettings {
    /// Returns true when all slicing parameters are within valid ranges.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let mut s = SliceSettings::default();
    /// assert!(s.validate());
    /// s.infill_percent = 101;
    /// assert!(!s.validate());
    /// s.infill_percent = 20;
    /// s.perimeters = 0;
    /// assert!(!s.validate());
    /// s.perimeters = 2;
    /// s.first_layer_speed = 0.0;
    /// assert!(!s.validate());
    /// s.first_layer_speed = 5.0;
    /// s.z_hop = -0.1;
    /// assert!(!s.validate());
    /// s.z_hop = 0.35;
    /// s.fan_speed_percent = 101;
    /// assert!(!s.validate());
    /// s.fan_speed_percent = 50;
    /// s.skirt_distance = -1.0;
    /// assert!(!s.validate());
    /// s.skirt_distance = 3.0;
    /// s.raft_margin = -0.5;
    /// assert!(!s.validate());
    /// s.raft_margin = 5.0;
    /// s.raft_air_gap = -0.1;
    /// assert!(!s.validate());
    /// s.raft_air_gap = 0.10;
    /// s.retract_min_extrusion = -0.1;
    /// assert!(!s.validate());
    /// s.retract_min_extrusion = 0.25;
    /// s.bridge_flow = 0.3;
    /// assert!(!s.validate());
    /// s.bridge_flow = 0.85;
    /// s.coast_distance = -0.1;
    /// assert!(!s.validate());
    /// s.coast_distance = 1.0;
    /// s.fuzzy_skin_thickness = -0.1;
    /// assert!(!s.validate());
    /// s.fuzzy_skin_thickness = 0.2;
    /// s.fuzzy_skin_point_dist = 0.05;
    /// assert!(!s.validate());
    /// s.fuzzy_skin_point_dist = 0.2;
    /// s.min_bed_contact_area = -1.0;
    /// assert!(!s.validate());
    /// s.min_bed_contact_area = 64.0;
    /// s.support_overhang_angle = 95.0;
    /// assert!(!s.validate());
    /// s.support_overhang_angle = 45.0;
    /// s.support_max_span = 1.0;
    /// assert!(!s.validate());
    /// s.support_max_span = 60.0;
    /// assert!(!s.validate());
    /// s.support_max_span = 5.5;
    /// s.support_density = 0;
    /// assert!(!s.validate());
    /// s.support_density = 15;
    /// s.flow_multiplier = 0.1;
    /// assert!(!s.validate());
    /// s.flow_multiplier = 3.5;
    /// assert!(!s.validate());
    /// s.flow_multiplier = 1.35;
    /// assert!(s.validate());
    /// s.min_layer_time_sec = -1.0;
    /// assert!(!s.validate());
    /// s.min_layer_time_sec = 8.0;
    /// s.model_tool = 8;
    /// assert!(!s.validate());
    /// s.model_tool = 1;
    /// s.prime_tower_size = 2.0;
    /// assert!(!s.validate());
    /// s.prime_tower_size = 15.0;
    /// s.tool_standby_temp_drop = 200;
    /// assert!(!s.validate());
    /// s.tool_standby_temp_drop = 25;
    /// assert!(s.validate());
    /// ```
    pub fn validate(&self) -> bool {
        if self.model_tool >= 8 || self.support_tool.is_some_and(|t| t >= 8) {
            return false;
        }
        if let Some(mix) = self.cmyk_mix {
            if mix.iter().any(|&v| !v.is_finite() || v < 0.0)
                || mix.iter().sum::<f64>() <= 1.0e-6
            {
                return false;
            }
        }
        if !self.prime_tower_size.is_finite()
            || self.prime_tower_size < 6.0
            || self.prime_tower_size > 50.0
            || !self.tool_change_retract.is_finite()
            || self.tool_change_retract < 0.0
            || self.tool_change_retract > 25.0
            || self.tool_standby_temp_drop < 0
            || self.tool_standby_temp_drop > 150
        {
            return false;
        }
        if self.layer_height <= 0.0 || self.first_layer_height <= 0.0 {
            return false;
        }
        if self.perimeters < 1 || self.infill_percent > 100 {
            return false;
        }
        if self.print_speed <= 0.0
            || !self.outer_perimeter_speed.is_finite()
            || self.outer_perimeter_speed <= 0.0
            || !self.first_layer_speed.is_finite()
            || self.first_layer_speed <= 0.0
            || !self.travel_speed.is_finite()
            || self.travel_speed <= 0.0
            || !self.min_layer_time_sec.is_finite()
            || self.min_layer_time_sec < 0.0
            || self.min_layer_time_sec > 120.0
        {
            return false;
        }
        if self.fan_speed_percent > 100 {
            return false;
        }
        if self.extrusion_width <= 0.0
            || !self.flow_multiplier.is_finite()
            || self.flow_multiplier < 0.2
            || self.flow_multiplier > 3.0
            || !self.retract_length.is_finite()
            || self.retract_length < 0.0
            || self.retract_speed <= 0.0
            || self.retract_pause_ms > 5000
            || self.retract_resume_dwell_ms > 5000
            || !self.retract_min_travel.is_finite()
            || !self.coast_distance.is_finite()
            || self.coast_distance < 0.0
            || self.coast_distance > 25.0
            || !self.bridge_flow.is_finite()
            || self.bridge_flow < 0.5
            || self.bridge_flow > 1.2
            || !self.bridge_flow_lead_in.is_finite()
            || self.bridge_flow_lead_in < 0.0
            || self.bridge_flow_lead_in > 20.0
            || self.retract_min_travel < 0.0
            || !self.retract_min_extrusion.is_finite()
            || self.retract_min_extrusion < 0.0
            || !self.z_hop.is_finite()
            || self.z_hop < 0.0
            || !self.drool_level.is_finite()
            || self.drool_level < 0.0
            || self.drool_level > 1.0
            || !self.fuzzy_skin_thickness.is_finite()
            || self.fuzzy_skin_thickness < 0.0
            || self.fuzzy_skin_thickness > 2.0
            || !self.fuzzy_skin_point_dist.is_finite()
            || self.fuzzy_skin_point_dist < 0.1
            || self.fuzzy_skin_point_dist > 10.0
        {
            return false;
        }
        if !self.skirt_distance.is_finite()
            || self.skirt_distance < 0.0
            || !self.brim_width.is_finite()
            || self.brim_width < 0.0
            || !self.raft_margin.is_finite()
            || self.raft_margin < 0.0
            || !self.raft_air_gap.is_finite()
            || self.raft_air_gap < 0.0
            || !self.min_bed_contact_area.is_finite()
            || self.min_bed_contact_area < 0.0
        {
            return false;
        }
        if !self.support_overhang_angle.is_finite()
            || self.support_overhang_angle <= 0.0
            || self.support_overhang_angle >= 90.0
        {
            return false;
        }
        if !self.support_max_span.is_finite()
            || self.support_max_span < 1.5
            || self.support_max_span > 50.0
        {
            return false;
        }
        if self.support_density == 0 || self.support_density > 100 {
            return false;
        }
        if !self.support_z_gap.is_finite() || self.support_z_gap < 0.0 {
            return false;
        }
        if self.pause_layers.iter().any(|&l| l == 0 || l > 100_000) {
            return false;
        }
        true
    }

    /// Parses comma- or whitespace-separated 1-based layer numbers for filament-change pauses.
    ///
    /// Invalid or zero tokens are ignored, and the result is sorted and deduplicated.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// assert_eq!(SliceSettings::parse_pause_layers("12, 6, 18, 12, 0, abc"), vec![6, 12, 18]);
    /// assert!(SliceSettings::parse_pause_layers("").is_empty());
    /// ```
    pub fn parse_pause_layers(raw: &str) -> Vec<usize> {
        let mut layers: Vec<usize> = raw
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|tok| tok.trim().parse::<usize>().ok())
            .filter(|&n| n >= 1 && n <= 100_000)
            .collect();
        layers.sort_unstable();
        layers.dedup();
        layers
    }

    /// Converts a `#RRGGBB` hex color string into normalized `[C, M, Y, K]` weights summing to `1.0`.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let pure_cyan = SliceSettings::rgb_hex_to_cmyk("#00ffff").unwrap();
    /// assert!((pure_cyan[0] - 1.0).abs() < 1.0e-6);
    /// assert_eq!(pure_cyan[3], 0.0);
    /// assert!(SliceSettings::rgb_hex_to_cmyk("bad").is_none());
    /// ```
    pub fn rgb_hex_to_cmyk(hex: &str) -> Option<[f64; 4]> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()? as f64 / 255.0;
        let g = u8::from_str_radix(&s[2..4], 16).ok()? as f64 / 255.0;
        let b = u8::from_str_radix(&s[4..6], 16).ok()? as f64 / 255.0;
        let k = 1.0 - r.max(g).max(b);
        if k >= 1.0 - 1.0e-6 {
            return Some([0.0, 0.0, 0.0, 1.0]);
        }
        let denom = 1.0 - k;
        let c = ((1.0 - r - k) / denom).max(0.0);
        let m = ((1.0 - g - k) / denom).max(0.0);
        let y = ((1.0 - b - k) / denom).max(0.0);
        let sum = c + m + y + k;
        if sum <= 1.0e-6 {
            Some([0.0, 0.0, 0.0, 1.0])
        } else {
            Some([c / sum, m / sum, y / sum, k / sum])
        }
    }

    /// Converts `fan_speed_percent` (`0..=100`) to an 8-bit `M106 S<pwm>` value (`0..=255`).
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let mut s = SliceSettings::default();
    /// assert_eq!(s.fan_pwm(), 128);
    /// s.fan_speed_percent = 0;
    /// assert_eq!(s.fan_pwm(), 0);
    /// s.fan_speed_percent = 100;
    /// assert_eq!(s.fan_pwm(), 255);
    /// ```
    pub fn fan_pwm(&self) -> u8 {
        let pct = self.fan_speed_percent.min(100) as f64;
        ((pct * 255.0) / 100.0).round() as u8
    }

    /// Computes center-to-center support line spacing in millimeters, clamped for clean breakaway.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let mut s = SliceSettings::default();
    /// assert!((s.support_spacing() - 2.8).abs() < 1.0e-12);
    /// s.support_density = 100;
    /// assert!((s.support_spacing() - 1.2).abs() < 1.0e-12);
    /// s.support_density = 1;
    /// assert!((s.support_spacing() - 8.0).abs() < 1.0e-12);
    /// ```
    pub fn support_spacing(&self) -> f64 {
        let density = self.support_density.max(1) as f64;
        (self.extrusion_width * 100.0 / density).clamp(1.2, 8.0)
    }

    /// Computes filament extrusion length per millimeter of nozzle travel.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// use std::f64::consts::PI;
    /// let s = SliceSettings::default();
    /// assert_eq!(s.extrusion_per_mm(0.0, 1.75), 0.0);
    /// let e = s.extrusion_per_mm(0.2, 1.75);
    /// let r = 1.75 / 2.0;
    /// let expected = (0.42 * 0.2) / (PI * r * r);
    /// assert!((e - expected).abs() < 1.0e-12);
    /// ```
    pub fn extrusion_per_mm(&self, layer_h: f64, filament_diameter: f64) -> f64 {
        if layer_h <= 0.0 || filament_diameter <= 0.0 {
            return 0.0;
        }
        let r = filament_diameter * 0.5;
        (self.extrusion_width * layer_h) / (PI * r * r)
    }

    /// Computes the maximum open-air travel distance (mm) allowed before wiping/combing is needed.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let mut s = SliceSettings::default();
    /// s.drool_level = 0.85;
    /// assert!((s.max_unwiped_travel_mm() - 3.0).abs() < 1.0e-6);
    /// s.drool_level = 0.35;
    /// assert!((s.max_unwiped_travel_mm() - 13.0).abs() < 1.0e-6);
    /// ```
    pub fn max_unwiped_travel_mm(&self) -> f64 {
        ((1.0 - self.drool_level.clamp(0.0, 0.95)) * 20.0).max(2.0)
    }

    /// Computes center-to-center infill line spacing in millimeters.
    ///
    /// ```
    /// use gslicer::SliceSettings;
    /// let mut s = SliceSettings::default();
    /// assert!((s.infill_spacing() - 2.1).abs() < 1.0e-12);
    /// s.infill_percent = 0;
    /// assert_eq!(s.infill_spacing(), 0.0);
    /// s.infill_percent = 100;
    /// assert!((s.infill_spacing() - 0.42).abs() < 1.0e-12);
    /// ```
    pub fn infill_spacing(&self) -> f64 {
        if self.infill_percent == 0 {
            return 0.0;
        }
        self.extrusion_width * 100.0 / (self.infill_percent as f64)
    }
}

/// Unbranded filament material preset supplying novice-friendly temperatures, speeds, and cooling defaults.
///
/// ```
/// use gslicer::{MaterialPreset, PrinterProfile, SliceSettings};
///
/// assert_eq!(MaterialPreset::builtins()[0].id, "petg");
/// let petg = MaterialPreset::find("PET-G").unwrap();
/// assert_eq!(petg.hotend_temp, 240);
/// assert_eq!(petg.bed_temp, 80);
/// assert_eq!(petg.fan_speed_percent, 30);
/// assert_eq!(petg.exhaust_fan_speed, 0);
/// assert_eq!(petg.print_speed, 35.0);
/// assert_eq!(petg.outer_perimeter_speed, 22.0);
/// assert_eq!(petg.first_layer_speed, 5.0);
/// assert_eq!(petg.travel_speed, 120.0);
/// assert!((petg.flow_multiplier - 1.0).abs() < 1.0e-9);
/// assert_eq!(petg.z_hop, 0.0);
///
/// let mut settings = SliceSettings::default();
/// let mut profile = PrinterProfile::default();
/// MaterialPreset::find("tpu").unwrap().apply_to(&mut settings, &mut profile);
/// assert_eq!(profile.hotend_temp, 225);
/// assert_eq!(profile.bed_temp, 50);
/// assert_eq!(settings.fan_speed_percent, 30);
/// assert_eq!(settings.print_speed, 22.0);
/// assert_eq!(settings.retract_length, 0.4);
/// assert_eq!(settings.fan_disable_layers, 4);
/// assert_eq!(settings.z_hop, 0.0);
/// assert!((settings.flow_multiplier - 1.0).abs() < 1.0e-9);
///
/// // Short Bowden / PTFE-lined profiles (2.0 mm default retract) and binary-fan cooling adapt automatically.
/// profile.binary_fan = true;
/// profile.default_retract_length = 2.0;
/// petg.apply_to(&mut settings, &mut profile);
/// assert_eq!(settings.fan_speed_percent, 0);
/// assert_eq!(settings.exhaust_fan_speed, 0);
/// assert!((settings.retract_length - 2.0).abs() < 1.0e-9);
/// assert!((settings.flow_multiplier - 1.0).abs() < 1.0e-9);
/// MaterialPreset::find("pla").unwrap().apply_to(&mut settings, &mut profile);
/// assert_eq!(settings.fan_speed_percent, 100);
/// assert_eq!(settings.exhaust_fan_speed, 255);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MaterialPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub hotend_temp: i32,
    pub bed_temp: i32,
    pub fan_speed_percent: u32,
    pub exhaust_fan_speed: u8,
    pub print_speed: f64,
    pub outer_perimeter_speed: f64,
    pub first_layer_speed: f64,
    pub travel_speed: f64,
    pub z_hop: f64,
    pub retract_length: f64,
    pub retract_scale: f64,
    pub flow_multiplier: f64,
    /// Relative filament ooze tendency in `[0.0, 1.0]` (`0.85` for PET-G, `0.35` for PLA).
    pub drool_level: f64,
}

const BUILTIN_MATERIALS: &[MaterialPreset] = &[
    MaterialPreset {
        id: "petg",
        display_name: "PET-G",
        hotend_temp: 240,
        bed_temp: 80,
        fan_speed_percent: 30,
        exhaust_fan_speed: 0,
        print_speed: 35.0,
        outer_perimeter_speed: 22.0,
        first_layer_speed: 5.0,
        travel_speed: 120.0,
        z_hop: 0.0,
        retract_length: 0.8,
        retract_scale: 1.0,
        flow_multiplier: 1.0,
        drool_level: 0.85,
    },
    MaterialPreset {
        id: "pla",
        display_name: "PLA",
        hotend_temp: 205,
        bed_temp: 60,
        fan_speed_percent: 100,
        exhaust_fan_speed: 255,
        print_speed: 45.0,
        outer_perimeter_speed: 30.0,
        first_layer_speed: 5.0,
        travel_speed: 120.0,
        z_hop: 0.2,
        retract_length: 0.8,
        retract_scale: 1.0,
        flow_multiplier: 1.0,
        drool_level: 0.35,
    },
    MaterialPreset {
        id: "tpu",
        display_name: "TPU",
        hotend_temp: 225,
        bed_temp: 50,
        fan_speed_percent: 30,
        exhaust_fan_speed: 0,
        print_speed: 22.0,
        outer_perimeter_speed: 18.0,
        first_layer_speed: 5.0,
        travel_speed: 70.0,
        z_hop: 0.0,
        retract_length: 0.4,
        retract_scale: 0.5,
        flow_multiplier: 1.0,
        drool_level: 0.70,
    },
    MaterialPreset {
        id: "abs",
        display_name: "ABS",
        hotend_temp: 240,
        bed_temp: 100,
        fan_speed_percent: 0,
        exhaust_fan_speed: 0,
        print_speed: 35.0,
        outer_perimeter_speed: 22.0,
        first_layer_speed: 5.0,
        travel_speed: 120.0,
        z_hop: 0.35,
        retract_length: 0.8,
        retract_scale: 1.0,
        flow_multiplier: 1.0,
        drool_level: 0.25,
    },
    MaterialPreset {
        id: "asa",
        display_name: "ASA",
        hotend_temp: 240,
        bed_temp: 100,
        fan_speed_percent: 10,
        exhaust_fan_speed: 0,
        print_speed: 35.0,
        outer_perimeter_speed: 22.0,
        first_layer_speed: 5.0,
        travel_speed: 120.0,
        z_hop: 0.35,
        retract_length: 0.8,
        retract_scale: 1.0,
        flow_multiplier: 1.0,
        drool_level: 0.25,
    },
];

impl MaterialPreset {
    /// Returns all built-in unbranded material presets.
    pub fn builtins() -> &'static [MaterialPreset] {
        BUILTIN_MATERIALS
    }

    /// Finds a built-in material preset by ID or display label (case-insensitive).
    pub fn find(id: &str) -> Option<&'static MaterialPreset> {
        let clean = id.trim();
        BUILTIN_MATERIALS.iter().find(|p| {
            p.id.eq_ignore_ascii_case(clean) || p.display_name.eq_ignore_ascii_case(clean)
        })
    }

    /// Returns the effective fan percentage for a PWM (`false`) or binary ON/OFF (`true`) fan.
    pub fn effective_fan_percent(&self, binary_fan: bool) -> u32 {
        if binary_fan && self.fan_speed_percent <= 50 {
            0
        } else {
            self.fan_speed_percent.min(100)
        }
    }

    /// Computes retraction distance scaled from the printer profile's baseline (`0.8 mm` direct drive or `5.0 mm` Bowden).
    pub fn effective_retract_length(&self, profile_default_retract: f64) -> f64 {
        (profile_default_retract.max(0.0) * self.retract_scale).max(0.0)
    }

    /// Returns the maximum unwiped open-air travel distance (mm) before a wipe is needed.
    ///
    /// ```
    /// use gslicer::MaterialPreset;
    /// assert!((MaterialPreset::find("petg").unwrap().max_unwiped_travel_mm() - 3.0).abs() < 1.0e-6);
    /// assert!((MaterialPreset::find("pla").unwrap().max_unwiped_travel_mm() - 13.0).abs() < 1.0e-6);
    /// ```
    pub fn max_unwiped_travel_mm(&self) -> f64 {
        ((1.0 - self.drool_level.clamp(0.0, 0.95)) * 20.0).max(2.0)
    }

    /// Returns the recommended coasting distance (mm) derived from `drool_level`.
    ///
    /// ```
    /// use gslicer::MaterialPreset;
    /// let petg = MaterialPreset::find("petg").unwrap();
    /// let pla = MaterialPreset::find("pla").unwrap();
    /// assert!(petg.recommended_coast_mm() > pla.recommended_coast_mm());
    /// ```
    pub fn recommended_coast_mm(&self) -> f64 {
        ((1.0 + 4.0 * self.drool_level.clamp(0.0, 1.0)) * 10.0).round() / 10.0
    }

    /// Applies this preset's temperatures, speeds, Z-hop, retraction, and cooling settings.
    ///
    /// High-drool filaments (`drool_level >= 0.70`, such as TPU and PET-G) force `z_hop` to `0.0`
    /// because vertical lifts pull ooze spikes at perimeter edges.
    pub fn apply_to(&self, settings: &mut SliceSettings, profile: &mut PrinterProfile) {
        profile.hotend_temp = self.hotend_temp.clamp(0, profile.max_hotend_temp.max(0));
        profile.bed_temp = self.bed_temp.clamp(0, profile.max_bed_temp.max(0));
        settings.fan_speed_percent = self.effective_fan_percent(profile.binary_fan);
        settings.fan_disable_layers = 4;
        settings.exhaust_fan_speed = self.exhaust_fan_speed;
        settings.print_speed = self.print_speed;
        settings.outer_perimeter_speed = self.outer_perimeter_speed;
        settings.first_layer_speed = self.first_layer_speed;
        settings.travel_speed = self.travel_speed;
        settings.z_hop = if self.drool_level >= 0.70 { 0.0 } else { self.z_hop };
        settings.drool_level = self.drool_level;
        settings.coast_distance = self.recommended_coast_mm();
        settings.retract_length = self.effective_retract_length(profile.default_retract_length);
        settings.flow_multiplier = self.flow_multiplier;
    }
}

//! Creality printer driver (Klipper "Creality OS" and Marlin 2 models, `.gcode` output).
//!
//! Source of all numbers and templates: `AGENTS.Creality.md` (OrcaSlicer's shipped Creality
//! profiles). Nothing here is tested on hardware yet.
//!
//! The printer **family** picks the start/end template, not just the bed size:
//!
//! - [`Family::KlipperMacro`]: the printer's `START_PRINT` / `END_PRINT` macros heat, home and
//!   level. The slicer passes only `EXTRUDER_TEMP` and `BED_TEMP`. A misspelled parameter makes
//!   the macro run with defaults and silently skip heating, so the doctests pin the exact names.
//! - [`Family::KlipperInline`]: Ender-3 V3 KE has no vendor macro; the whole sequence is inline.
//! - [`Family::Marlin2`]: Ender-3 V3 SE, inline Marlin 2 start/end.
//! - [`Family::MarlinLegacy`]: Ender-3, Ender-5/6, CR-10 and S1 family, inline Marlin start/end.
//!
//! Network upload (Moonraker on port 7125) is not implemented yet: `supports_network()` is false
//! and profiles use transport `"none"`. See section 6 of `AGENTS.Creality.md`.

use gslicer_core::{DriverError, OriginMode, PrinterDriver, PrinterModelInfo, PrinterProfile};

/// Start/end G-code strategy of a Creality printer generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Klipper with vendor `START_PRINT` / `END_PRINT` macros (K1 family, Ender-3 V3).
    KlipperMacro,
    /// Klipper without vendor macros (Ender-3 V3 KE). Heating and homing order matter.
    KlipperInline,
    /// Marlin 2, 32-bit (Ender-3 V3 SE).
    Marlin2,
    /// Legacy Marlin 1.x/2.x, 8-bit and early 32-bit (Ender-3, Ender-5, CR-10, Ender-6, S1).
    /// Everything is inline: no macros, no default bed leveling, prime lines along the left edge.
    MarlinLegacy,
}

/// One Creality model: bed size, family and motion/retraction defaults.
#[derive(Debug, Clone, Copy)]
pub struct CrealityModel {
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub family: Family,
    pub bed_x: f64,
    pub bed_y: f64,
    pub bed_z: f64,
    /// Default retraction length (mm). Direct drive models use short retracts.
    pub retract: f64,
    pub max_hotend_temp: i32,
    pub max_bed_temp: i32,
}

/// Moonraker port used by all Klipper-based Creality printers.
pub const MOONRAKER_PORT: u16 = 7125;

/// Built-in Creality models. Bed numbers come from section 8 of `AGENTS.Creality.md`.
pub const MODELS: &[CrealityModel] = &[
    CrealityModel {
        model_id: "creality-k1",
        display_name: "Creality K1",
        description: "220x220x250 mm, Klipper, START_PRINT macro",
        family: Family::KlipperMacro,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 0.8,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-k1c",
        display_name: "Creality K1C",
        description: "220x220x250 mm, Klipper, START_PRINT macro",
        family: Family::KlipperMacro,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 0.8,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-k1-max",
        display_name: "Creality K1 Max",
        description: "300x300x300 mm, Klipper, START_PRINT macro",
        family: Family::KlipperMacro,
        bed_x: 300.0,
        bed_y: 300.0,
        bed_z: 300.0,
        retract: 0.8,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-hi",
        display_name: "Creality Hi",
        description: "260x260x300 mm, Klipper, START_PRINT macro",
        family: Family::KlipperMacro,
        bed_x: 260.0,
        bed_y: 260.0,
        bed_z: 300.0,
        retract: 0.8,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3-v3",
        display_name: "Creality Ender-3 V3",
        description: "220x220x250 mm, Klipper, START_PRINT macro",
        family: Family::KlipperMacro,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 0.5,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3-v3-ke",
        display_name: "Creality Ender-3 V3 KE",
        description: "220x220x245 mm, Klipper, inline start (no START_PRINT)",
        family: Family::KlipperInline,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 245.0,
        retract: 0.5,
        max_hotend_temp: 300,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3-v3-se",
        display_name: "Creality Ender-3 V3 SE",
        description: "220x220x250 mm, Marlin 2, inline start",
        family: Family::Marlin2,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 1.2,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3",
        display_name: "Creality Ender-3",
        description: "220x220x250 mm, Marlin, Bowden",
        family: Family::MarlinLegacy,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 5.0,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3-v2",
        display_name: "Creality Ender-3 V2",
        description: "220x220x250 mm, Marlin, Bowden",
        family: Family::MarlinLegacy,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 250.0,
        retract: 5.0,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-3-s1",
        display_name: "Creality Ender-3 S1",
        description: "220x220x270 mm, Marlin, direct drive",
        family: Family::MarlinLegacy,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 270.0,
        retract: 1.2,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-5",
        display_name: "Creality Ender-5",
        description: "220x220x300 mm, Marlin, Bowden",
        family: Family::MarlinLegacy,
        bed_x: 220.0,
        bed_y: 220.0,
        bed_z: 300.0,
        retract: 5.0,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-ender-6",
        display_name: "Creality Ender-6",
        description: "250x250x400 mm, Marlin, Bowden",
        family: Family::MarlinLegacy,
        bed_x: 250.0,
        bed_y: 250.0,
        bed_z: 400.0,
        retract: 5.0,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-cr-10-v2",
        display_name: "Creality CR-10 V2",
        description: "300x300x400 mm, Marlin, Bowden",
        family: Family::MarlinLegacy,
        bed_x: 300.0,
        bed_y: 300.0,
        bed_z: 400.0,
        retract: 5.0,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
    CrealityModel {
        model_id: "creality-cr-10-v3",
        display_name: "Creality CR-10 V3",
        description: "300x300x400 mm, Marlin, direct drive",
        family: Family::MarlinLegacy,
        bed_x: 300.0,
        bed_y: 300.0,
        bed_z: 400.0,
        retract: 1.2,
        max_hotend_temp: 260,
        max_bed_temp: 100,
    },
];

/// Returns the model record for `model_id` (case-insensitive).
///
/// ```
/// use gslicer_drivers::creality::find_model;
/// assert_eq!(find_model("CREALITY-K1C").unwrap().bed_x, 220.0);
/// assert!(find_model("nope").is_none());
/// ```
pub fn find_model(model_id: &str) -> Option<&'static CrealityModel> {
    let clean = model_id.trim();
    MODELS
        .iter()
        .find(|m| m.model_id.eq_ignore_ascii_case(clean))
}

impl Family {
    /// Start G-code template for this family (placeholders: `{hotend_temp}`, `{bed_temp}`).
    ///
    /// Macro family: the macro heats, homes and levels, so the template emits no `G28`, `M190`,
    /// `M109` or `BED_MESH_CALIBRATE`. `M140 S0` / `M104 S0` first cancel any preheat the
    /// touchscreen started.
    ///
    /// ```
    /// use gslicer_drivers::creality::Family;
    /// let g = Family::KlipperMacro.start_gcode();
    /// assert!(g.contains("START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}"));
    /// assert!(!g.contains("G28") && !g.contains("M190") && !g.contains("M109"));
    /// ```
    pub fn start_gcode(self) -> &'static str {
        match self {
            Family::KlipperMacro => concat!(
                "M140 S0\n",
                "M104 S0\n",
                "START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}\n",
                "T0\n",
                "M204 S2000\n",
                "M104 S{hotend_temp}\n",
                "G1 Z3 F600\n",
                "G92 E0\n",
                "G1 Z1 F600\n",
            ),
            // The bed must be at temperature before `G28 Z`: Z homing uses the bed sensor and a
            // cold bed gives a wrong Z offset. The purge starts at X-2, outside the bed; the
            // printer allows it, so start-gcode moves are not clipped to the bed.
            Family::KlipperInline => concat!(
                "SET_GCODE_VARIABLE MACRO=PRINTER_PARAM VARIABLE=fan0_min VALUE=30\n",
                "SET_VELOCITY_LIMIT ACCEL_TO_DECEL=2500\n",
                "M220 S100\n",
                "M221 S100\n",
                "M140 S{bed_temp}\n",
                "G28 X Y\n",
                "M190 S{bed_temp}\n",
                "G28 Z\n",
                "BED_MESH_CALIBRATE PROBE_COUNT=5,5\n",
                "M104 S{hotend_temp}\n",
                "G92 E0\n",
                "G1 X-2.0 Y20 Z0.3 F5000.0\n",
                "M109 S{hotend_temp}\n",
                "G1 Z0.2\n",
                "G1 Y145.0 F1500.0 E15\n",
                "G1 X-1.7 F5000.0\n",
                "G1 Y30 F1500.0 E15\n",
                "G92 E0\n",
            ),
            // Orca and PrusaSlicer agree on this sequence. The low nozzle temp and the 10 s wait
            // avoid oozing while homing. Prime lines at X2.0 and X2.3 run along the left edge.
            Family::MarlinLegacy => concat!(
                "G90\n",
                "M140 S{bed_temp}\n",
                "M104 S150\n",
                "G4 S10\n",
                "G28\n",
                "G1 Z50 F240\n",
                "G1 X2 Y10 F3000\n",
                "M104 S{hotend_temp}\n",
                "M190 S{bed_temp}\n",
                "M109 S{hotend_temp}\n",
                "G1 Z0.28 F240\n",
                "G92 E0\n",
                "G1 Y140 E10 F1500\n",
                "G1 X2.3 F5000\n",
                "G92 E0\n",
                "G1 Y10 E10 F1200\n",
                "G92 E0\n",
            ),
            Family::Marlin2 => concat!(
                "M220 S100\n",
                "M221 S100\n",
                "G90\n",
                "M104 S{hotend_temp}\n",
                "M140 S{bed_temp}\n",
                "M190 S{bed_temp}\n",
                "M109 S{hotend_temp}\n",
                "G28\n",
                "G1 Z2.0 F3000\n",
                "G92 E0\n",
                "G1 X-2.1 Y20 Z0.28 F5000.0\n",
                "G1 Y145.0 F1500.0 E15\n",
                "G1 X-1.8 F5000.0\n",
                "G1 Y30 F1500.0 E15\n",
                "G92 E0\n",
                "G1 E-1.0 F1800\n",
                "G1 Z2.0 F600\n",
                "G1 E0 F1800\n",
            ),
        }
    }

    /// End G-code template for this family (placeholders: `{bed_width}`, `{bed_depth}`).
    ///
    /// The KE and SE keep Z powered (`M84 X Y E`) so the gantry does not drop onto the print.
    ///
    /// ```
    /// use gslicer_drivers::creality::Family;
    /// assert!(Family::KlipperMacro.end_gcode().contains("END_PRINT"));
    /// assert!(Family::KlipperInline.end_gcode().contains("M84 X Y E"));
    /// ```
    pub fn end_gcode(self) -> &'static str {
        match self {
            Family::KlipperMacro => "END_PRINT\n",
            Family::KlipperInline => concat!(
                "G92 E0\n",
                "G1 E-1.2 F1800\n",
                "G91\n",
                "G1 Z5 F600\n",
                "G90\n",
                "G1 X2 Y{bed_depth} F3000\n",
                "M106 S0\n",
                "M104 S0\n",
                "M140 S0\n",
                "M84 X Y E\n",
            ),
            // Z stays powered (`M84 X Y E`). On moving-bed printers the Z raise moves the bed away.
            Family::MarlinLegacy => concat!(
                "G91\n",
                "G1 E-2 F2700\n",
                "G1 Z10 F600\n",
                "G90\n",
                "G1 X5 Y{bed_depth} F3000\n",
                "M140 S0\n",
                "M104 S0\n",
                "M107\n",
                "M84 X Y E\n",
            ),
            Family::Marlin2 => concat!(
                "G91\n",
                "G1 E-2 F2700\n",
                "G1 E-2 Z0.2 F2400\n",
                "G1 X5 Y5 F3000\n",
                "G1 Z10\n",
                "G90\n",
                "G1 X2 Y{bed_depth} F3000\n",
                "M106 S0\n",
                "M104 S0\n",
                "M140 S0\n",
                "M84 X Y E\n",
            ),
        }
    }

    /// Slicer dialect name stored in `PrinterProfile::dialect`.
    pub fn dialect(self) -> &'static str {
        match self {
            Family::Marlin2 => "marlin2",
            Family::MarlinLegacy => "marlin",
            _ => "klipper",
        }
    }
}

/// Built-in driver for Creality printers (`.gcode` output).
///
/// ```
/// use gslicer_core::PrinterDriver;
/// use gslicer_drivers::CrealityDriver;
/// let e3 = CrealityDriver.create_profile("creality-ender-3", "", "", "", 0).unwrap();
/// assert_eq!(e3.dialect, "marlin");
/// assert!(e3.format_start_gcode().contains("M109 S220"));
/// let drv = CrealityDriver;
/// assert_eq!(drv.driver_id(), "creality");
/// assert!(drv.supports_model("creality-k1"));
/// let p = drv.create_profile("creality-k1-max", "", "", "", 0).unwrap();
/// assert_eq!((p.bed_width, p.bed_depth, p.bed_height), (300.0, 300.0, 300.0));
/// assert!(p.relative_extrusion);
/// assert!(p.format_start_gcode().contains("START_PRINT EXTRUDER_TEMP=220 BED_TEMP=60"));
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct CrealityDriver;

impl CrealityDriver {
    pub const DRIVER_ID: &'static str = "creality";
}

impl PrinterDriver for CrealityDriver {
    fn driver_id(&self) -> &'static str {
        Self::DRIVER_ID
    }

    fn display_name(&self) -> &'static str {
        "Creality"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        MODELS
            .iter()
            .map(|m| {
                let port = if matches!(m.family, Family::Marlin2 | Family::MarlinLegacy) {
                    0
                } else {
                    MOONRAKER_PORT
                };
                PrinterModelInfo::new(
                    m.model_id,
                    m.display_name,
                    "Creality",
                    m.description,
                    port,
                    Self::DRIVER_ID,
                )
            })
            .collect()
    }

    fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError> {
        let m = find_model(model_id).ok_or_else(|| {
            DriverError::ModelNotFound(format!("Unsupported Creality model: {model_id}"))
        })?;
        let mut p = PrinterProfile::default();
        p.id = if id.trim().is_empty() {
            m.model_id.to_string()
        } else {
            id.trim().to_string()
        };
        p.name = if name.trim().is_empty() {
            m.display_name.to_string()
        } else {
            name.trim().to_string()
        };
        p.model = m.model_id.to_string();
        p.driver_id = Self::DRIVER_ID.into();
        p.bed_width = m.bed_x;
        p.bed_depth = m.bed_y;
        p.bed_height = m.bed_z;
        // Orca origin is the front-left corner of the printable area on every Creality model.
        p.origin_mode = OriginMode::Corner;
        p.use_g1_for_travel = true;
        // Relative E is mandatory on Klipper models; START_PRINT may leave E in an unknown mode.
        p.relative_extrusion = true;
        p.default_retract_length = m.retract;
        p.dialect = m.family.dialect().into();
        p.output_format = "gcode".into();
        p.transport = "none".into();
        p.host = host.trim().to_string();
        p.port = port;
        p.nozzle_diameter = 0.4;
        p.filament_diameter = 1.75;
        p.hotend_temp = 220;
        p.bed_temp = 60;
        p.max_hotend_temp = m.max_hotend_temp;
        p.max_bed_temp = m.max_bed_temp;
        p.start_gcode = m.family.start_gcode().to_string();
        p.end_gcode = m.family.end_gcode().to_string();
        Ok(p)
    }

    fn default_port(&self) -> u16 {
        MOONRAKER_PORT
    }
}

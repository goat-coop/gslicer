//! Plain G-code profiles for single-filament Prusa FFF printers.
//!
//! Homing, probing, and motion defaults follow [PrusaSlicer profiles] and the
//! [Buddy firmware command reference]. GSlicer supplies its own collision-aware purge line.
//! PrusaLink uses an authenticated HTTP API. These profiles support file export.
//!
//! [PrusaSlicer profiles]: https://github.com/prusa3d/PrusaSlicer-settings
//! [Buddy firmware command reference]: https://help.prusa3d.com/article/buddy-firmware-specific-g-code-commands_633112

use gslicer_core::{DriverError, PrinterDriver, PrinterModelInfo, PrinterProfile};

struct Model {
    id: &'static str,
    name: &'static str,
    firmware_model: &'static str,
    volume: [f64; 3],
    retract: f64,
    temperature_limits: [i32; 2],
    start: &'static str,
}

// The 8-bit i3 firmware uses G80 for mesh leveling. W makes G28 home without probing.
const I3_START: &str = concat!(
    "M140 S{bed_temp}\nM104 S{hotend_temp}\n",
    "M190 S{bed_temp}\nM109 S{hotend_temp}\n",
    "G28 W\nG80\n",
);

// The MINI runs its complete mesh procedure with a bare G29.
const MINI_START: &str = concat!(
    "M140 S{bed_temp}\nM109 R170\nM190 S{bed_temp}\n",
    "G28\nG29\nM109 S{hotend_temp}\n",
);

// Probe the full bed so the mesh also covers GSlicer's optional bed-edge purge.
// Warm the load-cell nozzle below printing temperature and clean it before meshing.
const LOAD_CELL_START: &str = concat!(
    "M555 X0 Y0 W{bed_width} H{bed_depth}\n",
    "M140 S{bed_temp}\nM109 R170\nM190 S{bed_temp}\n",
    "G28\nG29 P9 X10 Y-4 W32 H4\nG1 Z10 F720\n",
    "G29 P1\nG29 P3.2\nG29 P3.13\nG29 A\n",
    "M109 S{hotend_temp}\n",
);

// The single-tool XL homes XY and Z separately and uses its own front-edge cleaning area.
const XL_START: &str = concat!(
    "M555 X0 Y0 W{bed_width} H{bed_depth}\n",
    "M140 S{bed_temp}\nM109 T0 R170\n",
    "G28 X Y\nG28 Z\nM190 S{bed_temp}\nG29 G\n",
    "G29 P9 X30 Y-7 W32 H7\nG1 Z10 F720\n",
    "G29 P1\nG29 P3.2\nG29 P3.13\nG29 A\n",
    "M109 T0 S{hotend_temp}\n",
);

// Leave Z powered and avoid a fixed park move across the finished part.
const END: &str = "M400\nM83\nG1 E-0.8 F1800\nM104 S0\nM140 S0\nM107\nM84 X Y E\n";

const MODELS: &[Model] = &[
    Model {
        id: "prusa-mk2s",
        name: "Original Prusa i3 MK2S",
        firmware_model: "MK2S",
        volume: [250.0, 210.0, 200.0],
        retract: 0.8,
        temperature_limits: [300, 120],
        start: I3_START,
    },
    Model {
        id: "prusa-mk2.5",
        name: "Original Prusa i3 MK2.5",
        firmware_model: "MK2.5",
        volume: [250.0, 210.0, 200.0],
        retract: 0.8,
        temperature_limits: [300, 120],
        start: I3_START,
    },
    Model {
        id: "prusa-mk2.5s",
        name: "Original Prusa i3 MK2.5S",
        firmware_model: "MK2.5S",
        volume: [250.0, 210.0, 200.0],
        retract: 0.8,
        temperature_limits: [300, 120],
        start: I3_START,
    },
    Model {
        id: "prusa-mk3",
        name: "Original Prusa i3 MK3",
        firmware_model: "MK3",
        volume: [250.0, 210.0, 210.0],
        retract: 0.8,
        temperature_limits: [300, 120],
        start: I3_START,
    },
    Model {
        id: "prusa-mk3s",
        name: "Original Prusa i3 MK3S / MK3S+",
        firmware_model: "MK3S",
        volume: [250.0, 210.0, 210.0],
        retract: 0.8,
        temperature_limits: [300, 120],
        start: I3_START,
    },
    Model {
        id: "prusa-mini",
        name: "Original Prusa MINI / MINI+",
        firmware_model: "MINI",
        volume: [180.0, 180.0, 180.0],
        retract: 3.2,
        temperature_limits: [280, 100],
        start: MINI_START,
    },
    Model {
        id: "prusa-mk4",
        name: "Original Prusa MK4",
        firmware_model: "MK4",
        volume: [250.0, 210.0, 220.0],
        retract: 0.8,
        temperature_limits: [290, 120],
        start: LOAD_CELL_START,
    },
    Model {
        id: "prusa-mk4s",
        name: "Original Prusa MK4S",
        firmware_model: "MK4S",
        volume: [250.0, 210.0, 220.0],
        retract: 0.8,
        temperature_limits: [290, 120],
        start: LOAD_CELL_START,
    },
    Model {
        id: "prusa-mk3.9",
        name: "Original Prusa MK3.9",
        firmware_model: "MK3.9",
        volume: [250.0, 210.0, 220.0],
        retract: 0.8,
        temperature_limits: [290, 120],
        start: LOAD_CELL_START,
    },
    Model {
        id: "prusa-xl",
        name: "Original Prusa XL (single tool)",
        firmware_model: "XL",
        volume: [360.0, 360.0, 360.0],
        retract: 0.8,
        temperature_limits: [290, 120],
        start: XL_START,
    },
];

/// Built-in Prusa driver for exporting single-filament `.gcode` jobs.
///
/// ```
/// use gslicer_core::PrinterDriver;
/// use gslicer_drivers::PrusaDriver;
///
/// let profile = PrusaDriver.create_profile(" PRUSA-MINI ", "", "", "", 0).unwrap();
/// assert_eq!((profile.bed_width, profile.bed_depth, profile.bed_height), (180.0, 180.0, 180.0));
/// assert!(profile.format_start_gcode().contains("G28\nG29\nM109 S205\n"));
/// assert_eq!(profile.file_extension(), ".gcode");
/// assert!(profile.validate());
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct PrusaDriver;

impl PrinterDriver for PrusaDriver {
    fn driver_id(&self) -> &'static str {
        "prusa"
    }

    fn display_name(&self) -> &'static str {
        "Prusa Research"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        MODELS
            .iter()
            .map(|model| {
                let [x, y, z] = model.volume;
                PrinterModelInfo::new(
                    model.id,
                    model.name,
                    self.display_name(),
                    format!("{x}×{y}×{z} mm, single-filament .gcode"),
                    self.default_port(),
                    self.driver_id(),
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
        let model = MODELS
            .iter()
            .find(|model| model.id.eq_ignore_ascii_case(model_id.trim()))
            .ok_or_else(|| DriverError::ModelNotFound(model_id.to_owned()))?;
        let [bed_width, bed_depth, bed_height] = model.volume;
        let [max_hotend_temp, max_bed_temp] = model.temperature_limits;
        Ok(PrinterProfile {
            id: if id.trim().is_empty() {
                model.id
            } else {
                id.trim()
            }
            .into(),
            name: if name.trim().is_empty() {
                model.name
            } else {
                name.trim()
            }
            .into(),
            model: model.id.into(),
            driver_id: self.driver_id().into(),
            bed_width,
            bed_depth,
            bed_height,
            use_g1_for_travel: true,
            relative_extrusion: true,
            default_retract_length: model.retract,
            dialect: "marlin".into(),
            host: host.trim().into(),
            port,
            max_hotend_temp,
            max_bed_temp,
            start_gcode: format!(
                "M862.3 P\"{}\"\nG90\nM83\n{}G1 Z5 F720\nG92 E0\n",
                model.firmware_model, model.start,
            ),
            end_gcode: END.into(),
            ..PrinterProfile::default()
        })
    }
}

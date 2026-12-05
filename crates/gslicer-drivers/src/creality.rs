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
//! - [`Family::KlipperInline`]: Ender-3 V3 KE and Ender-5 Max have no vendor macro; the whole
//!   sequence is inline.
//! - [`Family::Marlin2`]: Ender-3 V3 SE and V2 Neo, inline Marlin 2 start/end.
//! - [`Family::MarlinLegacy`]: Ender-3, Ender-5/6, CR-10 and S1 family, inline Marlin start/end.
//!
//! Each family has a default template. Models whose Orca profile differs (V4 prime line, S1 Plus
//! mesh, Ender-5 Max purge, bed-drop end on Ender-5 Plus/6) carry their own.
//!
//! Network upload (Moonraker on port 7125) is not implemented yet: `supports_network()` is false
//! and profiles use transport `"none"`. See section 6 of `AGENTS.Creality.md`.

use gslicer_core::{DriverError, OriginMode, PrinterDriver, PrinterModelInfo, PrinterProfile};

/// Start/end G-code strategy of a Creality printer generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Klipper with vendor `START_PRINT` / `END_PRINT` macros (K1 family, Hi, Ender-3 V3,
    /// V3 Plus, V4).
    KlipperMacro,
    /// Klipper without vendor macros (Ender-3 V3 KE, Ender-5 Max). Heating and homing order matter.
    KlipperInline,
    /// Marlin 2, 32-bit (Ender-3 V3 SE, V2 Neo).
    Marlin2,
    /// Legacy Marlin 1.x/2.x, 8-bit and early 32-bit (Ender-3, Ender-5, CR-10, Ender-6, S1).
    /// Everything is inline: no macros, no default bed leveling, prime lines along the left edge.
    MarlinLegacy,
}

/// One Creality model: bed size, family, start/end templates and retraction default.
#[derive(Debug, Clone, Copy)]
pub struct CrealityModel {
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub family: Family,
    pub bed_x: f64,
    pub bed_y: f64,
    pub bed_z: f64,
    /// Default retraction length (mm), from the model's Orca profile. Direct drive models use
    /// short retracts.
    pub retract: f64,
    pub max_hotend_temp: i32,
    pub max_bed_temp: i32,
    /// Start G-code template. Most models use their family default; some add leveling or their
    /// own purge line.
    pub start_gcode: &'static str,
    /// End G-code template.
    pub end_gcode: &'static str,
}

/// Moonraker port used by all Klipper-based Creality printers.
pub const MOONRAKER_PORT: u16 = 7125;

// ---------------------------------------------------------------------------------------------
// Start/end templates. Placeholders: `{hotend_temp}`, `{bed_temp}`, `{bed_width}`, `{bed_depth}`.
//
// The emitter writes `M83` after the start G-code but never `G90`, so every template must leave
// the printer in absolute XYZ mode. Purge lines that rely on absolute E (`E15` then `E30`, or
// `E-1` then `E0` to re-prime) set `M82` first, because the printer may still be in `M83` from
// the previous print.
// ---------------------------------------------------------------------------------------------

/// Klipper `START_PRINT` macro start (K1 family, Ender-3 V3, V3 Plus).
///
/// The macro heats, homes and levels, so there is no `G28`, `M190`, `M109` or
/// `BED_MESH_CALIBRATE`. `M140 S0` / `M104 S0` first cancel any preheat the touchscreen started.
pub const KLIPPER_MACRO_START: &str = concat!(
    "M140 S0\n",
    "M104 S0\n",
    "START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}\n",
    "T0\n",
    "M204 S2000\n",
    "M104 S{hotend_temp}\n",
    "G1 Z3 F600\n",
    "G92 E0\n",
    "G1 Z1 F600\n",
);

/// Klipper `END_PRINT` macro end. It cools down, retracts, parks and disables steppers.
pub const KLIPPER_MACRO_END: &str = "END_PRINT\n";

/// Ender-3 V4: `START_PRINT`, then its own prime line along the front edge at `Y-1`.
///
/// Orca computes the feed rates from filament and process settings. They are fixed here from
/// Orca's Ender-3 V4 "Generic PLA" (12 mm³/s: `12 / 0.3 * 60 = F2400`) and the 0.20 mm process
/// (outer wall 200 mm/s × 0.42 × 0.2 = 16.8 mm³/s: `16.8 / 0.15 * 60 = F6720`, a quarter of that
/// is `F1680`). The short alternating-speed segments prime the pressure-advance state.
/// The `G91` wipe drops to the bed and lifts again; Orca leaves the printer in `G91` here, so this
/// template adds the closing `G90`.
///
/// ```
/// use gslicer_drivers::creality::ENDER_3_V4_START;
/// assert!(ENDER_3_V4_START.contains("START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}"));
/// assert!(ENDER_3_V4_START.ends_with("G90\n"));
/// ```
pub const ENDER_3_V4_START: &str = concat!(
    "M140 S0\n",
    "M104 S0\n",
    "START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}\n",
    "T0\n",
    "M104 S{hotend_temp}\n",
    "M204 S2000\n",
    "G1 Z3 F600\n",
    "M83\n",
    "G1 X20 Y-1 F30000\n",
    "G1 Z0.3 F1200\n",
    "G1 X100 E10 F2400\n",
    "G1 X105 E.3742 F1680\n",
    "G1 X110 E.3742 F6720\n",
    "G1 X115 E.3742 F1680\n",
    "G1 X120 E.3742 F6720\n",
    "G1 X125 E.3742 F1680\n",
    "G91\n",
    "G1 X1 Z-0.300\n",
    "G1 X4\n",
    "G92 E0\n",
    "G1 Z1 F1200\n",
    "G90\n",
);

/// Ender-3 V3 KE inline start (no vendor `START_PRINT`).
///
/// The bed must be at temperature before `G28 Z`: Z homing uses the bed sensor and a cold bed
/// gives a wrong Z offset. The purge starts at X-2, outside the bed; the printer allows it, so
/// start-gcode moves are not clipped to the bed. Orca's two purge lines are `E15` each without
/// an extrusion mode; `M83` makes both lines extrude 15 mm.
pub const ENDER_3_V3_KE_START: &str = concat!(
    "SET_GCODE_VARIABLE MACRO=PRINTER_PARAM VARIABLE=fan0_min VALUE=30\n",
    "SET_VELOCITY_LIMIT ACCEL_TO_DECEL=2500\n",
    "M220 S100\n",
    "M221 S100\n",
    "G90\n",
    "M83\n",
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
);

/// Ender-3 V3 KE end. Z stays powered (`M84 X Y E`) so the gantry does not drop onto the print.
pub const ENDER_3_V3_KE_END: &str = concat!(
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
);

/// Ender-5 Max inline start (Klipper, no vendor macro). Homes before heating, as Orca does.
/// Purge runs at X-1 from Y120 to Y245, outside the bed on the left edge. Absolute E (`M82`):
/// the lines extrude 7 then 8 mm, and `E-1` / `E0` retract and re-prime.
pub const ENDER_5_MAX_START: &str = concat!(
    "M220 S100\n",
    "M221 S100\n",
    "G90\n",
    "M140 S{bed_temp}\n",
    "G28\n",
    "M82\n",
    "G92 E0\n",
    "G1 Z2.0 F3000\n",
    "M104 S{hotend_temp}\n",
    "G1 X-1.0 Y120 Z0.28 F5000.0\n",
    "M190 S{bed_temp}\n",
    "M109 S{hotend_temp}\n",
    "G1 X-1.0 Y245.0 Z0.28 F1500.0 E7\n",
    "G1 X-0.6 Y245.0 Z0.28 F5000.0\n",
    "G1 X-0.6 Y120 Z0.28 F1500.0 E15\n",
    "G92 E0\n",
    "G1 E-1.0 F1800\n",
    "G1 Z2.0 F3000\n",
    "G1 E0 F1800\n",
);

/// Ender-5 Max end: retract, raise, present at the back-right corner (X395 Y395).
pub const ENDER_5_MAX_END: &str = concat!(
    "G91\n",
    "G1 E-2 F2700\n",
    "G1 E-2 Z0.2 F2400\n",
    "G1 Z5\n",
    "G90\n",
    "G1 X395 Y395 F6000\n",
    "M106 S0\n",
    "M104 S0\n",
    "M140 S0\n",
    "M84 X Y E\n",
);

/// Ender-3 V3 SE start (Marlin 2). Heats before homing. Purge at X-2.1, outside the bed.
/// Absolute E (`M82`): the lines extrude 15 then 15 mm, and `E-1` / `E0` retract and re-prime.
pub const ENDER_3_V3_SE_START: &str = concat!(
    "M220 S100\n",
    "M221 S100\n",
    "G90\n",
    "M82\n",
    "M104 S{hotend_temp}\n",
    "M190 S{bed_temp}\n",
    "G28\n",
    "G92 E0\n",
    "G1 Z2.0 F3000\n",
    "G1 X-2.1 Y20 Z0.28 F5000.0\n",
    "M109 S{hotend_temp}\n",
    "G1 X-2.1 Y145.0 Z0.28 F1500.0 E15\n",
    "G1 X-2.4 Y145.0 Z0.28 F5000.0\n",
    "G1 X-2.4 Y20 Z0.28 F1500.0 E30\n",
    "G92 E0\n",
    "G1 E-1.0 F1800\n",
    "G1 Z2.0 F3000\n",
    "G1 E0 F1800\n",
);

/// Ender-3 V3 SE end. The `G91` block raises Z by 10.2 mm; Marlin's software endstops clamp it
/// near the top of the build volume. Z stays powered.
pub const ENDER_3_V3_SE_END: &str = concat!(
    "G91\n",
    "G1 E-2 F2700\n",
    "G1 E-2 Z0.2 F2400\n",
    "G1 X5 Y5 F3000\n",
    "G1 Z10\n",
    "G90\n",
    "G1 X0 Y{bed_depth} F3000\n",
    "M106 S0\n",
    "M104 S0\n",
    "M140 S0\n",
    "M84 X Y E\n",
);

/// Ender-3 V2 Neo start (Marlin 2 with CR Touch). `G29` probes a mesh and `M420 S1` turns the
/// stored mesh on. Purge at X10.1, inside the bed. Absolute E (`M82`) as in the V3 SE start.
///
/// ```
/// use gslicer_drivers::creality::ENDER_3_V2_NEO_START;
/// let g = ENDER_3_V2_NEO_START;
/// assert!(g.find("G28").unwrap() < g.find("G29").unwrap());
/// assert!(g.find("G29").unwrap() < g.find("M420 S1").unwrap());
/// ```
pub const ENDER_3_V2_NEO_START: &str = concat!(
    "M220 S100\n",
    "M221 S100\n",
    "G90\n",
    "M140 S{bed_temp}\n",
    "M104 S{hotend_temp}\n",
    "G28\n",
    "G29\n",
    "M420 S1\n",
    "M82\n",
    "G92 E0\n",
    "G1 Z2.0 F3000\n",
    "G1 X10.1 Y20 Z0.28 F5000.0\n",
    "M190 S{bed_temp}\n",
    "M109 S{hotend_temp}\n",
    "G1 X10.1 Y145.0 Z0.28 F1500.0 E15\n",
    "G1 X10.4 Y145.0 Z0.28 F5000.0\n",
    "G1 X10.4 Y20 Z0.28 F1500.0 E30\n",
    "G92 E0\n",
    "G1 E-1.0 F1800\n",
    "G1 Z2.0 F3000\n",
    "G1 E0 F1800\n",
);

/// Ender-3 V2 Neo end. Same as the V3 SE end, but Orca presents the print at X0 Y0.
pub const ENDER_3_V2_NEO_END: &str = concat!(
    "G91\n",
    "G1 E-2 F2700\n",
    "G1 E-2 Z0.2 F2400\n",
    "G1 X5 Y5 F3000\n",
    "G1 Z10\n",
    "G90\n",
    "G1 X0 Y0 F3000\n",
    "M106 S0\n",
    "M104 S0\n",
    "M140 S0\n",
    "M84 X Y E\n",
);

/// Legacy Marlin start (Ender-3, 3 Pro, 3 V2, 3 S1, Ender-5, 5 Pro, 5S, 5 Plus, Ender-6, CR-10).
///
/// Orca and PrusaSlicer agree on this sequence. The low nozzle temp and the 10 s wait avoid
/// oozing while homing. Prime lines at X2.0 and X2.3 run along the left edge. `G92 E0` before
/// each line makes them extrude 10 mm in either E mode.
pub const MARLIN_LEGACY_START: &str = concat!(
    "G90\n",
    "M83\n",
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
);

/// S1-generation start (Ender-3 S1 Pro, Ender-5 S1). Same as [`MARLIN_LEGACY_START`] but the
/// nozzle warm-up starts first and the wait is 30 s.
pub const MARLIN_S1_START: &str = concat!(
    "G90\n",
    "M83\n",
    "M104 S150\n",
    "M140 S{bed_temp}\n",
    "G4 S30\n",
    "G28\n",
    "G1 Z50 F240\n",
    "G1 X2.0 Y10 F3000\n",
    "M104 S{hotend_temp}\n",
    "M190 S{bed_temp}\n",
    "M109 S{hotend_temp}\n",
    "G1 Z0.28 F240\n",
    "G92 E0\n",
    "G1 X2.0 Y140 E10 F1500\n",
    "G1 X2.3 Y140 F5000\n",
    "G92 E0\n",
    "G1 X2.3 Y10 E10 F1200\n",
    "G92 E0\n",
);

/// Ender-3 S1 Plus start: [`MARLIN_S1_START`] plus `M420 S1` after `G28`. `G28` turns bed
/// leveling off in Marlin, so the stored mesh must be switched back on.
///
/// ```
/// use gslicer_drivers::creality::ENDER_3_S1_PLUS_START;
/// assert!(ENDER_3_S1_PLUS_START.contains("G28\nM420 S1\n"));
/// ```
pub const ENDER_3_S1_PLUS_START: &str = concat!(
    "G90\n",
    "M83\n",
    "M104 S150\n",
    "M140 S{bed_temp}\n",
    "G4 S30\n",
    "G28\n",
    "M420 S1\n",
    "G1 Z50 F240\n",
    "G1 X2.0 Y10 F3000\n",
    "M104 S{hotend_temp}\n",
    "M190 S{bed_temp}\n",
    "M109 S{hotend_temp}\n",
    "G1 Z0.28 F240\n",
    "G92 E0\n",
    "G1 X2.0 Y140 E10 F1500\n",
    "G1 X2.3 Y140 F5000\n",
    "G92 E0\n",
    "G1 X2.3 Y10 E10 F1200\n",
    "G92 E0\n",
);

/// Legacy Marlin end: retract, raise Z, present the print at the back, heaters off.
/// Z stays powered (`M84 X Y E`). On moving-bed printers (Ender-5) the Z raise moves the bed away.
pub const MARLIN_LEGACY_END: &str = concat!(
    "G91\n",
    "G1 E-2 F2700\n",
    "G1 Z10 F600\n",
    "G90\n",
    "G1 X5 Y{bed_depth} F3000\n",
    "M140 S0\n",
    "M104 S0\n",
    "M107\n",
    "M84 X Y E\n",
);

/// Ender-5 Plus and Ender-6 end. The bed drops in Z on these machines, so presenting at the back
/// is pointless; Orca parks the head at X50 Y50 instead. Orca then lowers the bed to the bottom
/// using `max_layer_z`, which GSlicer templates do not have, so only the relative raise is kept.
pub const MARLIN_BED_DROP_END: &str = concat!(
    "G91\n",
    "G1 E-2 F2700\n",
    "G1 Z10 F600\n",
    "G90\n",
    "G1 X50 Y50 F3000\n",
    "M140 S0\n",
    "M104 S0\n",
    "M107\n",
    "M84 X Y E\n",
);

/// Fills in the fields shared by most models: family default templates and Creality's usual
/// temperature limits for that family.
const fn model(
    model_id: &'static str,
    display_name: &'static str,
    description: &'static str,
    family: Family,
    bed: (f64, f64, f64),
    retract: f64,
) -> CrealityModel {
    let max_hotend_temp = match family {
        Family::KlipperMacro | Family::KlipperInline => 300,
        Family::Marlin2 | Family::MarlinLegacy => 260,
    };
    CrealityModel {
        model_id,
        display_name,
        description,
        family,
        bed_x: bed.0,
        bed_y: bed.1,
        bed_z: bed.2,
        retract,
        max_hotend_temp,
        max_bed_temp: 100,
        start_gcode: family.start_gcode(),
        end_gcode: family.end_gcode(),
    }
}

/// Replaces the start and end templates of a model built with [`model`].
const fn with_gcode(m: CrealityModel, start: &'static str, end: &'static str) -> CrealityModel {
    CrealityModel {
        start_gcode: start,
        end_gcode: end,
        ..m
    }
}

/// Built-in Creality models. Beds, heights and retraction come from OrcaSlicer's Creality
/// machine profiles (see `AGENTS.Creality.md`).
///
/// Every template must leave the printer in absolute XYZ mode, because the emitter never sends
/// `G90` and the print body uses absolute coordinates:
///
/// ```
/// use gslicer_drivers::creality::MODELS;
/// for m in MODELS {
///     for g in [m.start_gcode, m.end_gcode] {
///         let last_mode = g.lines().filter(|l| *l == "G90" || *l == "G91").last();
///         assert_ne!(last_mode, Some("G91"), "{} leaves G91 active", m.model_id);
///     }
/// }
/// ```
pub const MODELS: &[CrealityModel] = &[
    model(
        "creality-k1",
        "Creality K1",
        "220x220x250 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (220.0, 220.0, 250.0),
        0.8,
    ),
    model(
        "creality-k1c",
        "Creality K1C",
        "220x220x250 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (220.0, 220.0, 250.0),
        0.8,
    ),
    model(
        "creality-k1-max",
        "Creality K1 Max",
        "300x300x300 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (300.0, 300.0, 300.0),
        0.8,
    ),
    model(
        "creality-hi",
        "Creality Hi",
        "260x260x300 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (260.0, 260.0, 300.0),
        0.8,
    ),
    // --- Ender-3 V3 / V4 generation (Klipper) ---
    model(
        "creality-ender-3-v3",
        "Creality Ender-3 V3",
        "220x220x250 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (220.0, 220.0, 250.0),
        0.6,
    ),
    model(
        "creality-ender-3-v3-plus",
        "Creality Ender-3 V3 Plus",
        "300x300x330 mm, Klipper, START_PRINT macro",
        Family::KlipperMacro,
        (300.0, 300.0, 330.0),
        0.6,
    ),
    model(
        "creality-ender-3-v3-ke",
        "Creality Ender-3 V3 KE",
        "220x220x245 mm, Klipper, inline start (no START_PRINT)",
        Family::KlipperInline,
        (220.0, 220.0, 245.0),
        0.5,
    ),
    with_gcode(
        model(
            "creality-ender-3-v4",
            "Creality Ender-3 V4",
            "220x220x235 mm, Klipper, START_PRINT macro + front prime line",
            Family::KlipperMacro,
            (220.0, 220.0, 235.0),
            0.8,
        ),
        ENDER_3_V4_START,
        KLIPPER_MACRO_END,
    ),
    // --- Marlin 2, 32-bit ---
    model(
        "creality-ender-3-v3-se",
        "Creality Ender-3 V3 SE",
        "220x220x250 mm, Marlin 2, direct drive",
        Family::Marlin2,
        (220.0, 220.0, 250.0),
        1.2,
    ),
    // Orca says 0..220; PrusaSlicer says 5..215. GSlicer has no bed offset, so this follows Orca.
    // The purge line at X10.1 stays clear of the disputed strip either way.
    with_gcode(
        model(
            "creality-ender-3-v2-neo",
            "Creality Ender-3 V2 Neo",
            "220x220x250 mm, Marlin 2, CR Touch mesh (G29)",
            Family::Marlin2,
            (220.0, 220.0, 250.0),
            5.0,
        ),
        ENDER_3_V2_NEO_START,
        ENDER_3_V2_NEO_END,
    ),
    // --- Legacy Marlin: Ender-3 family ---
    model(
        "creality-ender-3",
        "Creality Ender-3",
        "220x220x250 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (220.0, 220.0, 250.0),
        4.0,
    ),
    model(
        "creality-ender-3-pro",
        "Creality Ender-3 Pro",
        "220x220x250 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (220.0, 220.0, 250.0),
        4.0,
    ),
    model(
        "creality-ender-3-v2",
        "Creality Ender-3 V2",
        "220x220x250 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (220.0, 220.0, 250.0),
        5.0,
    ),
    model(
        "creality-ender-3-s1",
        "Creality Ender-3 S1",
        "220x220x270 mm, Marlin, direct drive",
        Family::MarlinLegacy,
        (220.0, 220.0, 270.0),
        1.0,
    ),
    with_gcode(
        model(
            "creality-ender-3-s1-pro",
            "Creality Ender-3 S1 Pro",
            "220x220x270 mm, Marlin, direct drive",
            Family::MarlinLegacy,
            (220.0, 220.0, 270.0),
            0.8,
        ),
        MARLIN_S1_START,
        MARLIN_LEGACY_END,
    ),
    with_gcode(
        model(
            "creality-ender-3-s1-plus",
            "Creality Ender-3 S1 Plus",
            "300x300x300 mm, Marlin, direct drive, stored mesh (M420 S1)",
            Family::MarlinLegacy,
            (300.0, 300.0, 300.0),
            0.4,
        ),
        ENDER_3_S1_PLUS_START,
        MARLIN_LEGACY_END,
    ),
    // --- Legacy Marlin: Ender-5 / Ender-6 (bed moves in Z) ---
    model(
        "creality-ender-5",
        "Creality Ender-5",
        "220x220x300 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (220.0, 220.0, 300.0),
        6.0,
    ),
    model(
        "creality-ender-5-pro",
        "Creality Ender-5 Pro",
        "220x220x300 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (220.0, 220.0, 300.0),
        5.0,
    ),
    model(
        "creality-ender-5s",
        "Creality Ender-5S",
        "220x220x300 mm, Marlin",
        Family::MarlinLegacy,
        (220.0, 220.0, 300.0),
        2.0,
    ),
    with_gcode(
        model(
            "creality-ender-5-s1",
            "Creality Ender-5 S1",
            "220x220x300 mm, Marlin, direct drive",
            Family::MarlinLegacy,
            (220.0, 220.0, 300.0),
            2.0,
        ),
        MARLIN_S1_START,
        MARLIN_LEGACY_END,
    ),
    with_gcode(
        model(
            "creality-ender-5-plus",
            "Creality Ender-5 Plus",
            "350x350x400 mm, Marlin",
            Family::MarlinLegacy,
            (350.0, 350.0, 400.0),
            1.0,
        ),
        MARLIN_LEGACY_START,
        MARLIN_BED_DROP_END,
    ),
    with_gcode(
        model(
            "creality-ender-5-max",
            "Creality Ender-5 Max",
            "400x400x400 mm, Klipper, inline start (no START_PRINT)",
            Family::KlipperInline,
            (400.0, 400.0, 400.0),
            0.8,
        ),
        ENDER_5_MAX_START,
        ENDER_5_MAX_END,
    ),
    with_gcode(
        model(
            "creality-ender-6",
            "Creality Ender-6",
            "250x250x400 mm, Marlin, Bowden",
            Family::MarlinLegacy,
            (250.0, 250.0, 400.0),
            5.0,
        ),
        MARLIN_LEGACY_START,
        MARLIN_BED_DROP_END,
    ),
    // --- Legacy Marlin: CR-10 ---
    model(
        "creality-cr-10-v2",
        "Creality CR-10 V2",
        "300x300x400 mm, Marlin, Bowden",
        Family::MarlinLegacy,
        (300.0, 300.0, 400.0),
        5.0,
    ),
    model(
        "creality-cr-10-v3",
        "Creality CR-10 V3",
        "300x300x400 mm, Marlin, direct drive",
        Family::MarlinLegacy,
        (300.0, 300.0, 400.0),
        1.2,
    ),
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
    /// Default start G-code template for this family (placeholders: `{hotend_temp}`,
    /// `{bed_temp}`). A model may override it in [`CrealityModel::start_gcode`].
    ///
    /// Macro family: the macro heats, homes and levels, so the template emits no `G28`, `M190`,
    /// `M109` or `BED_MESH_CALIBRATE`.
    ///
    /// ```
    /// use gslicer_drivers::creality::Family;
    /// let g = Family::KlipperMacro.start_gcode();
    /// assert!(g.contains("START_PRINT EXTRUDER_TEMP={hotend_temp} BED_TEMP={bed_temp}"));
    /// assert!(!g.contains("G28") && !g.contains("M190") && !g.contains("M109"));
    /// ```
    pub const fn start_gcode(self) -> &'static str {
        match self {
            Family::KlipperMacro => KLIPPER_MACRO_START,
            Family::KlipperInline => ENDER_3_V3_KE_START,
            Family::Marlin2 => ENDER_3_V3_SE_START,
            Family::MarlinLegacy => MARLIN_LEGACY_START,
        }
    }

    /// Default end G-code template for this family (placeholders: `{bed_width}`, `{bed_depth}`).
    ///
    /// The inline and Marlin templates keep Z powered (`M84 X Y E`) so the gantry does not drop
    /// onto the print.
    ///
    /// ```
    /// use gslicer_drivers::creality::Family;
    /// assert!(Family::KlipperMacro.end_gcode().contains("END_PRINT"));
    /// assert!(Family::KlipperInline.end_gcode().contains("M84 X Y E"));
    /// ```
    pub const fn end_gcode(self) -> &'static str {
        match self {
            Family::KlipperMacro => KLIPPER_MACRO_END,
            Family::KlipperInline => ENDER_3_V3_KE_END,
            Family::Marlin2 => ENDER_3_V3_SE_END,
            Family::MarlinLegacy => MARLIN_LEGACY_END,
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
///
/// // Every Ender model with an Orca profile is listed.
/// for id in [
///     "creality-ender-3", "creality-ender-3-pro", "creality-ender-3-v2",
///     "creality-ender-3-v2-neo", "creality-ender-3-s1", "creality-ender-3-s1-pro",
///     "creality-ender-3-s1-plus", "creality-ender-3-v3", "creality-ender-3-v3-se",
///     "creality-ender-3-v3-ke", "creality-ender-3-v3-plus", "creality-ender-3-v4",
///     "creality-ender-5", "creality-ender-5-pro", "creality-ender-5s", "creality-ender-5-s1",
///     "creality-ender-5-plus", "creality-ender-5-max", "creality-ender-6",
/// ] {
///     assert!(drv.supports_model(id), "{id}");
/// }
/// let max = drv.create_profile("creality-ender-5-max", "", "", "", 0).unwrap();
/// assert_eq!((max.bed_width, max.dialect.as_str()), (400.0, "klipper"));
/// assert!(max.format_start_gcode().contains("M109 S220"));
/// assert!(max.format_end_gcode().contains("G1 X395 Y395"));
/// let neo = drv.create_profile("creality-ender-3-v2-neo", "", "", "", 0).unwrap();
/// assert_eq!(neo.dialect, "marlin2");
/// assert!(neo.format_start_gcode().contains("G29\nM420 S1\n"));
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
        p.start_gcode = m.start_gcode.to_string();
        p.end_gcode = m.end_gcode.to_string();
        Ok(p)
    }

    fn default_port(&self) -> u16 {
        MOONRAKER_PORT
    }
}

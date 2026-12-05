//! Elegoo printer driver (Neptune Marlin, Neptune 4 / OrangeStorm Giga Klipper, and Centauri,
//! `.gcode` output).
//!
//! Sources: `AGENTS.Elegoo.md` for the families, bed sizes and protocols, and OrcaSlicer's
//! Elegoo machine profiles (maintained by Elegoo, dated 2024–2026) for the start/end G-code.
//! Where the two disagree on G-code, the Orca profile wins, because it is what Elegoo ships.
//! Nothing here is tested on hardware yet.
//!
//! The printer **family** picks the start/end sequence:
//!
//! - [`Family::Neptune2`]: Neptune 2, 2S, X and 3. Marlin, `M420 S1` after `G28`.
//! - [`Family::Neptune2D`]: Neptune 2D. Same as Neptune 2, plus filament load/unload for the
//!   shared nozzle.
//! - [`Family::Neptune3`]: Neptune 3 Pro, 3 Plus, 3 Max. Marlin, retract-and-lift end.
//! - [`Family::Neptune4`]: Neptune 4, 4 Pro, 4 Plus, 4 Max. Klipper, inline start.
//! - [`Family::Giga`]: OrangeStorm Giga. Klipper with a 4-zone bed (`M140 T0..T3`).
//! - [`Family::Centauri`] and [`Family::CentauriCarbon`]: Elegoo's Klipper derivative,
//!   inline start with nozzle cleaning (`M729`) and a front prime line.
//!
//! Every template starts with the bed heated in its family's order, ends with heaters off, and
//! leaves the printer in absolute XYZ (`G90`), because the emitter never sends `G90`.
//!
//! **Klipper raises:** Klipper aborts with "Move out of range" if a move passes the Z limit,
//! while Marlin clamps it at the soft endstop. Templates cannot read the print height, so Klipper
//! end templates raise to an absolute Z at the build height (always at or above the print), and
//! Marlin end templates use a relative raise.
//!
//! Network upload is not implemented: Moonraker (`:7125`) on Neptune 4 / Giga and SDCP 3.0
//! (`:3030`) on Centauri. `supports_network()` is false and profiles use transport `"none"`.
//! ColPic (`;simage:` / `;gimage:`) thumbnails for the Neptune touchscreens are not generated.

use gslicer_core::{DriverError, OriginMode, PrinterDriver, PrinterModelInfo, PrinterProfile};

/// Start/end G-code strategy of an Elegoo printer family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Neptune 2, 2S, X, 3: Marlin, front purge line, present the print at the back.
    Neptune2,
    /// Neptune 2D: two filaments into one nozzle. The end unloads 80 mm so the next print can
    /// pick either filament; the start loads 90 mm back.
    Neptune2D,
    /// Neptune 3 Pro, 3 Plus, 3 Max: Marlin, direct drive, retract 5 mm and lift at the end.
    Neptune3,
    /// Neptune 4 series: Elegoo Klipper + Moonraker, inline start (no `PRINT_START` macro).
    Neptune4,
    /// OrangeStorm Giga: Klipper, 800 × 800 mm bed in four zones.
    Giga,
    /// Centauri: Elegoo OS (closed Klipper derivative), SDCP 3.0.
    Centauri,
    /// Centauri Carbon: as Centauri, plus `M6211` filament setup and `M749` in the end.
    CentauriCarbon,
}

/// Firmware generation, which decides dialect and network port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generation {
    /// Marlin on ZNP / Robin Nano boards. USB serial and SD card only.
    Marlin,
    /// Elegoo Klipper + Moonraker on port 7125.
    Klipper,
    /// Elegoo OS with SDCP 3.0 on port 3030.
    Sdcp,
}

/// Moonraker port on Neptune 4 series and OrangeStorm Giga.
pub const MOONRAKER_PORT: u16 = 7125;

/// SDCP 3.0 WebSocket and upload port on Centauri printers.
pub const SDCP_PORT: u16 = 3030;

impl Family {
    /// Firmware generation of this family.
    ///
    /// ```
    /// use gslicer_drivers::elegoo::{Family, Generation};
    /// assert_eq!(Family::Neptune3.generation(), Generation::Marlin);
    /// assert_eq!(Family::Giga.generation(), Generation::Klipper);
    /// assert_eq!(Family::CentauriCarbon.generation(), Generation::Sdcp);
    /// ```
    pub fn generation(self) -> Generation {
        match self {
            Family::Neptune2 | Family::Neptune2D | Family::Neptune3 => Generation::Marlin,
            Family::Neptune4 | Family::Giga => Generation::Klipper,
            Family::Centauri | Family::CentauriCarbon => Generation::Sdcp,
        }
    }
}

impl Generation {
    /// Slicer dialect name stored in `PrinterProfile::dialect`.
    ///
    /// ```
    /// use gslicer_drivers::elegoo::Generation;
    /// assert_eq!(Generation::Marlin.dialect(), "marlin");
    /// assert_eq!(Generation::Sdcp.dialect(), "klipper");
    /// ```
    pub fn dialect(self) -> &'static str {
        match self {
            Generation::Marlin => "marlin",
            Generation::Klipper | Generation::Sdcp => "klipper",
        }
    }

    /// Network port of the printer's API, or 0 when it has none.
    ///
    /// ```
    /// use gslicer_drivers::elegoo::Generation;
    /// assert_eq!(Generation::Marlin.port(), 0);
    /// assert_eq!(Generation::Klipper.port(), 7125);
    /// assert_eq!(Generation::Sdcp.port(), 3030);
    /// ```
    pub fn port(self) -> u16 {
        match self {
            Generation::Marlin => 0,
            Generation::Klipper => MOONRAKER_PORT,
            Generation::Sdcp => SDCP_PORT,
        }
    }
}

/// One Elegoo model: bed size, family and retraction default.
#[derive(Debug, Clone, Copy)]
pub struct ElegooModel {
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub family: Family,
    pub bed_x: f64,
    pub bed_y: f64,
    pub bed_z: f64,
    /// Default retraction length (mm), from the model's Orca profile.
    pub retract: f64,
    pub max_hotend_temp: i32,
    pub max_bed_temp: i32,
}

/// Fills in the temperature limits for a model. Klipper and Centauri hotends are rated to 300 °C;
/// the Marlin Neptunes use 260 °C (PTFE-lined on the older models).
const fn model(
    model_id: &'static str,
    display_name: &'static str,
    description: &'static str,
    family: Family,
    bed: (f64, f64, f64),
    retract: f64,
) -> ElegooModel {
    let max_hotend_temp = match family {
        Family::Neptune2 | Family::Neptune2D | Family::Neptune3 => 260,
        _ => 300,
    };
    ElegooModel {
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
    }
}

/// Built-in Elegoo models.
///
/// Bed sizes are Elegoo's published build volumes from section 2 of `AGENTS.Elegoo.md`. Orca's
/// Elegoo profiles allow 5–15 mm more per axis (for example Neptune 3 Pro `230` instead of `225`,
/// Giga `810 × 805 × 1010`). The smaller published size is used until the larger area is checked
/// on a printer. Retraction lengths come from the Orca profiles.
///
/// ```
/// use gslicer_drivers::elegoo::MODELS;
/// // Every model's G-code leaves the printer in absolute XYZ, since the emitter never sends G90.
/// for m in MODELS {
///     for g in [m.start_gcode(), m.end_gcode()] {
///         let last_mode = g.lines().filter(|l| *l == "G90" || *l == "G91").last();
///         assert_ne!(last_mode, Some("G91"), "{} leaves G91 active", m.model_id);
///     }
/// }
/// ```
pub const MODELS: &[ElegooModel] = &[
    // --- Gen A: Marlin ---
    model(
        "elegoo-neptune-2",
        "Elegoo Neptune 2",
        "220x220x250 mm, Marlin, Bowden",
        Family::Neptune2,
        (220.0, 220.0, 250.0),
        5.0,
    ),
    model(
        "elegoo-neptune-2s",
        "Elegoo Neptune 2S",
        "220x220x250 mm, Marlin, Bowden",
        Family::Neptune2,
        (220.0, 220.0, 250.0),
        5.0,
    ),
    model(
        "elegoo-neptune-2d",
        "Elegoo Neptune 2D",
        "220x220x250 mm, Marlin, two filaments into one nozzle",
        Family::Neptune2D,
        (220.0, 220.0, 250.0),
        5.0,
    ),
    model(
        "elegoo-neptune-x",
        "Elegoo Neptune X",
        "220x220x300 mm, Marlin, Bowden",
        Family::Neptune2,
        (220.0, 220.0, 300.0),
        5.0,
    ),
    model(
        "elegoo-neptune-3",
        "Elegoo Neptune 3",
        "220x220x280 mm, Marlin, Bowden",
        Family::Neptune2,
        (220.0, 220.0, 280.0),
        5.0,
    ),
    model(
        "elegoo-neptune-3-pro",
        "Elegoo Neptune 3 Pro",
        "225x225x280 mm, Marlin, direct drive",
        Family::Neptune3,
        (225.0, 225.0, 280.0),
        1.5,
    ),
    model(
        "elegoo-neptune-3-plus",
        "Elegoo Neptune 3 Plus",
        "320x320x400 mm, Marlin, direct drive",
        Family::Neptune3,
        (320.0, 320.0, 400.0),
        1.5,
    ),
    model(
        "elegoo-neptune-3-max",
        "Elegoo Neptune 3 Max",
        "420x420x500 mm, Marlin, direct drive",
        Family::Neptune3,
        (420.0, 420.0, 500.0),
        1.5,
    ),
    // --- Gen B: Klipper + Moonraker ---
    model(
        "elegoo-neptune-4",
        "Elegoo Neptune 4",
        "225x225x265 mm, Klipper, Moonraker",
        Family::Neptune4,
        (225.0, 225.0, 265.0),
        0.8,
    ),
    model(
        "elegoo-neptune-4-pro",
        "Elegoo Neptune 4 Pro",
        "225x225x265 mm, Klipper, Moonraker, 2-zone bed",
        Family::Neptune4,
        (225.0, 225.0, 265.0),
        0.8,
    ),
    model(
        "elegoo-neptune-4-plus",
        "Elegoo Neptune 4 Plus",
        "320x320x385 mm, Klipper, Moonraker",
        Family::Neptune4,
        (320.0, 320.0, 385.0),
        0.8,
    ),
    model(
        "elegoo-neptune-4-max",
        "Elegoo Neptune 4 Max",
        "420x420x480 mm, Klipper, Moonraker",
        Family::Neptune4,
        (420.0, 420.0, 480.0),
        0.8,
    ),
    model(
        "elegoo-orangestorm-giga",
        "Elegoo OrangeStorm Giga",
        "800x800x1000 mm, Klipper, Moonraker, 4-zone bed",
        Family::Giga,
        (800.0, 800.0, 1000.0),
        0.8,
    ),
    // --- Gen C: Elegoo OS / SDCP 3.0 ---
    model(
        "elegoo-centauri",
        "Elegoo Centauri",
        "256x256x256 mm, CoreXY, SDCP 3.0",
        Family::Centauri,
        (256.0, 256.0, 256.0),
        0.8,
    ),
    model(
        "elegoo-centauri-carbon",
        "Elegoo Centauri Carbon",
        "256x256x256 mm, CoreXY, SDCP 3.0",
        Family::CentauriCarbon,
        (256.0, 256.0, 256.0),
        0.8,
    ),
];

/// Returns the model record for `model_id` (case-insensitive).
///
/// ```
/// use gslicer_drivers::elegoo::find_model;
/// assert_eq!(find_model("ELEGOO-NEPTUNE-4-PRO").unwrap().bed_x, 225.0);
/// assert!(find_model("nope").is_none());
/// ```
pub fn find_model(model_id: &str) -> Option<&'static ElegooModel> {
    let clean = model_id.trim();
    MODELS
        .iter()
        .find(|m| m.model_id.eq_ignore_ascii_case(clean))
}

/// Formats a coordinate without a trailing `.0` (`110` and `117.5`).
fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Neptune front purge line, shared by the Marlin and Klipper Neptunes and the Giga.
///
/// One 100 mm line along the front edge at `Y0.5`, centered on `center_x`, extruding 30 mm at
/// Z0.4. Then a small lift and a 3 mm move back so the nozzle leaves the line cleanly.
/// `G92 E0` first, so the line extrudes 30 mm in either E mode.
fn neptune_purge(center_x: f64) -> String {
    format!(
        concat!(
            "G1 Z0.4 F300\n",
            "M109 S{{hotend_temp}}\n",
            "G92 E0\n",
            "G1 X{end} E30 F400\n",
            "G1 Z0.6 F120\n",
            "G1 X{back} F3000\n",
            "G92 E0\n",
        ),
        end = mm(center_x + 50.0),
        back = mm(center_x + 47.0),
    )
}

impl ElegooModel {
    /// Start G-code template (placeholders: `{hotend_temp}`, `{bed_temp}`).
    ///
    /// Marlin Neptunes: `G28` clears the bed mesh on Elegoo's Marlin, so `M420 S1` must follow
    /// it. The nozzle sits at 140 °C while homing so it does not ooze onto the bed.
    ///
    /// ```
    /// use gslicer_drivers::elegoo::find_model;
    /// let n3 = find_model("elegoo-neptune-3-pro").unwrap().start_gcode();
    /// assert!(n3.contains("G28\nM420 S1\n"));
    /// assert!(n3.find("M190").unwrap() < n3.find("G28").unwrap());
    /// // Purge line centered on the 225 mm bed: 112.5 - 50 to 112.5 + 50.
    /// assert!(n3.contains("G1 X62.5 Y0.5 F6000") && n3.contains("G1 X162.5 E30 F400"));
    ///
    /// let n4 = find_model("elegoo-neptune-4").unwrap().start_gcode();
    /// assert!(!n4.contains("M420"));
    /// ```
    pub fn start_gcode(&self) -> String {
        let cx = self.bed_x * 0.5;
        match self.family {
            Family::Neptune2 | Family::Neptune3 | Family::Neptune4 => {
                // Elegoo's Neptune 3 and 4 profiles add `M400` first; harmless on the others.
                // Klipper loads its stored mesh itself, so only the Marlin models need `M420 S1`.
                let mesh = if self.family == Family::Neptune4 {
                    ""
                } else {
                    "M420 S1\n"
                };
                format!(
                    concat!(
                        "M400\n",
                        "M220 S100\n",
                        "M221 S100\n",
                        "M104 S140\n",
                        "M190 S{{bed_temp}}\n",
                        "G90\n",
                        "G28\n",
                        "{mesh}",
                        "G1 Z10 F300\n",
                        "G1 X{start} Y0.5 F6000\n",
                        "{purge}",
                    ),
                    mesh = mesh,
                    start = mm(cx - 50.0),
                    purge = neptune_purge(cx),
                )
            }
            // Orca loads the 90 mm of filament while the nozzle is still at 140 °C. Marlin's cold
            // extrusion guard (170 °C) would skip that move, so here the load waits for `M109`.
            Family::Neptune2D => format!(
                concat!(
                    "T0\n",
                    "M220 S100\n",
                    "M221 S100\n",
                    "M104 S140\n",
                    "M190 S{{bed_temp}}\n",
                    "G90\n",
                    "M83\n",
                    "G28\n",
                    "M420 S1\n",
                    "G1 Z10 F300\n",
                    "G1 X{start} Y0.5 F6000\n",
                    "M109 S{{hotend_temp}}\n",
                    "G92 E0\n",
                    "G1 E90 F600\n",
                    "{purge}",
                ),
                start = mm(cx - 50.0),
                purge = neptune_purge(cx),
            ),
            // Four bed zones: T0 front-left, T1 front-right, T2 back-right, T3 back-left.
            // All four at once draw about 1.5 kW and can trip a 15 A breaker, so the front pair
            // heats first, then the back pair. The bed warps with temperature, so homing waits
            // until all zones are hot. The purge line sits at 3/4 of X, in zone T1.
            Family::Giga => {
                let px = self.bed_x * 0.75;
                format!(
                    concat!(
                        "M400\n",
                        "M220 S100\n",
                        "M221 S100\n",
                        "M104 S140\n",
                        "M140 S0\n",
                        "M140 T0 S{{bed_temp}}\n",
                        "M140 T1 S{{bed_temp}}\n",
                        "M190 T0 S{{bed_temp}}\n",
                        "M190 T1 S{{bed_temp}}\n",
                        "M140 T2 S{{bed_temp}}\n",
                        "M140 T3 S{{bed_temp}}\n",
                        "M190 T2 S{{bed_temp}}\n",
                        "M190 T3 S{{bed_temp}}\n",
                        "G90\n",
                        "G28\n",
                        "G1 Z10 F300\n",
                        "G1 X{start} Y0.5 F6000\n",
                        "{purge}",
                    ),
                    start = mm(px - 50.0),
                    purge = neptune_purge(px),
                )
            }
            Family::Centauri | Family::CentauriCarbon => centauri_start(self),
        }
    }

    /// End G-code template. Every family turns off both heaters and the part fan.
    ///
    /// ```
    /// use gslicer_drivers::elegoo::find_model;
    /// let n4 = find_model("elegoo-neptune-4").unwrap().end_gcode();
    /// // Klipper: absolute raise to the build height, never a relative move past the limit.
    /// assert!(n4.contains("G1 Z265 F600"));
    /// assert!(n4.contains("M84 X Y E"));
    /// let n2d = find_model("elegoo-neptune-2d").unwrap().end_gcode();
    /// assert!(n2d.contains("G1 E-80 F2000"));
    /// ```
    pub fn end_gcode(&self) -> String {
        let present_y = mm(self.bed_y * 0.8);
        match self.family {
            // Marlin clamps the relative raise at the soft endstop.
            Family::Neptune2 | Family::Neptune2D => {
                let unload = if self.family == Family::Neptune2D {
                    "M83\nG1 E-80 F2000\n"
                } else {
                    ""
                };
                format!(
                    concat!(
                        "G91\n",
                        "G1 Z10 F600\n",
                        "G90\n",
                        "G1 X5 Y{y} F3000\n",
                        "{unload}",
                        "M140 S0\n",
                        "M104 S0\n",
                        "M107\n",
                        "M84 X Y E\n",
                    ),
                    y = present_y,
                    unload = unload,
                )
            }
            Family::Neptune3 => format!(
                concat!(
                    "M83\n",
                    "G1 E-5 F1800\n",
                    "G91\n",
                    "G1 Z50 F600\n",
                    "G90\n",
                    "G1 X10 Y{y} F3000\n",
                    "M106 S0\n",
                    "M104 S0\n",
                    "M140 S0\n",
                    "M84 X Y E\n",
                ),
                y = present_y,
            ),
            // Heaters go off first, so a failed move cannot leave them on.
            Family::Neptune4 => format!(
                concat!(
                    "M106 S0\n",
                    "M104 S0\n",
                    "M140 S0\n",
                    "M83\n",
                    "G92 E0\n",
                    "G1 E-1.5 F1800\n",
                    "G90\n",
                    "G1 Z{z} F600\n",
                    "G1 X10 Y{y} F3000\n",
                    "M84 X Y E\n",
                ),
                z = mm(self.bed_z),
                y = present_y,
            ),
            Family::Giga => format!(
                concat!(
                    "M106 S0\n",
                    "M104 S0\n",
                    "M140 S0\n",
                    "M83\n",
                    "G92 E0\n",
                    "G1 E-5 F1800\n",
                    "G90\n",
                    "G1 Z{z} F600\n",
                    "G1 X30 Y30 F6000\n",
                    "M84 X Y E\n",
                ),
                z = mm(self.bed_z),
            ),
            Family::Centauri | Family::CentauriCarbon => centauri_end(self),
        }
    }
}

/// Centauri / Centauri Carbon start, from Elegoo's Orca profiles (CC dated 2026-04-28).
///
/// Order: home, wipe the nozzle on the rear wiper (`M729`), heat the bed, heat the nozzle, then a
/// prime line along the front-left edge and a pressure-advance pattern along the front edge.
/// The Carbon heats the nozzle before moving to the line and sends `M6211` (Elegoo's filament
/// setup, sent verbatim; its exact meaning is not documented) and `T0`.
///
/// Feed rates are fixed from Orca's "Elegoo PLA" at 21 mm³/s: `21 / 0.5 / 0.3 * 60 = 8400`,
/// clamped to `F6000` for the prime line, with `F1680` (20 %) for the slow PA segments.
fn centauri_start(m: &ElegooModel) -> String {
    let carbon = m.family == Family::CentauriCarbon;
    let cx = m.bed_x * 0.5;
    let mut g = String::from(concat!(
        "M400\n",
        "M220 S100\n",
        "M221 S100\n",
        "M104 S140\n",
        "M140 S{bed_temp}\n",
        "G90\n",
        "M83\n",
        "G28\n",
        "M729\n",
        "M190 S{bed_temp}\n",
    ));
    if carbon {
        g.push_str(concat!(
            "M109 S{hotend_temp}\n",
            "M6211 A1 L200 T0 Q{hotend_temp} R{hotend_temp} S{hotend_temp}\n",
            "T0\n",
        ));
    }
    g.push_str(&format!("G1 X{} Y-1.2 F20000\nG1 Z0.3 F900\n", mm(cx)));
    if !carbon {
        g.push_str("M109 S{hotend_temp}\n");
    }
    // The Carbon's prime line runs at X0; the Centauri's at X-1.2, just off the bed.
    let (edge_x, turn_x) = if carbon { ("0", "0.9") } else { ("-1.2", "-0.5") };
    g.push_str(&format!(
        concat!(
            "G90\n",
            "M83\n",
            "G92 E0\n",
            "G1 F6000\n",
            "G1 X{edge} E10.156\n",
            "G1 Y98.8 E7.934\n",
            "G1 X{turn} Y100 E0.1\n",
            "G1 Y-0.3 E7.934\n",
            "G1 X{p0} E6.284\n",
            "G1 F1680\n",
            "G1 X{p1} E2\n",
            "G1 F8400\n",
            "G1 X{p2} E2\n",
            "G1 F1680\n",
            "G1 X{p3} E2\n",
            "G1 F8400\n",
            "G1 X{p4} E2\n",
            "G1 X{p5} E2\n",
            "G3 I-1 J0 Z0.6 F1200\n",
            "G1 F20000\n",
            "G92 E0\n",
        ),
        edge = edge_x,
        turn = turn_x,
        p0 = mm(cx - 50.0),
        p1 = mm(cx - 30.0),
        p2 = mm(cx - 10.0),
        p3 = mm(cx + 10.0),
        p4 = mm(cx + 30.0),
        p5 = mm(cx + 50.0),
    ));
    g
}

/// Centauri / Centauri Carbon end.
///
/// The bed drops to the build height (`Z256`), then the head parks over the rear chute at
/// `X202 Y250` and moves slowly to `Y264.5`, past the bed edge, to scrape the nozzle. `M106 P2`
/// is the auxiliary fan and `M106 P3` the chamber fan. The Carbon also sends `M749` (Elegoo's
/// profile sends it without comment). Orca lifts with a `G2` arc; here it is a plain lift.
fn centauri_end(m: &ElegooModel) -> String {
    let m749 = if m.family == Family::CentauriCarbon {
        "M749\n"
    } else {
        ""
    };
    format!(
        concat!(
            "M400\n",
            "M140 S0\n",
            "M106 S255\n",
            "M83\n",
            "G92 E0\n",
            "G1 E-0.8 F1800\n",
            "G90\n",
            "G1 Z{z} F20000\n",
            "M204 S5000\n",
            "{m749}",
            "M400\n",
            "G1 X202 F20000\n",
            "M400\n",
            "G1 Y250 F20000\n",
            "G1 Y264.5 F1200\n",
            "M400\n",
            "G92 E0\n",
            "M104 S0\n",
            "M140 S0\n",
            "M106 S0\n",
            "M106 P2 S0\n",
            "M106 P3 S0\n",
            "M84\n",
        ),
        z = mm(m.bed_z),
        m749 = m749,
    )
}

/// Built-in driver for Elegoo FDM printers (`.gcode` output).
///
/// ```
/// use gslicer_core::PrinterDriver;
/// use gslicer_drivers::ElegooDriver;
/// let drv = ElegooDriver;
/// assert_eq!(drv.driver_id(), "elegoo");
/// assert_eq!(drv.supported_models().len(), 15);
///
/// let n3 = drv.create_profile("elegoo-neptune-3-pro", "", "", "", 0).unwrap();
/// assert_eq!(n3.dialect, "marlin");
/// assert!(n3.format_start_gcode().contains("M190 S60"));
/// assert!(n3.format_start_gcode().contains("M109 S220"));
///
/// let cc = drv.create_profile("elegoo-centauri-carbon", "", "", "", 0).unwrap();
/// assert_eq!((cc.bed_width, cc.bed_height), (256.0, 256.0));
/// assert!(cc.relative_extrusion);
/// assert!(cc.format_start_gcode().contains("M6211 A1 L200 T0 Q220 R220 S220"));
///
/// let giga = drv.create_profile("elegoo-orangestorm-giga", "", "", "", 0).unwrap();
/// let g = giga.format_start_gcode();
/// assert!(g.find("M190 T1 S60").unwrap() < g.find("M140 T2 S60").unwrap());
/// assert!(g.find("M190 T3 S60").unwrap() < g.find("G28").unwrap());
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ElegooDriver;

impl ElegooDriver {
    pub const DRIVER_ID: &'static str = "elegoo";
}

impl PrinterDriver for ElegooDriver {
    fn driver_id(&self) -> &'static str {
        Self::DRIVER_ID
    }

    fn display_name(&self) -> &'static str {
        "Elegoo"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        MODELS
            .iter()
            .map(|m| {
                PrinterModelInfo::new(
                    m.model_id,
                    m.display_name,
                    "Elegoo",
                    m.description,
                    m.family.generation().port(),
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
            DriverError::ModelNotFound(format!("Unsupported Elegoo model: {model_id}"))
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
        // Orca's origin is the front-left corner on every Elegoo model.
        p.origin_mode = OriginMode::Corner;
        p.use_g1_for_travel = true;
        p.relative_extrusion = true;
        p.default_retract_length = m.retract;
        p.dialect = m.family.generation().dialect().into();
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
        p.start_gcode = m.start_gcode();
        p.end_gcode = m.end_gcode();
        Ok(p)
    }

    fn default_port(&self) -> u16 {
        MOONRAKER_PORT
    }
}

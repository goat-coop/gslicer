//! Universal 4-layer hardware calibration and stress-test pattern generator.
//!
//! Produces a fast diagnostic print testing five feed speeds (`5, 10, 20, 35, 50 mm/s`),
//! continuous vs. `0.10 mm` micro-segmented extrusion, Bowden retract-and-resume recovery, and
//! `0.10 mm` vs. `0.20 mm` raft peel separation gaps.

use std::fmt::Write;

use crate::gcode::GCodeEmitter;
use crate::geometry::Vec2;
use crate::settings::{AdhesionType, PrinterProfile, SliceSettings};
use crate::slicer::{MoveKind, SliceLayer, ToolpathSegment};

/// Diagnostic calibration print generator for characterizing printer firmware and filament limits.
///
/// ```
/// use gslicer_core::{CalibrationPattern, PrinterProfile, SliceSettings};
/// let profile = PrinterProfile::default();
/// let settings = SliceSettings::default();
/// let layers = CalibrationPattern::generate_layers(&profile, &settings);
/// assert_eq!(layers.len(), 4);
/// let gcode = CalibrationPattern::emit_gcode(&profile, &settings);
/// assert!(gcode.contains("F300"));
/// assert!(gcode.contains("F3000"));
///
/// let diag_layers = CalibrationPattern::generate_extruder_diagnostic_layers(&profile, &settings);
/// assert_eq!(diag_layers.len(), 1);
/// let diag = CalibrationPattern::emit_extruder_diagnostic(&profile, &settings);
/// assert!(diag.contains("; Strip 1:"));
/// assert!(diag.contains("; Strip 6:"));
/// assert!(!diag.contains("E-"));
/// ```
pub struct CalibrationPattern;

const LANE_SPEEDS: [f64; 5] = [5.0, 10.0, 20.0, 35.0, 50.0];
const LANE_LABELS: [&str; 5] = ["5", "10", "20", "35", "50"];
const LANE_YS: [f64; 5] = [23.5, 13.0, 2.5, -8.0, -18.5];
const DIAG_STRIP_YS: [f64; 6] = [25.0, 15.0, 5.0, -5.0, -15.0, -25.0];
const DIAG_STRIP_LABELS: [&str; 6] = ["1", "2", "3", "4", "5", "6"];
const RETRACT_DWELL_MS: [u32; 5] = [0, 100, 200, 350, 500];
const RETRACT_DWELL_LABELS: [&str; 5] = ["0", "100", "200", "350", "500"];
const RETRACT_DWELL_YS: [f64; 5] = [24.0, 12.0, 0.0, -12.0, -24.0];

impl CalibrationPattern {
    /// Generates 4 diagnostic `SliceLayer`s centered on `profile`'s build plate.
    pub fn generate_layers(profile: &PrinterProfile, settings: &SliceSettings) -> Vec<SliceLayer> {
        let first_h = if settings.first_layer_height > 0.0 {
            settings.first_layer_height
        } else {
            0.2
        };
        let layer_h = if settings.layer_height > 0.0 {
            settings.layer_height
        } else {
            0.2
        };
        let z0 = first_h;
        let z1 = z0 + layer_h;
        let z2 = z1 + 0.10 + layer_h;
        let z3 = z1 + 0.20 + layer_h;

        let center = if profile.uses_center_origin() {
            Vec2::new(0.0, 0.0)
        } else {
            Vec2::new(profile.bed_width * 0.5, profile.bed_depth * 0.5)
        };
        let scale = ((profile.bed_width - 8.0) / 88.0)
            .min((profile.bed_depth - 8.0) / 64.0)
            .min(1.0)
            .max(0.25);

        let pt = |lx: f64, ly: f64| Vec2::new(center.x + lx * scale, center.y + ly * scale);
        let first_v = settings.first_layer_speed.max(1.0);

        let mut layers = vec![
            SliceLayer::new(0, z0, first_h),
            SliceLayer::new(1, z1, layer_h),
            SliceLayer::new(2, z2, layer_h),
            SliceLayer::new(3, z3, layer_h),
        ];

        for li in 0..2 {
            let mut cur: Option<Vec2> = None;
            let num_v = if li == 0 { first_v } else { 10.0 };

            // Layer 0 inner prime bar (160mm = ~5.6mm E) inside the glued center area so
            // pressure is stabilized even if the front bed edge lacks glue stick.
            if li == 0 {
                append_poly_path(
                    &mut layers[li].toolpaths,
                    &[
                        pt(-40.0, -34.5),
                        pt(40.0, -34.5),
                        pt(40.0, -33.7),
                        pt(-40.0, -33.7),
                    ],
                    MoveKind::Skirt,
                    first_v,
                    &mut cur,
                );
            }

            // Raft test pads (Pad 1 = 0.10mm gap target, Pad 2 = 0.20mm gap target) at bottom edge.
            append_label_numerals(
                &mut layers[li].toolpaths,
                "1",
                Vec2::new(-42.0, -29.5),
                3.0,
                4.8,
                &pt,
                num_v,
                &mut cur,
            );
            append_raft_pad(
                &mut layers[li].toolpaths,
                -36.0,
                -12.0,
                -30.0,
                -25.0,
                li % 2 == 1,
                &pt,
                first_v,
                &mut cur,
            );

            append_label_numerals(
                &mut layers[li].toolpaths,
                "2",
                Vec2::new(6.0, -29.5),
                3.0,
                4.8,
                &pt,
                num_v,
                &mut cur,
            );
            append_raft_pad(
                &mut layers[li].toolpaths,
                12.0,
                36.0,
                -30.0,
                -25.0,
                li % 2 == 1,
                &pt,
                first_v,
                &mut cur,
            );

            for (idx, (&speed, &label)) in LANE_SPEEDS.iter().zip(LANE_LABELS.iter()).enumerate() {
                let yc = LANE_YS[idx];
                let lane_num_v = if li == 0 { first_v } else { speed };
                append_label_numerals(
                    &mut layers[li].toolpaths,
                    label,
                    Vec2::new(-42.0, yc - 2.4),
                    3.2,
                    4.8,
                    &pt,
                    lane_num_v,
                    &mut cur,
                );

                // Zone A: continuous 2-pass serpentine U-loop at `speed` (zero intra-zone retractions).
                append_poly_path(
                    &mut layers[li].toolpaths,
                    &[
                        pt(-26.0, yc - 0.35),
                        pt(-4.0, yc - 0.35),
                        pt(-4.0, yc + 0.35),
                        pt(-26.0, yc + 0.35),
                    ],
                    MoveKind::Perimeter,
                    speed,
                    &mut cur,
                );

                // Zone B: continuous 2-pass serpentine U-loop split into ~0.10 mm micro-segments.
                let sub_count = ((22.0 * scale) / 0.10).round().max(10.0) as usize;
                append_line_segs(
                    &mut layers[li].toolpaths,
                    pt(0.0, yc - 0.35),
                    pt(22.0, yc - 0.35),
                    sub_count,
                    MoveKind::OuterPerimeter,
                    speed,
                    &mut cur,
                );
                append_line_segs(
                    &mut layers[li].toolpaths,
                    pt(22.0, yc - 0.35),
                    pt(22.0, yc + 0.35),
                    1,
                    MoveKind::OuterPerimeter,
                    speed,
                    &mut cur,
                );
                append_line_segs(
                    &mut layers[li].toolpaths,
                    pt(22.0, yc + 0.35),
                    pt(0.0, yc + 0.35),
                    sub_count,
                    MoveKind::OuterPerimeter,
                    speed,
                    &mut cur,
                );

                // Zone C: three 4.2mm U-hairpins (>= 0.25mm E each) separated by 2.8mm retract travels.
                for d_idx in 0..3 {
                    let x0 = 25.0 + (d_idx as f64) * 7.0;
                    let x1 = x0 + 4.2;
                    let p0 = pt(x0, yc - 0.35);
                    let p1 = pt(x1, yc - 0.35);
                    let p2 = pt(x1, yc + 0.35);
                    let p3 = pt(x0, yc + 0.35);
                    append_poly_path(
                        &mut layers[li].toolpaths,
                        &[p0, p1, p2, p3],
                        MoveKind::Infill,
                        speed,
                        &mut cur,
                    );
                }
            }
        }

        // Layer 2: breakaway peel bar on Pad 1 at 0.10 mm air gap.
        let mut cur2: Option<Vec2> = None;
        append_peel_bars(
            &mut layers[2].toolpaths,
            -35.0,
            -13.0,
            -29.0,
            -26.0,
            &pt,
            10.0,
            &mut cur2,
        );

        // Layer 3: breakaway peel bar on Pad 2 at 0.20 mm air gap.
        let mut cur3: Option<Vec2> = None;
        append_peel_bars(
            &mut layers[3].toolpaths,
            13.0,
            35.0,
            -29.0,
            -26.0,
            &pt,
            10.0,
            &mut cur3,
        );

        layers
    }

    /// Generates and formats the 4-layer calibration test pattern into G-code.
    pub fn emit_gcode(profile: &PrinterProfile, settings: &SliceSettings) -> String {
        let layers = Self::generate_layers(profile, settings);
        let mut calib_settings = settings.clone();
        calib_settings.adhesion_type = AdhesionType::None;
        calib_settings.fan_disable_layers = 0;
        calib_settings.fan_speed_percent = 0;
        GCodeEmitter::emit(&layers, profile, &calib_settings)
    }

    /// Generates a 1-layer preview of the 6-strip zero-retraction extruder diagnostic pattern.
    ///
    /// ```
    /// use gslicer_core::{CalibrationPattern, OriginMode, PrinterProfile, SliceSettings};
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// let layers = CalibrationPattern::generate_extruder_diagnostic_layers(&profile, &SliceSettings::default());
    /// assert_eq!(layers.len(), 1);
    /// assert!(!layers[0].toolpaths.is_empty());
    /// ```
    pub fn generate_extruder_diagnostic_layers(
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Vec<SliceLayer> {
        let first_h = if settings.first_layer_height > 0.0 {
            settings.first_layer_height
        } else {
            0.2
        };
        let (pt, _) = diagnostic_transform(profile);
        let mut layer = SliceLayer::new(0, first_h, first_h);
        let mut cur: Option<Vec2> = None;

        for (idx, (&yc, &label)) in DIAG_STRIP_YS.iter().zip(DIAG_STRIP_LABELS.iter()).enumerate() {
            append_label_numerals(
                &mut layer.toolpaths,
                label,
                Vec2::new(-38.0, yc - 2.4),
                3.0,
                4.8,
                &pt,
                10.0,
                &mut cur,
            );
            let pts = diagnostic_strip_points(yc, &pt);
            let kind = match idx {
                0 => MoveKind::Skirt,
                1 => MoveKind::OuterPerimeter,
                2 | 3 => MoveKind::Perimeter,
                4 => MoveKind::SolidInfill,
                _ => MoveKind::Infill,
            };
            let speed = if idx == 3 || idx == 5 { 5.0 } else { 20.0 };
            append_poly_path(&mut layer.toolpaths, &pts, kind, speed, &mut cur);
        }

        vec![layer]
    }

    /// Emits self-contained, zero-retraction G-code for the 6-strip extruder motor diagnostic test.
    ///
    /// Strips isolate standalone `G1 E`, FlashPrint `F`-before-`E` (`%.4f`, explicit `F` on every line),
    /// modal-`F` (`F1200` and `F300`), `M83` relative extrusion, and high-rate `5x` `F300` flow so hardware
    /// step-response vs. G-code syntax bugs can be separated in a ~65s print.
    ///
    /// ```
    /// use gslicer_core::{CalibrationPattern, OriginMode, PrinterProfile, SliceSettings};
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// profile.dialect = "flashforge-gx".into();
    /// profile.use_g1_for_travel = true;
    /// let gcode = CalibrationPattern::emit_extruder_diagnostic(&profile, &SliceSettings::default());
    /// assert!(gcode.contains("G1 E3.0000 F300"));
    /// assert!(gcode.contains("F1200 E"));
    /// assert!(gcode.contains("M83"));
    /// assert!(gcode.contains("M82"));
    /// assert!(!gcode.contains("E-"));
    /// ```
    pub fn emit_extruder_diagnostic(profile: &PrinterProfile, settings: &SliceSettings) -> String {
        let first_h = if settings.first_layer_height > 0.0 {
            settings.first_layer_height
        } else {
            0.2
        };
        let (pt, _) = diagnostic_transform(profile);
        let travel_z = first_h + 1.0;
        let use_g1_travel =
            profile.use_g1_for_travel || profile.dialect.eq_ignore_ascii_case("flashforge-gx");
        let travel_cmd = if use_g1_travel { "G1" } else { "G0" };

        let mut max_abs_x = 0.0_f64;
        let mut max_abs_y = 0.0_f64;
        for &yc in &DIAG_STRIP_YS {
            for p in diagnostic_strip_points(yc, &pt) {
                max_abs_x = max_abs_x.max(p.x.abs());
                max_abs_y = max_abs_y.max(p.y.abs());
            }
        }

        let mut out = String::new();
        let _ = writeln!(out, "; Generated by GSlicer (Extruder Diagnostic Test)");
        let _ = writeln!(out, "; Layers: 1");
        let _ = writeln!(out, "; Layer height: {:.3} mm", first_h);
        let _ = writeln!(out, "; Extruder diagnostic: 6 strips, 0 retractions, no purge line");

        let start_gcode = profile.format_start_gcode_with_bounds_and_exhaust(
            max_abs_x,
            max_abs_y,
            first_h,
            settings.exhaust_fan_speed,
        );
        out.push_str(&start_gcode);
        if !start_gcode.is_empty() && !start_gcode.ends_with('\n') {
            out.push('\n');
        }

        let _ = writeln!(out, "M82");
        let _ = writeln!(out, "G92 E0");
        let _ = writeln!(out, ";LAYER:0");
        let _ = writeln!(out, ";Z:{first_h:.3}");
        let _ = writeln!(out, "{travel_cmd} Z{travel_z:.3} F1200");
        let _ = writeln!(out, "M107");

        let e_per_mm = settings.extrusion_per_mm(first_h, profile.filament_diameter);

        // Strip 1 (Y = +25): Control (standalone G1 E only, NO coordinated XY+E moves).
        let _ = writeln!(out, "; Strip 1: Control (standalone G1 E only, no XY+E)");
        let s1_pts = diagnostic_strip_points(DIAG_STRIP_YS[0], &pt);
        emit_diag_approach(&mut out, s1_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "G92 E0");
        let _ = writeln!(out, "G1 E3.0000 F300");
        let mut s1_e = 3.0_f64;
        for step in 1..=12 {
            let t = (step as f64) / 12.0;
            let xi = s1_pts[0].x + t * (s1_pts[1].x - s1_pts[0].x);
            s1_e += 0.25;
            let _ = writeln!(out, "{travel_cmd} X{xi:.3} Y{:.3} F600", s1_pts[0].y);
            let _ = writeln!(out, "G1 E{s1_e:.4} F600");
        }

        // Strip 2 (Y = +15): FlashPrint exact syntax (F before E, F every line, 4-dec E, G92 E0, F1200, 2x flow).
        let _ = writeln!(out, "; Strip 2: FlashPrint syntax (F before E, F every line, 4-dec E, G92 E0, F1200, 2x)");
        let s2_pts = diagnostic_strip_points(DIAG_STRIP_YS[1], &pt);
        emit_diag_approach(&mut out, s2_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "G92 E0");
        emit_diag_serpentine_flashprint(&mut out, &s2_pts, e_per_mm * 2.0, 1200);

        // Strip 3 (Y = +5): Legacy GSlicer syntax at F1200 (E before F, modal F, 5-dec E, G92 E0, 1x flow).
        let _ = writeln!(out, "; Strip 3: Legacy GSlicer at F1200 (E before F, modal F, 5-dec E, G92 E0, 1x)");
        let s3_pts = diagnostic_strip_points(DIAG_STRIP_YS[2], &pt);
        emit_diag_approach(&mut out, s3_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "G92 E0");
        emit_diag_serpentine_modal(&mut out, &s3_pts, e_per_mm, 1200);

        // Strip 4 (Y = -5): Legacy GSlicer syntax at F300 (5 mm/s, E before F, modal F, 5-dec E, G92 E0, 1x flow).
        let _ = writeln!(out, "; Strip 4: Legacy GSlicer at F300 (5mm/s, E before F, modal F, 5-dec E, G92 E0, 1x)");
        let s4_pts = diagnostic_strip_points(DIAG_STRIP_YS[3], &pt);
        emit_diag_approach(&mut out, s4_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "G92 E0");
        emit_diag_serpentine_modal(&mut out, &s4_pts, e_per_mm, 300);

        // Strip 5 (Y = -15): M83 relative extrusion at F1200 (F before E, F every line, 4-dec E, 1x flow).
        let _ = writeln!(out, "; Strip 5: M83 relative extrusion at F1200 (F before E, F every line, 4-dec E, 1x)");
        let s5_pts = diagnostic_strip_points(DIAG_STRIP_YS[4], &pt);
        emit_diag_approach(&mut out, s5_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "M83");
        for w in s5_pts.windows(2) {
            let de = w[0].distance_to(w[1]) * e_per_mm;
            let _ = writeln!(out, "G1 X{:.3} Y{:.3} F1200 E{de:.4}", w[1].x, w[1].y);
        }
        let _ = writeln!(out, "M82");
        let _ = writeln!(out, "G92 E0");

        // Strip 6 (Y = -25): High-rate F300 (5 mm/s, 5x flow, G92 E0, F before E, F every line, 4-dec E).
        let _ = writeln!(out, "; Strip 6: High-rate F300 (5mm/s, 5x flow, G92 E0, F before E, F every line)");
        let s6_pts = diagnostic_strip_points(DIAG_STRIP_YS[5], &pt);
        emit_diag_approach(&mut out, s6_pts[0], first_h, travel_z, travel_cmd);
        let _ = writeln!(out, "G92 E0");
        emit_diag_serpentine_flashprint(&mut out, &s6_pts, e_per_mm * 5.0, 300);

        let _ = writeln!(out, "{travel_cmd} Z{travel_z:.3} F1200");
        out.push_str(&profile.format_end_gcode());
        out
    }

    /// Generates a 1-layer preview of the 5-row Retraction & Resume-Dwell calibration pattern.
    ///
    /// ```
    /// use gslicer_core::{CalibrationPattern, OriginMode, PrinterProfile, SliceSettings};
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// let layers = CalibrationPattern::generate_retract_dwell_layers(&profile, &SliceSettings::default());
    /// assert_eq!(layers.len(), 1);
    /// assert!(!layers[0].toolpaths.is_empty());
    /// ```
    pub fn generate_retract_dwell_layers(
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Vec<SliceLayer> {
        let first_h = if settings.first_layer_height > 0.0 {
            settings.first_layer_height
        } else {
            0.2
        };
        let print_v = settings.first_layer_speed.max(25.0);
        let pt = retract_dwell_transform(profile);
        let mut layer = SliceLayer::new(0, first_h, first_h);
        let mut cur: Option<Vec2> = None;

        // Bottom prime bar inside the center glue area.
        append_poly_path(
            &mut layer.toolpaths,
            &retract_dwell_prime_points(&pt),
            MoveKind::Skirt,
            print_v,
            &mut cur,
        );

        for (&y, &label) in RETRACT_DWELL_YS.iter().zip(RETRACT_DWELL_LABELS.iter()) {
            append_label_numerals(
                &mut layer.toolpaths,
                label,
                Vec2::new(-46.0, y - 2.2),
                2.2,
                4.4,
                &pt,
                print_v,
                &mut cur,
            );
            append_poly_path(
                &mut layer.toolpaths,
                &[
                    pt(-10.0, y - 0.6),
                    pt(-30.0, y - 0.6),
                    pt(-30.0, y),
                    pt(-10.0, y),
                ],
                MoveKind::OuterPerimeter,
                print_v,
                &mut cur,
            );
            append_poly_path(
                &mut layer.toolpaths,
                &[pt(5.0, y), pt(19.0, y)],
                MoveKind::Perimeter,
                print_v,
                &mut cur,
            );
            append_poly_path(
                &mut layer.toolpaths,
                &[pt(29.0, y), pt(43.0, y)],
                MoveKind::SolidInfill,
                print_v,
                &mut cur,
            );
        }

        vec![layer]
    }

    /// Returns a cloned `PrinterProfile` tuned for the `0.4 mm` nozzle / `100°C` bed Retract & Dwell test.
    ///
    /// Ensures `nozzle_diameter` defaults to `0.4 mm` if unset and raises `bed_temp` to `100°C`
    /// (clamped to `max_bed_temp` when configured).
    ///
    /// ```
    /// use gslicer_core::{CalibrationPattern, PrinterProfile};
    /// let p = CalibrationPattern::retract_dwell_profile(&PrinterProfile::default());
    /// assert!((p.nozzle_diameter - 0.4).abs() < 1.0e-9);
    /// assert_eq!(p.bed_temp, 100);
    /// ```
    pub fn retract_dwell_profile(profile: &PrinterProfile) -> PrinterProfile {
        let mut p = profile.clone();
        if !p.nozzle_diameter.is_finite() || p.nozzle_diameter <= 0.0 {
            p.nozzle_diameter = 0.4;
        }
        p.bed_temp = if p.max_bed_temp > 0 {
            p.bed_temp.max(100).min(p.max_bed_temp)
        } else {
            p.bed_temp.max(100)
        };
        p
    }

    /// Emits a fast 1-layer, 5-row Retraction & Resume-Dwell calibration test (`0, 100, 200, 350, 500 ms`).
    ///
    /// Targets a `0.4 mm` nozzle (`0.50 mm` first-layer squish width at `150%` min flow) on a `100°C` bed,
    /// printing every test bar at `25 mm/s` (`F1500`, or `first_layer_speed.max(25.0)`), and using fast
    /// sharp Bowden retraction (`5.0 mm` fallback at `75 mm/s` = `F4500` min), a pre-move `G4` pause (`200 ms`),
    /// `200 ms` base resume dwell for labels/lead-in bars, and fast travel (`>= 120 mm/s` = `F7200`).
    /// Each row prints a pressurized lead-in bar (`Bar A`), performs `retract -> G4 P<pause> -> Z-hop -> fast travel -> Z-drop -> resume -> G4 P<dwell>`
    /// across a `15 mm` gap into `Bar B`, then repeats across a `10 mm` gap into `Bar C`.
    ///
    /// ```
    /// use gslicer_core::{CalibrationPattern, OriginMode, PrinterProfile, SliceSettings};
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// profile.dialect = "flashforge-gx".into();
    /// profile.use_g1_for_travel = true;
    /// let gcode = CalibrationPattern::emit_retract_dwell_test(&profile, &SliceSettings::default());
    /// assert!(gcode.contains("Nozzle: 0.40 mm"));
    /// assert!(gcode.contains("150% flow"));
    /// assert!(gcode.contains("Bed: 100 C"));
    /// assert!(gcode.contains("M140 S100"));
    /// assert!(gcode.contains("G4 P100"));
    /// assert!(gcode.contains("G4 P200"));
    /// assert!(gcode.contains("G4 P350"));
    /// assert!(gcode.contains("G4 P500"));
    /// assert!(gcode.contains("F1500 E"));
    /// assert!(gcode.contains("F4500"));
    /// assert!(gcode.contains("F7200"));
    /// assert!(!gcode.contains("E-"));
    /// ```
    pub fn emit_retract_dwell_test(profile: &PrinterProfile, settings: &SliceSettings) -> String {
        let test_profile = Self::retract_dwell_profile(profile);
        let first_h = if settings.first_layer_height > 0.0 {
            settings.first_layer_height
        } else {
            0.2
        };
        let print_v = settings.first_layer_speed.max(25.0);
        let print_f = (print_v * 60.0).round() as i32;
        let retract_len = if settings.retract_length > 0.0 {
            settings.retract_length
        } else {
            5.0
        };
        let retract_speed = settings.retract_speed.max(75.0);
        let retract_pause_ms = if settings.retract_pause_ms > 0 {
            settings.retract_pause_ms
        } else {
            200
        };
        let base_resume_dwell_ms = if settings.retract_resume_dwell_ms > 0 {
            settings.retract_resume_dwell_ms
        } else {
            200
        };
        let z_hop = if settings.z_hop > 0.0 {
            settings.z_hop
        } else {
            0.35
        };
        let travel_speed = settings.travel_speed.max(120.0);
        let retract_f = (retract_speed * 60.0).round() as i32;
        let travel_f = (travel_speed * 60.0).round() as i32;
        let is_flashforge = test_profile.dialect.eq_ignore_ascii_case("flashforge-gx");
        let use_g1_travel = test_profile.use_g1_for_travel || is_flashforge;
        let travel_cmd = if use_g1_travel { "G1" } else { "G0" };
        let relative = test_profile.relative_extrusion;
        let nozzle = test_profile.nozzle_diameter;
        let first_layer_width = (nozzle * 1.25).max(settings.extrusion_width);
        let flow = if settings.flow_multiplier.is_finite() {
            settings.flow_multiplier.max(1.50)
        } else {
            1.50
        };
        let mut flow_settings = settings.clone();
        flow_settings.extrusion_width = first_layer_width;
        let e_per_mm =
            flow_settings.extrusion_per_mm(first_h, test_profile.filament_diameter) * flow;
        let pt = retract_dwell_transform(&test_profile);

        let mut max_abs_x = 0.0_f64;
        let mut max_abs_y = 0.0_f64;
        for p in retract_dwell_prime_points(&pt) {
            max_abs_x = max_abs_x.max(p.x.abs());
            max_abs_y = max_abs_y.max(p.y.abs());
        }
        for &y in &RETRACT_DWELL_YS {
            for p in [pt(-46.0, y - 2.2), pt(43.0, y + 2.2)] {
                max_abs_x = max_abs_x.max(p.x.abs());
                max_abs_y = max_abs_y.max(p.y.abs());
            }
        }

        let mut out = String::new();
        let _ = writeln!(out, "; Generated by GSlicer (Retract & Resume-Dwell Test)");
        let _ = writeln!(out, "; Layers: 1");
        let _ = writeln!(out, "; Layer height: {:.3} mm", first_h);
        let _ = writeln!(
            out,
            "; Nozzle: {:.2} mm (width {:.2} mm @ {:.0}% flow) | Bed: {} C",
            nozzle,
            first_layer_width,
            flow * 100.0,
            test_profile.bed_temp
        );
        let _ = writeln!(
            out,
            "; Print: {:.1} mm/s (F{}) | Retract: {:.2} mm @ {:.0} mm/s (F{}) | RetractPause: {} ms | BaseResumeDwell: {} ms | Travel: {:.0} mm/s (F{})",
            print_v,
            print_f,
            retract_len,
            retract_speed,
            retract_f,
            retract_pause_ms,
            base_resume_dwell_ms,
            travel_speed,
            travel_f
        );

        let start_gcode = test_profile.format_start_gcode_with_bounds_and_exhaust(
            max_abs_x,
            max_abs_y,
            first_h,
            settings.exhaust_fan_speed,
        );
        out.push_str(&start_gcode);
        if !start_gcode.is_empty() && !start_gcode.ends_with('\n') {
            out.push('\n');
        }

        if relative {
            let _ = writeln!(out, "M83");
        } else {
            let _ = writeln!(out, "M82");
            let _ = writeln!(out, "G92 E0");
        }
        let _ = writeln!(out, ";LAYER:0");
        let _ = writeln!(out, ";Z:{first_h:.3}");
        let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", first_h + z_hop);
        let _ = writeln!(out, "M107");

        let mut e_pos = 0.0_f64;
        let prime_pts = retract_dwell_prime_points(&pt);
        let _ = writeln!(out, "{travel_cmd} X{:.3} Y{:.3} F{travel_f}", prime_pts[0].x, prime_pts[0].y);
        let _ = writeln!(out, "{travel_cmd} Z{first_h:.3} F1200");
        emit_retract_dwell_poly(
            &mut out,
            &prime_pts,
            e_per_mm,
            print_f,
            is_flashforge,
            relative,
            &mut e_pos,
        );

        for ((&y, &label), &dwell_ms) in RETRACT_DWELL_YS
            .iter()
            .zip(RETRACT_DWELL_LABELS.iter())
            .zip(RETRACT_DWELL_MS.iter())
        {
            let _ = writeln!(out, "; Row: label={label} dwell={dwell_ms}ms");
            let w = 2.2;
            let h = 4.4;
            let gap = w * 0.45;
            for (ci, ch) in label.chars().enumerate() {
                let ox = -46.0 + (ci as f64) * (w + gap);
                let oy = y - 2.2;
                for stroke in numeral_strokes(ch) {
                    let spts: Vec<Vec2> = stroke.iter().map(|&(u, v)| pt(ox + u * w, oy + v * h)).collect();
                    if spts.len() >= 2 {
                        emit_retract_travel_resume_dwell(
                            &mut out,
                            spts[0],
                            first_h,
                            z_hop,
                            retract_len,
                            retract_f,
                            travel_f,
                            retract_pause_ms,
                            base_resume_dwell_ms,
                            travel_cmd,
                            is_flashforge,
                            relative,
                            &mut e_pos,
                        );
                        emit_retract_dwell_poly(
                            &mut out,
                            &spts,
                            e_per_mm,
                            print_f,
                            is_flashforge,
                            relative,
                            &mut e_pos,
                        );
                    }
                }
            }

            let bar_a = [
                pt(-10.0, y - 0.6),
                pt(-30.0, y - 0.6),
                pt(-30.0, y),
                pt(-10.0, y),
            ];
            emit_retract_travel_resume_dwell(
                &mut out,
                bar_a[0],
                first_h,
                z_hop,
                retract_len,
                retract_f,
                travel_f,
                retract_pause_ms,
                base_resume_dwell_ms,
                travel_cmd,
                is_flashforge,
                relative,
                &mut e_pos,
            );
            emit_retract_dwell_poly(
                &mut out,
                &bar_a,
                e_per_mm,
                print_f,
                is_flashforge,
                relative,
                &mut e_pos,
            );

            let bar_b = [pt(5.0, y), pt(19.0, y)];
            emit_retract_travel_resume_dwell(
                &mut out,
                bar_b[0],
                first_h,
                z_hop,
                retract_len,
                retract_f,
                travel_f,
                retract_pause_ms,
                dwell_ms,
                travel_cmd,
                is_flashforge,
                relative,
                &mut e_pos,
            );
            emit_retract_dwell_poly(
                &mut out,
                &bar_b,
                e_per_mm,
                print_f,
                is_flashforge,
                relative,
                &mut e_pos,
            );

            let bar_c = [pt(29.0, y), pt(43.0, y)];
            emit_retract_travel_resume_dwell(
                &mut out,
                bar_c[0],
                first_h,
                z_hop,
                retract_len,
                retract_f,
                travel_f,
                retract_pause_ms,
                dwell_ms,
                travel_cmd,
                is_flashforge,
                relative,
                &mut e_pos,
            );
            emit_retract_dwell_poly(
                &mut out,
                &bar_c,
                e_per_mm,
                print_f,
                is_flashforge,
                relative,
                &mut e_pos,
            );
        }

        emit_diag_retract_move(&mut out, retract_len, retract_f, is_flashforge, relative, &mut e_pos);
        if retract_pause_ms > 0 {
            let _ = writeln!(out, "G4 P{retract_pause_ms}");
        }
        let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", first_h + z_hop);
        out.push_str(&test_profile.format_end_gcode());
        out
    }
}

fn retract_dwell_transform(profile: &PrinterProfile) -> impl Fn(f64, f64) -> Vec2 {
    let center = if profile.uses_center_origin() {
        Vec2::new(0.0, 0.0)
    } else {
        Vec2::new(profile.bed_width * 0.5, profile.bed_depth * 0.5)
    };
    let scale = ((profile.bed_width - 8.0) / 96.0)
        .min((profile.bed_depth - 8.0) / 64.0)
        .min(1.0)
        .max(0.25);
    move |lx: f64, ly: f64| Vec2::new(center.x + lx * scale, center.y + ly * scale)
}

fn retract_dwell_prime_points(pt: &impl Fn(f64, f64) -> Vec2) -> [Vec2; 4] {
    [
        pt(-35.0, -30.0),
        pt(35.0, -30.0),
        pt(35.0, -29.2),
        pt(-35.0, -29.2),
    ]
}

fn emit_diag_retract_move(
    out: &mut String,
    retract_len: f64,
    retract_f: i32,
    is_flashforge: bool,
    relative: bool,
    e_pos: &mut f64,
) {
    if relative {
        let _ = writeln!(out, "G1 E-{retract_len:.4} F{retract_f}");
    } else {
        if *e_pos < retract_len {
            *e_pos = retract_len;
            if is_flashforge {
                let _ = writeln!(out, "G92 E{retract_len:.4}");
            } else {
                let _ = writeln!(out, "G92 E{retract_len:.5}");
            }
        }
        *e_pos -= retract_len;
        if is_flashforge {
            let _ = writeln!(out, "G1 E{:.4} F{retract_f}", *e_pos);
        } else {
            let _ = writeln!(out, "G1 E{:.5} F{retract_f}", *e_pos);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_retract_travel_resume_dwell(
    out: &mut String,
    to: Vec2,
    z: f64,
    z_hop: f64,
    retract_len: f64,
    retract_f: i32,
    travel_f: i32,
    retract_pause_ms: u32,
    dwell_ms: u32,
    travel_cmd: &str,
    is_flashforge: bool,
    relative: bool,
    e_pos: &mut f64,
) {
    emit_diag_retract_move(out, retract_len, retract_f, is_flashforge, relative, e_pos);
    if retract_pause_ms > 0 {
        let _ = writeln!(out, "G4 P{retract_pause_ms}");
    }
    let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", z + z_hop);
    let _ = writeln!(out, "{travel_cmd} X{:.3} Y{:.3} F{travel_f}", to.x, to.y);
    let _ = writeln!(out, "{travel_cmd} Z{z:.3} F1200");
    if relative {
        let _ = writeln!(out, "G1 E{retract_len:.4} F{retract_f}");
    } else {
        *e_pos += retract_len;
        if is_flashforge {
            let _ = writeln!(out, "G1 E{:.4} F{retract_f}", *e_pos);
        } else {
            let _ = writeln!(out, "G1 E{:.5} F{retract_f}", *e_pos);
        }
        *e_pos = 0.0;
        let _ = writeln!(out, "G92 E0");
    }
    if dwell_ms > 0 {
        let _ = writeln!(out, "G4 P{dwell_ms}");
    }
}

fn emit_retract_dwell_poly(
    out: &mut String,
    pts: &[Vec2],
    e_per_mm: f64,
    f: i32,
    is_flashforge: bool,
    relative: bool,
    e_pos: &mut f64,
) {
    for w in pts.windows(2) {
        let de = w[0].distance_to(w[1]) * e_per_mm;
        if de <= 1.0e-6 {
            continue;
        }
        if relative {
            let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{f} E{de:.4}", w[1].x, w[1].y);
        } else {
            *e_pos += de;
            if is_flashforge {
                let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{f} E{:.4}", w[1].x, w[1].y, *e_pos);
            } else {
                let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{:.5} F{f}", w[1].x, w[1].y, *e_pos);
            }
        }
    }
}

fn diagnostic_transform(profile: &PrinterProfile) -> (impl Fn(f64, f64) -> Vec2, f64) {
    let center = if profile.uses_center_origin() {
        Vec2::new(0.0, 0.0)
    } else {
        Vec2::new(profile.bed_width * 0.5, profile.bed_depth * 0.5)
    };
    let scale = ((profile.bed_width - 8.0) / 80.0)
        .min((profile.bed_depth - 8.0) / 60.0)
        .min(1.0)
        .max(0.25);
    (
        move |lx: f64, ly: f64| Vec2::new(center.x + lx * scale, center.y + ly * scale),
        scale,
    )
}

fn diagnostic_strip_points(yc: f64, pt: &impl Fn(f64, f64) -> Vec2) -> [Vec2; 4] {
    [
        pt(-30.0, yc),
        pt(30.0, yc),
        pt(30.0, yc - 0.8),
        pt(-30.0, yc - 0.8),
    ]
}

fn emit_diag_approach(out: &mut String, start: Vec2, first_h: f64, travel_z: f64, travel_cmd: &str) {
    let _ = writeln!(out, "{travel_cmd} Z{travel_z:.3} F1200");
    let _ = writeln!(out, "{travel_cmd} X{:.3} Y{:.3} F1800", start.x, start.y);
    let _ = writeln!(out, "{travel_cmd} Z{first_h:.3} F1200");
}

fn emit_diag_serpentine_flashprint(out: &mut String, pts: &[Vec2; 4], rate: f64, f: i32) {
    let mut e = 0.0_f64;
    for w in pts.windows(2) {
        e += w[0].distance_to(w[1]) * rate;
        let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{f} E{e:.4}", w[1].x, w[1].y);
    }
}

fn emit_diag_serpentine_modal(out: &mut String, pts: &[Vec2; 4], rate: f64, f: i32) {
    let mut e = 0.0_f64;
    for (i, w) in pts.windows(2).enumerate() {
        e += w[0].distance_to(w[1]) * rate;
        if i == 0 {
            let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{e:.5} F{f}", w[1].x, w[1].y);
        } else {
            let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{e:.5}", w[1].x, w[1].y);
        }
    }
}

fn travel_if_needed(toolpaths: &mut Vec<ToolpathSegment>, cur: &mut Option<Vec2>, to: Vec2) {
    if let Some(pos) = *cur {
        if pos.distance_to(to) > 1.0e-4 {
            toolpaths.push(ToolpathSegment::new(pos, to, MoveKind::Travel));
        }
    }
}

fn append_poly_path(
    toolpaths: &mut Vec<ToolpathSegment>,
    pts: &[Vec2],
    kind: MoveKind,
    speed: f64,
    cur: &mut Option<Vec2>,
) {
    if pts.len() < 2 {
        return;
    }
    travel_if_needed(toolpaths, cur, pts[0]);
    for w in pts.windows(2) {
        toolpaths.push(ToolpathSegment::with_speed(w[0], w[1], kind, speed));
    }
    *cur = pts.last().copied();
}

fn append_line_segs(
    toolpaths: &mut Vec<ToolpathSegment>,
    a: Vec2,
    b: Vec2,
    count: usize,
    kind: MoveKind,
    speed: f64,
    cur: &mut Option<Vec2>,
) {
    let n = count.max(1);
    travel_if_needed(toolpaths, cur, a);
    let mut prev = a;
    for i in 1..=n {
        let t = (i as f64) / (n as f64);
        let next = Vec2::new(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y));
        toolpaths.push(ToolpathSegment::with_speed(prev, next, kind, speed));
        prev = next;
    }
    *cur = Some(b);
}

#[allow(clippy::too_many_arguments)]
fn append_raft_pad(
    toolpaths: &mut Vec<ToolpathSegment>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    vertical: bool,
    pt: &impl Fn(f64, f64) -> Vec2,
    speed: f64,
    cur: &mut Option<Vec2>,
) {
    let spacing = 0.85;
    if !vertical {
        let rows = (((y1 - y0) / spacing).floor() as usize).max(2);
        let mut pts = Vec::with_capacity(rows * 2);
        for r in 0..=rows {
            let y = y0 + (y1 - y0) * (r as f64) / (rows as f64);
            if r % 2 == 0 {
                pts.push(pt(x0, y));
                pts.push(pt(x1, y));
            } else {
                pts.push(pt(x1, y));
                pts.push(pt(x0, y));
            }
        }
        append_poly_path(toolpaths, &pts, MoveKind::Skirt, speed, cur);
    } else {
        let cols = (((x1 - x0) / spacing).floor() as usize).max(2);
        let mut pts = Vec::with_capacity(cols * 2);
        for c in 0..=cols {
            let x = x0 + (x1 - x0) * (c as f64) / (cols as f64);
            if c % 2 == 0 {
                pts.push(pt(x, y0));
                pts.push(pt(x, y1));
            } else {
                pts.push(pt(x, y1));
                pts.push(pt(x, y0));
            }
        }
        append_poly_path(toolpaths, &pts, MoveKind::Skirt, speed, cur);
    }
}

#[allow(clippy::too_many_arguments)]
fn append_peel_bars(
    toolpaths: &mut Vec<ToolpathSegment>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    pt: &impl Fn(f64, f64) -> Vec2,
    speed: f64,
    cur: &mut Option<Vec2>,
) {
    let mut pts = Vec::new();
    let rows = 4;
    for r in 0..rows {
        let y = y0 + (y1 - y0) * (r as f64) / ((rows - 1) as f64);
        if r % 2 == 0 {
            pts.push(pt(x0, y));
            pts.push(pt(x1, y));
        } else {
            pts.push(pt(x1, y));
            pts.push(pt(x0, y));
        }
    }
    append_poly_path(toolpaths, &pts, MoveKind::SolidInfill, speed, cur);
}

fn numeral_strokes(ch: char) -> &'static [&'static [(f64, f64)]] {
    match ch {
        '0' => &[&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]],
        '1' => &[&[(0.5, 0.0), (0.5, 1.0)]],
        '2' => &[&[(0.0, 1.0), (1.0, 1.0), (1.0, 0.5), (0.0, 0.5), (0.0, 0.0), (1.0, 0.0)]],
        '3' => &[
            &[(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
            &[(0.0, 0.5), (1.0, 0.5)],
        ],
        '4' => &[
            &[(0.0, 1.0), (0.0, 0.5), (1.0, 0.5)],
            &[(1.0, 1.0), (1.0, 0.0)],
        ],
        '5' => &[&[(1.0, 1.0), (0.0, 1.0), (0.0, 0.5), (1.0, 0.5), (1.0, 0.0), (0.0, 0.0)]],
        '6' => &[&[
            (1.0, 1.0),
            (0.0, 1.0),
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 0.5),
            (0.0, 0.5),
        ]],
        '7' => &[&[(0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]],
        '8' => &[
            &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
            &[(0.0, 0.5), (1.0, 0.5)],
        ],
        '9' => &[&[
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
            (1.0, 0.5),
        ]],
        _ => &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn append_label_numerals(
    toolpaths: &mut Vec<ToolpathSegment>,
    text: &str,
    origin: Vec2,
    w: f64,
    h: f64,
    pt: &impl Fn(f64, f64) -> Vec2,
    speed: f64,
    cur: &mut Option<Vec2>,
) {
    let gap = w * 0.45;
    for (ci, ch) in text.chars().enumerate() {
        let ox = origin.x + (ci as f64) * (w + gap);
        let oy = origin.y;
        for stroke in numeral_strokes(ch) {
            let pts: Vec<Vec2> = stroke
                .iter()
                .map(|&(u, v)| pt(ox + u * w, oy + v * h))
                .collect();
            append_poly_path(toolpaths, &pts, MoveKind::Perimeter, speed, cur);
        }
    }
}

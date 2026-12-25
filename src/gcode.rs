//! G-code emitter and filament/print-time estimators.

use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::geometry::Vec2;
use crate::settings::{AdhesionType, PrinterProfile, SliceSettings};
use crate::slicer::{MoveKind, SliceLayer};

/// Emits G-code from sliced layers and estimates filament usage and print duration.
///
/// ```
/// use gslicer::{GCodeEmitter, MoveKind, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
/// let mut layer = SliceLayer::new(0, 0.2, 0.2);
/// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::Perimeter));
/// let gcode = GCodeEmitter::emit(&[layer], &PrinterProfile::default(), &SliceSettings::default());
/// assert!(gcode.contains(";LAYER:0"));
/// assert!(GCodeEmitter::estimate_filament_mm(&gcode) > 0.0);
/// ```
pub struct GCodeEmitter;

impl GCodeEmitter {
    /// Returns ramped `(print_speed_mm_s, travel_speed_mm_s)` for `layer_index`.
    ///
    /// Layer 0 runs at `first_layer_speed` for both print and travel moves, layers 1–2 ramp
    /// linearly toward full `print_speed` and `travel_speed`, and layers `>= 3` run at full speed.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, SliceSettings};
    /// let mut s = SliceSettings::default();
    /// s.first_layer_speed = 5.0;
    /// s.print_speed = 45.0;
    /// s.travel_speed = 120.0;
    /// assert_eq!(GCodeEmitter::layer_speeds(0, &s), (5.0, 5.0));
    /// let (p1, t1) = GCodeEmitter::layer_speeds(1, &s);
    /// assert!((p1 - 15.0).abs() < 1.0e-6);
    /// assert!((t1 * 60.0 - 2600.0).abs() < 1.0e-6);
    /// let (p2, t2) = GCodeEmitter::layer_speeds(2, &s);
    /// assert!((p2 - 25.0).abs() < 1.0e-6);
    /// assert!((t2 * 60.0 - 4900.0).abs() < 1.0e-6);
    /// let (p3, t3) = GCodeEmitter::layer_speeds(3, &s);
    /// assert!((p3 - 35.0).abs() < 1.0e-6);
    /// assert_eq!(t3, 120.0);
    /// assert_eq!(GCodeEmitter::layer_speeds(4, &s), (45.0, 120.0));
    /// ```
    pub fn layer_speeds(layer_index: usize, settings: &SliceSettings) -> (f64, f64) {
        let print_v = if settings.print_speed > 0.0 {
            settings.print_speed
        } else {
            50.0
        };
        let first_v = if settings.first_layer_speed > 0.0 {
            settings.first_layer_speed
        } else {
            print_v
        };
        let travel_v = if settings.travel_speed > 0.0 {
            settings.travel_speed
        } else {
            120.0
        };
        (
            ramp_print_speed(layer_index, first_v, print_v),
            ramp_speed(layer_index, first_v, travel_v),
        )
    }

    /// Returns the ramped outer-perimeter print speed (`mm/s`) for `layer_index`.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, SliceSettings};
    /// let s = SliceSettings::default();
    /// assert_eq!(GCodeEmitter::layer_outer_perimeter_speed(0, &s), 5.0);
    /// assert_eq!(GCodeEmitter::layer_outer_perimeter_speed(3, &s), 22.0);
    /// ```
    pub fn layer_outer_perimeter_speed(layer_index: usize, settings: &SliceSettings) -> f64 {
        let print_v = if settings.print_speed > 0.0 {
            settings.print_speed
        } else {
            50.0
        };
        let first_v = if settings.first_layer_speed > 0.0 {
            settings.first_layer_speed
        } else {
            print_v
        };
        let outer_v = if settings.outer_perimeter_speed > 0.0 {
            settings.outer_perimeter_speed.min(print_v)
        } else {
            print_v
        };
        ramp_print_speed(layer_index, first_v, outer_v)
    }

    /// Computes a cooling speed scale factor in `(0.1..=1.0]` when a layer's nominal extrusion
    /// time falls below `settings.min_layer_time_sec`.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, MoveKind, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// let mut layer = SliceLayer::new(5, 1.0, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(35.0, 0.0), MoveKind::Perimeter));
    /// let s = SliceSettings::default(); // min_layer_time_sec = 8.0; 35 mm @ 35 mm/s = 1.0 s
    /// let scale = GCodeEmitter::layer_cooling_scale(&layer, 35.0, 22.0, &s);
    /// assert!((scale - 0.125).abs() < 1.0e-6);
    /// ```
    pub fn layer_cooling_scale(
        layer: &SliceLayer,
        layer_print_v: f64,
        layer_outer_v: f64,
        settings: &SliceSettings,
    ) -> f64 {
        if !settings.min_layer_time_sec.is_finite() || settings.min_layer_time_sec <= 0.0 {
            return 1.0;
        }
        let mut est_sec = 0.0_f64;
        for seg in &layer.toolpaths {
            if seg.kind == MoveKind::Travel {
                continue;
            }
            let dist = seg.start.distance_to(seg.end);
            if dist <= 1.0e-9 {
                continue;
            }
            let v = match seg.speed_override {
                Some(ov) if ov > 0.0 => ov,
                _ if seg.kind == MoveKind::OuterPerimeter => layer_outer_v,
                _ => layer_print_v,
            };
            if v > 0.0 {
                est_sec += dist / v;
            }
        }
        if est_sec > 1.0e-6 && est_sec < settings.min_layer_time_sec {
            (est_sec / settings.min_layer_time_sec).clamp(0.1, 1.0)
        } else {
            1.0
        }
    }

    /// Computes a collision-free three-row bed-edge purge line for layer 0, if enabled and space allows.
    ///
    /// Returns `[p0, p1, p2, p3, p4, p5]` representing three parallel extrusion passes along the
    /// nearest clear bed edge, respecting corner (`[0..bed]`) and center (`[-bed/2..bed/2]`) origins.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, MoveKind, OriginMode, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(-10.0, -10.0), Vec2::new(10.0, 10.0), MoveKind::Perimeter));
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// let settings = SliceSettings::default();
    /// let pts = GCodeEmitter::compute_purge_line(&layer, &profile, &settings).unwrap();
    /// assert!((pts[0].y - (-71.0)).abs() < 1.0e-6);
    /// assert!(pts[4].y > pts[2].y && pts[2].y > pts[0].y);
    /// assert!(pts[5].x > pts[4].x);
    ///
    /// let mut off = settings;
    /// off.purge_line = false;
    /// assert!(GCodeEmitter::compute_purge_line(&layer, &profile, &off).is_none());
    /// ```
    pub fn compute_purge_line(
        layer0: &SliceLayer,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Option<[Vec2; 6]> {
        if !settings.purge_line || !profile.allow_edge_purge || profile.bed_width < 20.0 || profile.bed_depth < 20.0 {
            return None;
        }
        let (min_x, max_x, min_y, max_y) = if profile.uses_center_origin() {
            (
                -profile.bed_width * 0.5,
                profile.bed_width * 0.5,
                -profile.bed_depth * 0.5,
                profile.bed_depth * 0.5,
            )
        } else {
            (0.0, profile.bed_width, 0.0, profile.bed_depth)
        };

        let mut l_min_x = f64::INFINITY;
        let mut l_max_x = f64::NEG_INFINITY;
        let mut l_min_y = f64::INFINITY;
        let mut l_max_y = f64::NEG_INFINITY;
        for tp in &layer0.toolpaths {
            if tp.kind == MoveKind::Travel {
                continue;
            }
            l_min_x = l_min_x.min(tp.start.x).min(tp.end.x);
            l_max_x = l_max_x.max(tp.start.x).max(tp.end.x);
            l_min_y = l_min_y.min(tp.start.y).min(tp.end.y);
            l_max_y = l_max_y.max(tp.start.y).max(tp.end.y);
        }
        let has_bounds = l_min_x.is_finite();

        let edge = 4.0;
        let step = settings.extrusion_width.max(0.4);
        let gap = 2.0;
        let len_x = (profile.bed_width - 30.0).clamp(20.0, 50.0);
        let len_y = (profile.bed_depth - 30.0).clamp(20.0, 50.0);

        let fy0 = min_y + edge;
        let fy1 = fy0 + step;
        let fy2 = fy0 + 2.0 * step;
        if !has_bounds || l_min_y > fy2 + gap {
            let x0 = min_x + 15.0;
            let x1 = x0 + len_x;
            return Some([
                Vec2::new(x0, fy0),
                Vec2::new(x1, fy0),
                Vec2::new(x1, fy1),
                Vec2::new(x0, fy1),
                Vec2::new(x0, fy2),
                Vec2::new(x1, fy2),
            ]);
        }

        let lx0 = min_x + edge;
        let lx1 = lx0 + step;
        let lx2 = lx0 + 2.0 * step;
        if !has_bounds || l_min_x > lx2 + gap {
            let y0 = min_y + 15.0;
            let y1 = y0 + len_y;
            return Some([
                Vec2::new(lx0, y0),
                Vec2::new(lx0, y1),
                Vec2::new(lx1, y1),
                Vec2::new(lx1, y0),
                Vec2::new(lx2, y0),
                Vec2::new(lx2, y1),
            ]);
        }

        let rx0 = max_x - edge;
        let rx1 = rx0 - step;
        let rx2 = rx0 - 2.0 * step;
        if !has_bounds || l_max_x < rx2 - gap {
            let y0 = min_y + 15.0;
            let y1 = y0 + len_y;
            return Some([
                Vec2::new(rx0, y0),
                Vec2::new(rx0, y1),
                Vec2::new(rx1, y1),
                Vec2::new(rx1, y0),
                Vec2::new(rx2, y0),
                Vec2::new(rx2, y1),
            ]);
        }

        let by0 = max_y - edge;
        let by1 = by0 - step;
        let by2 = by0 - 2.0 * step;
        if !has_bounds || l_max_y < by2 - gap {
            let x0 = min_x + 15.0;
            let x1 = x0 + len_x;
            return Some([
                Vec2::new(x0, by0),
                Vec2::new(x1, by0),
                Vec2::new(x1, by1),
                Vec2::new(x0, by1),
                Vec2::new(x0, by2),
                Vec2::new(x1, by2),
            ]);
        }

        None
    }

    /// Emits complete G-code for the given sliced layers, printer profile, and slice settings.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, MoveKind, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(10.0, 10.0), Vec2::new(20.0, 10.0), MoveKind::Perimeter));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(20.0, 10.0), Vec2::new(20.0, 20.0), MoveKind::Travel));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(20.0, 20.0), Vec2::new(10.0, 20.0), MoveKind::Infill));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(10.0, 20.0), Vec2::new(10.0, 10.0), MoveKind::Support));
    /// let profile = PrinterProfile::default();
    /// let mut settings = SliceSettings::default();
    /// let gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    /// assert!(gcode.contains("; Generated by GSlicer"));
    /// assert!(gcode.contains("; Support: none"));
    /// assert!(gcode.contains("; Layers: 1"));
    /// assert!(gcode.contains("M82"));
    /// assert!(gcode.contains(";PURGE_LINE"));
    /// assert!(gcode.contains(";LAYER:0"));
    /// assert!(gcode.contains(";Z:0.200"));
    /// assert!(gcode.contains("M107"));
    /// assert!(gcode.contains("G0 Z0.200 F1200"));
    /// assert!(gcode.contains("G0 X10.000 Y10.000 F300"));
    /// let l0 = gcode.split(";LAYER:0").nth(1).unwrap().split(";END_WIPE").next().unwrap();
    /// assert!(l0.contains("F300"));
    /// assert!(!l0.contains("F7200"));
    ///
    /// // Verify exact model filament accounting, FlashPrint-style G92 E0 resets, wipe-on-retract, optional G4 pauses, flow scaling, and non-negative M82 E.
    /// settings.purge_line = false;
    /// let coast_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    /// assert!(coast_gcode.contains("G1 E0.00000 F2700\nG0 X19."));
    /// settings.coast_distance = 0.0;
    /// let no_purge = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    /// assert!(!no_purge.contains(";PURGE_LINE"));
    /// let e10 = 10.0 * settings.extrusion_per_mm(0.2, profile.filament_diameter);
    /// assert!(no_purge.contains(&format!("E{e10:.5}")));
    /// assert!(no_purge.contains("G1 E0.00000 F2700\n"));
    /// assert!(no_purge.contains(&format!("E{:.5} F2700", settings.retract_length)));
    /// assert!(no_purge.contains("G92 E0"));
    /// assert!(!no_purge.contains("G4 "));
    /// assert!(!no_purge.contains("E-"));
    /// let expected_e = 30.0 * settings.extrusion_per_mm(0.2, profile.filament_diameter);
    /// assert!((GCodeEmitter::estimate_filament_mm(&no_purge) - expected_e).abs() < 1.0e-3);
    ///
    /// let mut flow_settings = settings.clone();
    /// flow_settings.flow_multiplier = 1.5;
    /// let flow_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &flow_settings);
    /// assert!((GCodeEmitter::estimate_filament_mm(&flow_gcode) - expected_e * 1.5).abs() < 1.0e-3);
    ///
    /// let mut dwell_settings = settings.clone();
    /// dwell_settings.retract_pause_ms = 150;
    /// dwell_settings.retract_resume_dwell_ms = 150;
    /// let dwell_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &dwell_settings);
    /// assert!(dwell_gcode.contains("G1 E0.00000 F2700\nG4 P150\n"));
    /// assert!(dwell_gcode.contains("G92 E0\nG4 P150\n"));
    ///
    /// let mut rel_prof = profile.clone();
    /// rel_prof.relative_extrusion = true;
    /// let rel_gcode = GCodeEmitter::emit(&[layer.clone()], &rel_prof, &settings);
    /// assert!(rel_gcode.contains("M83"));
    /// assert!(rel_gcode.contains("G1 E-0.80000 F2700"));
    /// assert!(rel_gcode.contains("G1 E0.80000 F2700"));
    /// assert!((GCodeEmitter::estimate_filament_mm(&rel_gcode) - expected_e).abs() < 1.0e-3);
    ///
    /// let mut ff = PrinterProfile::default();
    /// ff.use_g1_for_travel = true;
    /// ff.dialect = "flashforge-gx".into();
    /// ff.start_gcode = "M118 X{bound_x} Y{bound_y} Z{bound_z} T0\nM104 S{hotend_temp} T0\n".into();
    /// ff.end_gcode = "M104 S0 T0\n".into();
    /// let mut ff_settings = settings.clone();
    /// ff_settings.z_hop = 0.35;
    /// let ff_gcode = GCodeEmitter::emit(&[layer], &ff, &ff_settings);
    /// assert!(!ff_gcode.contains("G0 "));
    /// assert!(ff_gcode.contains("G1 Z0.200 F1200"));
    /// assert!(ff_gcode.contains("G1 Z0.550 F1200"));
    /// assert!(ff_gcode.contains("G1 X10.000 Y10.000 F300"));
    /// assert!(ff_gcode.contains("G1 X20.000 Y10.000 F300 E0."));
    /// assert!(ff_gcode.contains("M118 X20.00 Y20.00 Z0.20 T0"));
    /// for line in ff_gcode.lines().filter(|l| l.starts_with("G1 ") && l.contains(" Z")) {
    ///     assert!(!line.contains(" X") && !line.contains(" Y"), "Z-hop must stay standalone: {line}");
    /// }
    /// ```
    pub fn emit(layers: &[SliceLayer], profile: &PrinterProfile, settings: &SliceSettings) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "; Generated by GSlicer");
        let flow = if settings.flow_multiplier.is_finite() && settings.flow_multiplier > 0.0 {
            settings.flow_multiplier
        } else {
            1.0
        };
        let _ = writeln!(out, "; Layers: {}", layers.len());
        let _ = writeln!(out, "; Layer height: {:.3} mm", settings.layer_height);
        let _ = writeln!(out, "; Infill: {}%", settings.infill_percent);
        let _ = writeln!(out, "; Flow: {:.0}%", flow * 100.0);
        let _ = writeln!(
            out,
            "; First layer speed: {:.1} mm/s",
            settings.first_layer_speed
        );
        let fan_enabled = if profile.binary_fan {
            settings.fan_speed_percent > 50
        } else {
            settings.fan_speed_percent > 0
        };
        if profile.binary_fan && !fan_enabled && settings.fan_speed_percent > 0 {
            let _ = writeln!(
                out,
                "; Fan: 0% (binary fan; requested {}% <= 50% kept off)",
                settings.fan_speed_percent.min(100)
            );
        } else {
            let _ = writeln!(
                out,
                "; Fan: {}% (off first {} layers)",
                settings.fan_speed_percent.min(100),
                settings.fan_disable_layers
            );
        }
        let _ = writeln!(out, "; Adhesion: {}", settings.adhesion_type.as_str());
        let _ = writeln!(out, "; Support: {}", settings.support_type.as_str());
        let _ = writeln!(
            out,
            "; Support placement: {}",
            settings.support_placement.as_str()
        );
        if settings.support_type != crate::settings::SupportType::None {
            let _ = writeln!(out, "; Overhang angle: {:.0} deg", settings.support_overhang_angle);
        }

        let purge_pts = layers
            .first()
            .and_then(|l0| Self::compute_purge_line(l0, profile, settings));

        let mut used_t0 = false;
        let mut used_t1 = false;
        let mut initial_tool: Option<u8> = None;
        let mut max_abs_x = 0.0_f64;
        let mut max_abs_y = 0.0_f64;
        let mut print_min_x = f64::INFINITY;
        let mut print_max_x = f64::NEG_INFINITY;
        let mut print_min_y = f64::INFINITY;
        let mut print_max_y = f64::NEG_INFINITY;
        let mut max_z = 0.0_f64;
        for layer in layers {
            max_z = max_z.max(layer.z);
            for s in &layer.toolpaths {
                max_abs_x = max_abs_x.max(s.start.x.abs()).max(s.end.x.abs());
                max_abs_y = max_abs_y.max(s.start.y.abs()).max(s.end.y.abs());
                print_min_x = print_min_x.min(s.start.x).min(s.end.x);
                print_max_x = print_max_x.max(s.start.x).max(s.end.x);
                print_min_y = print_min_y.min(s.start.y).min(s.end.y);
                print_max_y = print_max_y.max(s.start.y).max(s.end.y);
                if s.kind != MoveKind::Travel {
                    if initial_tool.is_none() {
                        initial_tool = Some(s.tool.min(7));
                    }
                    if s.tool == 0 {
                        used_t0 = true;
                    } else if s.tool == 1 {
                        used_t1 = true;
                    }
                }
            }
        }
        let (bed_min_x, bed_max_x, bed_min_y, bed_max_y) = if profile.uses_center_origin() {
            (
                -profile.bed_width * 0.5 + 4.0,
                profile.bed_width * 0.5 - 4.0,
                -profile.bed_depth * 0.5 + 4.0,
                profile.bed_depth * 0.5 - 4.0,
            )
        } else {
            (4.0, profile.bed_width - 4.0, 4.0, profile.bed_depth - 4.0)
        };
        if used_t0 && used_t1 && print_min_y <= print_max_y {
            let front_y = (print_min_y - 12.0).max(bed_min_y);
            let back_y = (print_max_y + 12.0).min(bed_max_y);
            max_abs_y = max_abs_y.max(front_y.abs()).max(back_y.abs());
        }
        if let Some(pts) = purge_pts {
            for p in pts {
                max_abs_x = max_abs_x.max(p.x.abs());
                max_abs_y = max_abs_y.max(p.y.abs());
            }
        }

        let init_tool = initial_tool.unwrap_or(0);
        let is_flashforge = profile.dialect.eq_ignore_ascii_case("flashforge-gx");
        let dual_standby = used_t0 && used_t1 && settings.tool_standby_temp_drop > 0;
        let start_t0 = if used_t0 {
            let full = profile.effective_tool_temp(0);
            if dual_standby && init_tool != 0 {
                (full - settings.tool_standby_temp_drop).max(120).min(full)
            } else {
                full
            }
        } else {
            0
        };
        let start_t1 = if used_t1 {
            let full = profile.effective_tool_temp(1);
            if dual_standby && init_tool != 1 {
                (full - settings.tool_standby_temp_drop).max(120).min(full)
            } else {
                full
            }
        } else {
            0
        };

        let mut wait_tools = Vec::new();
        if is_flashforge {
            if used_t0 && (!dual_standby || init_tool == 0) {
                wait_tools.push("M6 T0".to_string());
            }
            if used_t1 && (!dual_standby || init_tool == 1) {
                wait_tools.push("M6 T1".to_string());
            }
            if wait_tools.is_empty() {
                wait_tools.push(format!("M6 T{init_tool}"));
            }
        } else {
            if used_t0 && (!dual_standby || init_tool == 0) {
                wait_tools.push(format!("M109 S{start_t0} T0"));
            }
            if used_t1 && (!dual_standby || init_tool == 1) {
                wait_tools.push(format!("M109 S{start_t1} T1"));
            }
        }
        let wait_tools_gcode = wait_tools.join("\n");

        let start_gcode = profile.format_start_gcode_for_tools(
            max_abs_x,
            max_abs_y,
            max_z,
            settings.exhaust_fan_speed,
            start_t0,
            start_t1,
            init_tool,
            &wait_tools_gcode,
        );
        out.push_str(&start_gcode);
        if !start_gcode.is_empty() && !start_gcode.ends_with('\n') {
            out.push('\n');
        }
        let tool_tag = format!("T{init_tool}");
        if init_tool != 0 && !start_gcode.contains(&tool_tag) {
            if is_flashforge {
                let _ = writeln!(out, "M108 T{init_tool}");
            } else {
                let _ = writeln!(out, "T{init_tool}");
            }
        }
        let is_reprap = profile.dialect.eq_ignore_ascii_case("reprap");
        let mut active_cmyk_mix: Option<[f64; 4]> = None;
        if let Some(mix) = settings.cmyk_mix {
            if let Some(norm) = normalize_cmyk_mix(mix) {
                emit_cmyk_mix(&mut out, init_tool, norm, is_reprap, is_flashforge);
                active_cmyk_mix = Some(norm);
            }
        }
        // Explicitly assert extruder mode after start_gcode so any G90 in custom start G-code
        // never leaves the printer in absolute E mode when relative_extrusion is enabled (or vice versa).
        // FlashPrint resets E with G92 E0 at every layer change and retraction cycle in M82 mode.
        let mut e_pos = 0.0_f64;
        if profile.relative_extrusion {
            let _ = writeln!(out, "M83");
        } else {
            let _ = writeln!(out, "M82");
            let _ = writeln!(out, "G92 E0");
        }

        let use_g1_travel = profile.use_g1_for_travel || is_flashforge;
        let travel_cmd = if use_g1_travel { "G1" } else { "G0" };

        // Startup macros can leave the head anywhere, including on an offset bed.
        let mut cur_x = f64::NAN;
        let mut cur_y = f64::NAN;
        let mut prev_extrude_trail: Vec<Vec2> = Vec::new();
        let mut prev_extrude_dir: Option<Vec2>;
        let mut e_residual = 0.0_f64;
        let mut e_since_retract = 0.0_f64;
        let mut active_tool = init_tool;
        let mut retracted = false;
        let mut tool_retracted = [false; 8];
        let mut tool_retract_amt = [0.0_f64; 8];
        let mut z_hopped = false;
        let z_hop = if settings.z_hop.is_finite() && settings.z_hop > 0.0 {
            settings.z_hop
        } else {
            0.0
        };
        let min_retract_travel = settings.retract_min_travel.max(0.0);
        let min_retract_extrusion = settings.retract_min_extrusion.max(0.0);
        let coast_distance = if settings.coast_distance.is_finite() && settings.coast_distance > 0.0 {
            settings.coast_distance
        } else {
            0.0
        };
        let min_e_step = profile.min_extrusion_step.max(0.0);
        let half_width = 0.5 * settings.extrusion_width.max(0.2);
        let raft_offset = if settings.adhesion_type == AdhesionType::Raft {
            settings.raft_layers
        } else {
            0
        };
        let (first_layer_speed, _) = Self::layer_speeds(0, settings);
        let first_layer_f = (first_layer_speed * 60.0).round() as i32;
        let (_, full_travel_speed) = Self::layer_speeds(3, settings);
        let travel_f = (full_travel_speed * 60.0).round() as i32;
        let retract_f = (settings.retract_speed * 60.0).round() as i32;
        let fan_pwm = settings.fan_pwm();

        if let (Some(layer0), Some(pts)) = (layers.first(), purge_pts) {
            let _ = writeln!(out, ";PURGE_LINE");
            if settings.fan_disable_layers > 0 || !fan_enabled {
                let _ = writeln!(out, "M107");
            }
            let mut purge_last_f: Option<i32> = None;
            // Travel to bed edge at safe Z before lowering to first-layer height.
            emit_travel(&mut out, pts[0], travel_f, travel_cmd, is_flashforge, &mut purge_last_f);
            let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer0.z);
            purge_last_f = Some(1200);
            let e_per_mm_purge =
                settings.extrusion_per_mm(layer0.height, profile.filament_diameter) * 3.5 * flow;
            for w in pts.windows(2) {
                emit_extrude_move(
                    &mut out,
                    w[0],
                    w[1],
                    e_per_mm_purge,
                    first_layer_f,
                    profile.relative_extrusion,
                    is_flashforge,
                    min_e_step,
                    &mut e_pos,
                    &mut e_residual,
                    &mut e_since_retract,
                    &mut purge_last_f,
                );
            }
            if settings.retract_length > 0.0 {
                if profile.relative_extrusion {
                    emit_retract(
                        &mut out,
                        -settings.retract_length,
                        retract_f,
                        is_flashforge,
                        &mut purge_last_f,
                    );
                } else {
                    emit_m82_retract(
                        &mut out,
                        &mut e_pos,
                        settings.retract_length,
                        retract_f,
                        is_flashforge,
                        &mut purge_last_f,
                    );
                }
                retracted = true;
                tool_retracted[active_tool as usize] = true;
                tool_retract_amt[active_tool as usize] = settings.retract_length;
                e_since_retract = 0.0;
                if settings.retract_pause_ms > 0 {
                    let _ = writeln!(out, "G4 P{}", settings.retract_pause_ms);
                }
                if z_hop > 0.0 {
                    let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer0.z + z_hop);
                    z_hopped = true;
                }
            } else if !profile.relative_extrusion && e_pos > 1.0e-9 {
                e_pos = 0.0;
                let _ = writeln!(out, "G92 E0");
            }
            cur_x = pts[5].x;
            cur_y = pts[5].y;
        }

        for layer in layers {
            let mut layer_last_f: Option<i32> = None;
            let pause_layer_num = layer.index + 1;
            if layer.index > 0 && settings.pause_layers.contains(&pause_layer_num) {
                let _ = writeln!(out, ";PAUSE_AT_LAYER:{pause_layer_num}");
                if !retracted && settings.retract_length > 0.0 {
                    if profile.relative_extrusion {
                        emit_retract(
                            &mut out,
                            -settings.retract_length,
                            retract_f,
                            is_flashforge,
                            &mut layer_last_f,
                        );
                    } else {
                        emit_m82_retract(
                            &mut out,
                            &mut e_pos,
                            settings.retract_length,
                            retract_f,
                            is_flashforge,
                            &mut layer_last_f,
                        );
                    }
                }
                let pause_z = (layer.z + 5.0).min(profile.bed_height);
                let _ = writeln!(out, "{travel_cmd} Z{pause_z:.3} F1200");
                let park_pt = pause_park_point(
                    print_min_x,
                    print_max_x,
                    print_min_y,
                    print_max_y,
                    bed_min_x,
                    bed_max_x,
                    bed_min_y,
                    bed_max_y,
                );
                emit_travel(
                    &mut out,
                    park_pt,
                    travel_f,
                    travel_cmd,
                    is_flashforge,
                    &mut layer_last_f,
                );
                cur_x = park_pt.x;
                cur_y = park_pt.y;
                prev_extrude_trail.clear();
                let _ = writeln!(out, "M25");
                // Re-assert absolute XYZ and re-home X/Y while Z is still +5 mm above the print
                // so bumps or LCD jogs during a manual filament swap cannot shift layers.
                let _ = writeln!(out, "G90");
                let _ = writeln!(out, "G28 X Y");
                if is_flashforge {
                    let _ = writeln!(out, "M132 X Y A B");
                }
                // After a manual filament swap and purge, re-zero E so the resume does not
                // un-retract onto a freshly primed nozzle.
                e_pos = 0.0;
                e_residual = 0.0;
                e_since_retract = 0.0;
                retracted = false;
                tool_retracted[active_tool as usize] = false;
                tool_retract_amt[active_tool as usize] = 0.0;
                if profile.relative_extrusion {
                    let _ = writeln!(out, "M83");
                } else {
                    let _ = writeln!(out, "M82");
                    let _ = writeln!(out, "G92 E0");
                }
            }
            let target_z = if z_hopped { layer.z + z_hop } else { layer.z };
            let _ = writeln!(
                out,
                ";LAYER:{}\n;Z:{:.3}\n{} Z{:.3} F1200",
                layer.index, layer.z, travel_cmd, target_z
            );
            if !profile.relative_extrusion && layer.index > 0 && !retracted && e_pos > 1.0e-9 {
                e_pos = 0.0;
                let _ = writeln!(out, "G92 E0");
            }
            // Note: FlashForge Adventurer 3 Lite treats M106 as binary ON/OFF; M107 keeps the fan
            // off during the first `fan_disable_layers` layers for bed adhesion and when `fan_enabled` is false.
            if layer.index == 0 && (settings.fan_disable_layers > 0 || !fan_enabled) {
                let _ = writeln!(out, "M107");
            } else if layer.index == settings.fan_disable_layers && fan_enabled {
                if profile.binary_fan {
                    let _ = writeln!(out, "M106");
                } else {
                    let _ = writeln!(out, "M106 S{fan_pwm}");
                }
            }

            if is_flashforge {
                let accel = if layer.index == 0 { 50 } else { 800 };
                let _ = writeln!(out, "M204 S{accel}");
            }
            let speed_layer_idx = if raft_offset > 0 && layer.index >= raft_offset {
                layer.index - raft_offset
            } else {
                layer.index
            };
            let (base_print_v, layer_travel_v) = Self::layer_speeds(speed_layer_idx, settings);
            let base_outer_v = Self::layer_outer_perimeter_speed(speed_layer_idx, settings);
            let cool_scale = if layer.index > 0 {
                Self::layer_cooling_scale(layer, base_print_v, base_outer_v, settings)
            } else {
                1.0
            };
            let min_cool_v = 5.0_f64.min(base_print_v);
            let layer_print_v = (base_print_v * cool_scale).max(min_cool_v);
            let layer_outer_v = (base_outer_v * cool_scale).max(5.0_f64.min(base_outer_v));
            let layer_print_f = (layer_print_v * 60.0).round() as i32;
            let layer_outer_f = (layer_outer_v * 60.0).round() as i32;
            let layer_travel_f = (layer_travel_v * 60.0).round() as i32;
            let mut last_f: Option<i32> = Some(1200);
            prev_extrude_dir = None;
            prev_extrude_trail.clear();
            let e_per_mm = settings.extrusion_per_mm(layer.height, profile.filament_diameter) * flow;
            // Layers 1+ carry only the wipe wall in `skirt`; on layer 0 it is the wall's floor.
            let wall_rings: &[crate::Polyline2D] = if settings.adhesion_type == AdhesionType::WipeWall {
                &layer.skirt
            } else {
                &[]
            };
            let mut exit_wrap_pending = false;

            for (tp_idx, s) in layer.toolpaths.iter().enumerate() {
                if s.kind == MoveKind::Travel {
                    let mut d = s.start.distance_to(s.end);
                    for next_tp in &layer.toolpaths[tp_idx + 1..] {
                        if next_tp.kind != MoveKind::Travel {
                            break;
                        }
                        d += next_tp.start.distance_to(next_tp.end);
                    }
                    let run_start = tp_idx == 0 || layer.toolpaths[tp_idx - 1].kind != MoveKind::Travel;
                    if run_start {
                        // A run is wall-bound when it touches the wipe wall: it goes there to print
                        // the wall or wipes along it on the way to another island.
                        exit_wrap_pending = coast_distance > 0.0
                            && !wall_rings.is_empty()
                            && layer.toolpaths[tp_idx..]
                                .iter()
                                .take_while(|t| t.kind == MoveKind::Travel)
                                .any(|t| on_rings(t.end, wall_rings, 2.0 * half_width));
                    }
                    if !retracted
                        && settings.retract_length > 0.0
                        && d >= min_retract_travel
                        && e_since_retract >= min_retract_extrusion
                    {
                        if profile.relative_extrusion {
                            emit_retract(
                                &mut out,
                                -settings.retract_length,
                                retract_f,
                                is_flashforge,
                                &mut last_f,
                            );
                        } else {
                            emit_m82_retract(
                                &mut out,
                                &mut e_pos,
                                settings.retract_length,
                                retract_f,
                                is_flashforge,
                                &mut last_f,
                            );
                        }
                        retracted = true;
                        tool_retracted[active_tool as usize] = true;
                        tool_retract_amt[active_tool as usize] = settings.retract_length;
                        e_since_retract = 0.0;
                        if settings.retract_pause_ms > 0 {
                            let _ = writeln!(out, "G4 P{}", settings.retract_pause_ms);
                        }
                        if let Some(pt) = emit_trail_edge_wrap(
                            &mut out,
                            &prev_extrude_trail,
                            &layer.contours,
                            half_width,
                            coast_distance,
                            layer.index % 2 == 0,
                            layer_travel_f,
                            travel_cmd,
                            is_flashforge,
                            &mut last_f,
                        ) {
                            cur_x = pt.x;
                            cur_y = pt.y;
                        }
                        prev_extrude_trail.clear();
                        if z_hop > 0.0 && !z_hopped {
                            let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer.z + z_hop);
                            last_f = Some(1200);
                            z_hopped = true;
                        }
                    }
                    if exit_wrap_pending {
                        let from = if cur_x.is_finite() && cur_y.is_finite() {
                            Vec2::new(cur_x, cur_y)
                        } else {
                            s.start
                        };
                        // Once the nozzle is outside the model there is no edge left to wrap at.
                        if !point_in_solid(from, &layer.contours)
                            || emit_model_exit_wrap(
                                &mut out,
                                from,
                                s.end,
                                &layer.contours,
                                half_width,
                                coast_distance,
                                layer.index % 2 == 0,
                                layer_travel_f,
                                travel_cmd,
                                is_flashforge,
                                &mut last_f,
                            )
                            .is_some()
                        {
                            exit_wrap_pending = false;
                        }
                    }
                    emit_travel(&mut out, s.end, layer_travel_f, travel_cmd, is_flashforge, &mut last_f);
                    cur_x = s.end.x;
                    cur_y = s.end.y;
                    prev_extrude_dir = None;
                    prev_extrude_trail.clear();
                } else {
                    let target_tool = s.tool.min(7);
                    if target_tool != active_tool {
                        let out_idx = active_tool as usize;
                        let park_retract = settings.tool_change_retract.max(settings.retract_length);
                        let already = if retracted {
                            tool_retract_amt[out_idx]
                        } else {
                            0.0
                        };
                        let delta = (park_retract - already).max(0.0);
                        if delta > 1.0e-6 {
                            if profile.relative_extrusion {
                                emit_retract(&mut out, -delta, retract_f, is_flashforge, &mut last_f);
                            } else {
                                emit_m82_retract(
                                    &mut out,
                                    &mut e_pos,
                                    delta,
                                    retract_f,
                                    is_flashforge,
                                    &mut last_f,
                                );
                            }
                        }
                        if park_retract > 1.0e-6 {
                            tool_retracted[out_idx] = true;
                            tool_retract_amt[out_idx] = park_retract;
                        }
                        e_since_retract = 0.0;
                        if let Some(pt) = emit_trail_edge_wrap(
                            &mut out,
                            &prev_extrude_trail,
                            &layer.contours,
                            half_width,
                            coast_distance,
                            layer.index % 2 == 0,
                            layer_travel_f,
                            travel_cmd,
                            is_flashforge,
                            &mut last_f,
                        ) {
                            cur_x = pt.x;
                            cur_y = pt.y;
                        }
                        prev_extrude_trail.clear();
                        prev_extrude_dir = None;

                        if z_hop > 0.0 && !z_hopped {
                            let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer.z + z_hop);
                            last_f = Some(1200);
                            z_hopped = true;
                        }
                        if settings.tool_standby_temp_drop > 0 {
                            let active_tgt = profile.effective_tool_temp(active_tool);
                            let standby = (active_tgt - settings.tool_standby_temp_drop)
                                .max(120)
                                .min(active_tgt);
                            let _ = writeln!(out, "M104 S{standby} T{active_tool}");
                        }
                        if is_flashforge {
                            let _ = writeln!(out, "M108 T{target_tool}");
                        } else {
                            let _ = writeln!(out, "T{target_tool}");
                        }
                        if !profile.relative_extrusion {
                            e_pos = 0.0;
                            let _ = writeln!(out, "G92 E0");
                        }
                        e_residual = 0.0;
                        active_tool = target_tool;
                        retracted = tool_retracted[active_tool as usize];
                        // Park beyond the wipe wall in Y before waiting to reheat so neither side-by-side
                        // nozzle hovers over the model during the switch; any drool wipes across the wall on return.
                        let park_pt = if print_min_y <= print_max_y {
                            let front_y = (print_min_y - 12.0).max(bed_min_y);
                            let back_y = (print_max_y + 12.0).min(bed_max_y);
                            let front_clear = print_min_y - front_y;
                            let back_clear = back_y - print_max_y;
                            let mid_y = 0.5 * (print_min_y + print_max_y);
                            let park_y = if s.start.y <= mid_y && front_clear >= 4.0 {
                                front_y
                            } else if back_clear >= 4.0 {
                                back_y
                            } else if front_clear >= back_clear {
                                front_y
                            } else {
                                back_y
                            };
                            Vec2::new(s.start.x.clamp(bed_min_x, bed_max_x), park_y)
                        } else {
                            s.start
                        };
                        if !Vec2::new(cur_x, cur_y).approx_eq(park_pt, 1.0e-4) {
                            emit_travel(&mut out, park_pt, layer_travel_f, travel_cmd, is_flashforge, &mut last_f);
                            cur_x = park_pt.x;
                            cur_y = park_pt.y;
                            prev_extrude_dir = None;
                            prev_extrude_trail.clear();
                        }
                        if settings.tool_standby_temp_drop > 0 {
                            let new_tgt = profile.effective_tool_temp(target_tool);
                            let _ = writeln!(out, "M104 S{new_tgt} T{target_tool}");
                            if is_flashforge {
                                let _ = writeln!(out, "M6 T{target_tool}");
                            } else {
                                let _ = writeln!(out, "M109 S{new_tgt} T{target_tool}");
                            }
                        }
                    }

                    if !Vec2::new(cur_x, cur_y).approx_eq(s.start, 1.0e-4) {
                        let jump_d = Vec2::new(cur_x, cur_y).distance_to(s.start);
                        if !retracted
                            && settings.retract_length > 0.0
                            && jump_d >= min_retract_travel
                            && e_since_retract >= min_retract_extrusion
                        {
                            if profile.relative_extrusion {
                                emit_retract(
                                    &mut out,
                                    -settings.retract_length,
                                    retract_f,
                                    is_flashforge,
                                    &mut last_f,
                                );
                            } else {
                                emit_m82_retract(
                                    &mut out,
                                    &mut e_pos,
                                    settings.retract_length,
                                    retract_f,
                                    is_flashforge,
                                    &mut last_f,
                                );
                            }
                            retracted = true;
                            tool_retracted[active_tool as usize] = true;
                            tool_retract_amt[active_tool as usize] = settings.retract_length;
                            e_since_retract = 0.0;
                            if settings.retract_pause_ms > 0 {
                                let _ = writeln!(out, "G4 P{}", settings.retract_pause_ms);
                            }
                            emit_trail_edge_wrap(
                                &mut out,
                                &prev_extrude_trail,
                                &layer.contours,
                                half_width,
                                coast_distance,
                                layer.index % 2 == 0,
                                layer_travel_f,
                                travel_cmd,
                                is_flashforge,
                                &mut last_f,
                            );
                            prev_extrude_trail.clear();
                            if z_hop > 0.0 && !z_hopped {
                                let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer.z + z_hop);
                                last_f = Some(1200);
                                z_hopped = true;
                            }
                        }
                        emit_travel(&mut out, s.start, layer_travel_f, travel_cmd, is_flashforge, &mut last_f);
                        cur_x = s.start.x;
                        cur_y = s.start.y;
                        prev_extrude_dir = None;
                        prev_extrude_trail.clear();
                    }
                    if z_hopped {
                        let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer.z);
                        last_f = Some(1200);
                        z_hopped = false;
                    }
                    let un_amt = tool_retract_amt[active_tool as usize];
                    if retracted && un_amt > 1.0e-6 {
                        if profile.relative_extrusion {
                            emit_retract(
                                &mut out,
                                un_amt,
                                retract_f,
                                is_flashforge,
                                &mut last_f,
                            );
                        } else {
                            e_pos += un_amt;
                            emit_retract(&mut out, e_pos, retract_f, is_flashforge, &mut last_f);
                            e_pos = 0.0;
                            let _ = writeln!(out, "G92 E0");
                        }
                        if settings.retract_resume_dwell_ms > 0 {
                            let _ = writeln!(out, "G4 P{}", settings.retract_resume_dwell_ms);
                        }
                        retracted = false;
                        tool_retracted[active_tool as usize] = false;
                        tool_retract_amt[active_tool as usize] = 0.0;
                    } else if retracted {
                        retracted = false;
                        tool_retracted[active_tool as usize] = false;
                        tool_retract_amt[active_tool as usize] = 0.0;
                    }
                    let seg_len = s.start.distance_to(s.end);
                    if seg_len > 1.0e-6 {
                        if let Some(raw_mix) = s.cmyk_mix {
                            if let Some(norm) = normalize_cmyk_mix(raw_mix) {
                                let changed = active_cmyk_mix.is_none_or(|prev| {
                                    prev.iter()
                                        .zip(norm.iter())
                                        .any(|(a, b)| (a - b).abs() > 1.0e-3)
                                });
                                if changed {
                                    emit_cmyk_mix(
                                        &mut out,
                                        active_tool,
                                        norm,
                                        is_reprap,
                                        is_flashforge,
                                    );
                                    active_cmyk_mix = Some(norm);
                                }
                            }
                        }
                        let cur_dir = Vec2::new(
                            (s.end.x - s.start.x) / seg_len,
                            (s.end.y - s.start.y) / seg_len,
                        );
                        let next_dir = layer.toolpaths.get(tp_idx + 1).and_then(|nxt| {
                            if nxt.kind == MoveKind::Travel || !s.end.approx_eq(nxt.start, 1.0e-4) {
                                return None;
                            }
                            let nl = nxt.start.distance_to(nxt.end);
                            (nl > 1.0e-6).then(|| {
                                Vec2::new((nxt.end.x - nxt.start.x) / nl, (nxt.end.y - nxt.start.y) / nl)
                            })
                        });
                        let base_seg_f = match s.speed_override {
                            Some(v) if v > 0.0 => (v * 60.0).round() as i32,
                            _ if s.kind == MoveKind::OuterPerimeter => layer_outer_f,
                            _ => layer_print_f,
                        };
                        let seg_f = if s.speed_override.is_some()
                            || matches!(
                                s.kind,
                                MoveKind::Perimeter | MoveKind::OuterPerimeter | MoveKind::Skirt
                            )
                        {
                            base_seg_f
                        } else {
                            let scale = corner_speed_scale(prev_extrude_dir, cur_dir, next_dir);
                            ((base_seg_f as f64) * scale)
                                .round()
                                .max((min_cool_v * 60.0).round()) as i32
                        };
                        let seg_flow = s.flow_override.filter(|f| f.is_finite() && *f > 0.0).unwrap_or(1.0);
                        emit_extrude_move(
                            &mut out,
                            s.start,
                            s.end,
                            e_per_mm * seg_flow,
                            seg_f,
                            profile.relative_extrusion,
                            is_flashforge,
                            min_e_step,
                            &mut e_pos,
                            &mut e_residual,
                            &mut e_since_retract,
                            &mut last_f,
                        );
                        cur_x = s.end.x;
                        cur_y = s.end.y;
                        if prev_extrude_trail.is_empty()
                            || !prev_extrude_trail.last().is_some_and(|p| p.approx_eq(s.start, 1.0e-4))
                        {
                            prev_extrude_trail.clear();
                            prev_extrude_trail.push(s.start);
                        }
                        prev_extrude_trail.push(s.end);
                        prev_extrude_dir = Some(cur_dir);
                    }
                }
            }
            if !prev_extrude_trail.is_empty() && coast_distance > 0.0 {
                if let Some(pt) = emit_trail_edge_wrap(
                    &mut out,
                    &prev_extrude_trail,
                    &layer.contours,
                    half_width,
                    coast_distance,
                    layer.index % 2 == 0,
                    layer_travel_f,
                    travel_cmd,
                    is_flashforge,
                    &mut last_f,
                ) {
                    cur_x = pt.x;
                    cur_y = pt.y;
                }
                prev_extrude_trail.clear();
            }
        }

        // Snap any trailing ooze string with a fast horizontal travel before end_gcode drops the bed.
        if !layers.is_empty() && (e_pos > 1.0e-6 || e_since_retract > 1.0e-6 || retracted) {
            let mut end_last_f: Option<i32> = None;
            let min_x = if profile.uses_center_origin() {
                -profile.bed_width * 0.5 + 2.0
            } else {
                2.0
            };
            let max_x = if profile.uses_center_origin() {
                profile.bed_width * 0.5 - 2.0
            } else {
                profile.bed_width - 2.0
            };
            let break_x = if cur_x + 12.0 <= max_x {
                cur_x + 12.0
            } else {
                (cur_x - 12.0).max(min_x)
            };
            out.push_str(";END_WIPE\n");
            emit_travel(
                &mut out,
                Vec2::new(break_x, cur_y),
                travel_f,
                travel_cmd,
                is_flashforge,
                &mut end_last_f,
            );
        }
        out.push_str(&profile.format_end_gcode());
        out
    }

    /// Estimates total print duration in seconds from sliced toolpaths and speeds.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, MoveKind, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// assert_eq!(GCodeEmitter::estimate_print_time_sec(&[], &SliceSettings::default()), 0);
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(50.0, 0.0), MoveKind::Perimeter));
    /// assert!(GCodeEmitter::estimate_print_time_sec(&[layer], &SliceSettings::default()) >= 1);
    /// ```
    pub fn estimate_print_time_sec(layers: &[SliceLayer], settings: &SliceSettings) -> u32 {
        if layers.is_empty() {
            return 0;
        }
        let raft_offset = if settings.adhesion_type == AdhesionType::Raft {
            settings.raft_layers
        } else {
            0
        };
        let mut total_sec = 0.0_f64;
        for layer in layers {
            total_sec += 0.5;
            let speed_layer_idx = if raft_offset > 0 && layer.index >= raft_offset {
                layer.index - raft_offset
            } else {
                layer.index
            };
            let (base_v, layer_travel_v) = Self::layer_speeds(speed_layer_idx, settings);
            let base_outer_v = Self::layer_outer_perimeter_speed(speed_layer_idx, settings);
            let cool_scale = if layer.index > 0 {
                Self::layer_cooling_scale(layer, base_v, base_outer_v, settings)
            } else {
                1.0
            };
            let layer_v = (base_v * cool_scale).max(5.0_f64.min(base_v));
            let layer_outer_v = (base_outer_v * cool_scale).max(5.0_f64.min(base_outer_v));
            for seg in &layer.toolpaths {
                let dist = seg.start.distance_to(seg.end);
                match seg.kind {
                    MoveKind::Travel => total_sec += dist / layer_travel_v,
                    _ => {
                        let v = match seg.speed_override {
                            Some(ov) if ov > 0.0 => ov,
                            _ if seg.kind == MoveKind::OuterPerimeter => layer_outer_v,
                            _ => layer_v,
                        };
                        total_sec += dist / v;
                    }
                }
            }
        }
        (total_sec.ceil() as u32).max(1)
    }

    /// Writes G-code text to a file on disk.
    pub fn write_file(path: impl AsRef<Path>, gcode: &str) -> std::io::Result<()> {
        fs::write(path, gcode)
    }

    /// Sums net extruded filament length in millimeters across `M82` (absolute) and `M83` (relative) `G1 E` moves.
    ///
    /// ```
    /// use gslicer::GCodeEmitter;
    /// let rel_sample = "\
    /// M83\n\
    /// ; header comment\n\
    /// G0 X10 Y10 F7200 ; ignore G0\n\
    /// G1 X20 Y10 E1.25000 F3000 ; extrude\n\
    /// G1 E-0.80000 F2100 ; retract\n\
    /// ; G1 X30 E99.0 ; commented out\n\
    /// G1 E0.80000 F2100 ; unretract\n\
    /// G1 X20 Y20 E0.75000 F3000\n\
    /// G10 P0 S200 ; ignore G10\n";
    /// assert!((GCodeEmitter::estimate_filament_mm(rel_sample) - 2.0).abs() < 1.0e-6);
    ///
    /// let abs_sample = "\
    /// M82\n\
    /// G92 E0\n\
    /// G1 X20 Y10 E1.25000 F3000\n\
    /// G1 E0.45000 F2100\n\
    /// G1 E1.25000 F2100\n\
    /// G1 X20 Y20 E2.00000 F3000\n\
    /// G92 E0\n\
    /// G1 X30 Y20 E0.50000 F3000\n";
    /// assert!((GCodeEmitter::estimate_filament_mm(abs_sample) - 2.5).abs() < 1.0e-6);
    /// assert_eq!(GCodeEmitter::estimate_filament_mm(""), 0.0);
    /// ```
    pub fn estimate_filament_mm(gcode: &str) -> f64 {
        let mut total = 0.0_f64;
        let mut relative = false;
        let mut cur_e = 0.0_f64;

        for raw_line in gcode.lines() {
            let line = raw_line.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut tokens = line.split_whitespace();
            let Some(cmd) = tokens.next() else {
                continue;
            };
            match cmd {
                "M82" => relative = false,
                "M83" => relative = true,
                "G92" => {
                    if let Some(val) = parse_e_arg(tokens) {
                        cur_e = val;
                    }
                }
                "G1" => {
                    if let Some(val) = parse_e_arg(tokens) {
                        if relative {
                            total += val;
                            cur_e += val;
                        } else {
                            total += val - cur_e;
                            cur_e = val;
                        }
                    }
                }
                _ => {}
            }
        }
        total
    }

    /// Sums extruded filament in millimeters separately for `[T0, T1]` across `T0`/`T1` and `M108 T0`/`T1` switches.
    ///
    /// ```
    /// use gslicer::GCodeEmitter;
    /// let gcode = "\
    /// M82\n\
    /// G92 E0\n\
    /// M108 T0\n\
    /// G1 X10 Y0 E2.5000 F1200\n\
    /// M108 T1\n\
    /// G92 E0\n\
    /// G1 X20 Y0 E1.2500 F1200\n";
    /// let [t0, t1] = GCodeEmitter::estimate_filament_mm_by_tool(gcode);
    /// assert!((t0 - 2.5).abs() < 1.0e-6);
    /// assert!((t1 - 1.25).abs() < 1.0e-6);
    /// ```
    pub fn estimate_filament_mm_by_tool(gcode: &str) -> [f64; 2] {
        let mut totals = [0.0_f64; 2];
        let mut relative = false;
        let mut active_tool = 0usize;
        let mut cur_e = [0.0_f64; 2];

        for raw_line in gcode.lines() {
            let line = raw_line.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut tokens = line.split_whitespace();
            let Some(cmd) = tokens.next() else {
                continue;
            };
            match cmd {
                "M82" => relative = false,
                "M83" => relative = true,
                "T0" => active_tool = 0,
                "T1" => active_tool = 1,
                "M108" => {
                    for tok in tokens {
                        if tok.eq_ignore_ascii_case("T0") {
                            active_tool = 0;
                        } else if tok.eq_ignore_ascii_case("T1") {
                            active_tool = 1;
                        }
                    }
                }
                "G92" => {
                    if let Some(val) = parse_e_arg(tokens) {
                        cur_e[active_tool] = val;
                    }
                }
                "G1" => {
                    if let Some(val) = parse_e_arg(tokens) {
                        if relative {
                            totals[active_tool] += val;
                            cur_e[active_tool] += val;
                        } else {
                            totals[active_tool] += val - cur_e[active_tool];
                            cur_e[active_tool] = val;
                        }
                    }
                }
                _ => {}
            }
        }
        totals
    }
}

fn ramp_print_speed(layer_index: usize, first_v: f64, target_v: f64) -> f64 {
    if target_v <= first_v {
        target_v
    } else {
        (first_v + 10.0 * (layer_index as f64)).min(target_v)
    }
}

fn ramp_speed(layer_index: usize, first_v: f64, target_v: f64) -> f64 {
    match layer_index {
        0 => first_v,
        1 => first_v + (target_v - first_v) / 3.0,
        2 => first_v + (target_v - first_v) * (2.0 / 3.0),
        _ => target_v,
    }
}

fn parse_e_arg<'a>(tokens: impl Iterator<Item = &'a str>) -> Option<f64> {
    for tok in tokens {
        if let Some(rest) = tok.strip_prefix('E').or_else(|| tok.strip_prefix('e')) {
            if let Ok(val) = rest.parse::<f64>() {
                if val.is_finite() {
                    return Some(val);
                }
            }
            return None;
        }
    }
    None
}

fn emit_travel(
    out: &mut String,
    pt: Vec2,
    feedrate: i32,
    travel_cmd: &str,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) {
    if is_flashforge || *last_f != Some(feedrate) {
        let _ = writeln!(out, "{travel_cmd} X{:.3} Y{:.3} F{feedrate}", pt.x, pt.y);
        *last_f = Some(feedrate);
    } else {
        let _ = writeln!(out, "{travel_cmd} X{:.3} Y{:.3}", pt.x, pt.y);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_extrude_move(
    out: &mut String,
    from: Vec2,
    to: Vec2,
    e_per_mm: f64,
    feedrate: i32,
    relative_extrusion: bool,
    is_flashforge: bool,
    min_e_step: f64,
    e_pos: &mut f64,
    e_residual: &mut f64,
    e_since_retract: &mut f64,
    last_f: &mut Option<i32>,
) {
    let seg_len = from.distance_to(to);
    if seg_len <= 1.0e-6 {
        return;
    }
    let delta_e = seg_len * e_per_mm;
    *e_since_retract += delta_e;
    let raw = delta_e + *e_residual;
    if min_e_step > 0.0 && raw < min_e_step {
        *e_residual = raw;
        emit_travel(out, to, feedrate, "G1", is_flashforge, last_f);
        return;
    }
    if relative_extrusion {
        let quant = (raw * 100_000.0).round() / 100_000.0;
        *e_residual = raw - quant;
        if quant > 0.0 {
            emit_extrude(out, to, quant, feedrate, is_flashforge, last_f);
        } else {
            emit_travel(out, to, feedrate, "G1", is_flashforge, last_f);
        }
    } else {
        *e_pos += raw;
        *e_residual = 0.0;
        emit_extrude(out, to, *e_pos, feedrate, is_flashforge, last_f);
    }
}

fn emit_extrude(
    out: &mut String,
    pt: Vec2,
    e_val: f64,
    feedrate: i32,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) {
    if is_flashforge {
        let _ = writeln!(out, "G1 X{:.3} Y{:.3} F{feedrate} E{e_val:.4}", pt.x, pt.y);
        *last_f = Some(feedrate);
    } else if *last_f != Some(feedrate) {
        let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{e_val:.5} F{feedrate}", pt.x, pt.y);
        *last_f = Some(feedrate);
    } else {
        let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{e_val:.5}", pt.x, pt.y);
    }
}

fn emit_retract(
    out: &mut String,
    e_val: f64,
    feedrate: i32,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) {
    if is_flashforge {
        let _ = writeln!(out, "G1 E{e_val:.4} F{feedrate}");
    } else {
        let _ = writeln!(out, "G1 E{e_val:.5} F{feedrate}");
    }
    *last_f = Some(feedrate);
}

fn pause_park_point(
    print_min_x: f64,
    print_max_x: f64,
    print_min_y: f64,
    print_max_y: f64,
    bed_min_x: f64,
    bed_max_x: f64,
    bed_min_y: f64,
    bed_max_y: f64,
) -> Vec2 {
    if print_min_y > print_max_y || print_min_x > print_max_x {
        return Vec2::new(bed_min_x, bed_min_y);
    }
    let candidates = [
        Vec2::new(bed_min_x, bed_min_y),
        Vec2::new(bed_max_x, bed_min_y),
        Vec2::new(bed_min_x, bed_max_y),
        Vec2::new(bed_max_x, bed_max_y),
    ];
    let clearance = |p: Vec2| -> f64 {
        let dx = (print_min_x - p.x).max(p.x - print_max_x).max(0.0);
        let dy = (print_min_y - p.y).max(p.y - print_max_y).max(0.0);
        (dx * dx + dy * dy).sqrt()
    };
    if clearance(candidates[0]) >= 8.0 {
        return candidates[0];
    }
    candidates
        .into_iter()
        .max_by(|a, b| clearance(*a).total_cmp(&clearance(*b)))
        .unwrap_or(candidates[0])
}

fn emit_m82_retract(
    out: &mut String,
    e_pos: &mut f64,
    retract_len: f64,
    retract_f: i32,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) {
    if *e_pos < retract_len {
        *e_pos = retract_len;
        if is_flashforge {
            let _ = writeln!(out, "G92 E{retract_len:.4}");
        } else {
            let _ = writeln!(out, "G92 E{retract_len:.5}");
        }
    }
    *e_pos -= retract_len;
    emit_retract(out, *e_pos, retract_f, is_flashforge, last_f);
}

fn normalize_cmyk_mix(mix: [f64; 4]) -> Option<[f64; 4]> {
    if mix.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return None;
    }
    let sum = mix.iter().sum::<f64>();
    if sum <= 1.0e-6 {
        return None;
    }
    Some([mix[0] / sum, mix[1] / sum, mix[2] / sum, mix[3] / sum])
}

fn emit_cmyk_mix(
    out: &mut String,
    tool: u8,
    mix: [f64; 4],
    is_reprap: bool,
    is_flashforge: bool,
) {
    let [c, m, y, k] = mix;
    if is_reprap {
        let _ = writeln!(out, "M567 P{tool} E{c:.3}:{m:.3}:{y:.3}:{k:.3}");
    } else if !is_flashforge {
        let _ = writeln!(out, "M163 S0 P{c:.3}");
        let _ = writeln!(out, "M163 S1 P{m:.3}");
        let _ = writeln!(out, "M163 S2 P{y:.3}");
        let _ = writeln!(out, "M163 S3 P{k:.3}");
        let _ = writeln!(out, "M164 S{tool}");
    }
}

fn point_in_solid(pt: Vec2, contours: &[crate::Polyline2D]) -> bool {
    let mut inside = false;
    for c in contours {
        if c.closed && c.points.len() >= 3 && crate::support::point_in_contour(pt, c) {
            inside = !inside;
        }
    }
    inside
}

fn emit_trail_retrace(
    out: &mut String,
    trail: &[Vec2],
    coast_distance: f64,
    travel_f: i32,
    travel_cmd: &str,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) -> Option<Vec2> {
    let total_len: f64 = trail.windows(2).map(|w| w[0].distance_to(w[1])).sum();
    if total_len <= 1.0e-4 {
        return None;
    }
    let is_closed = trail.len() >= 3 && trail[0].approx_eq(*trail.last().unwrap(), 1.0e-3);
    let mut rem = coast_distance;
    let mut cur: Vec2;
    let mut final_pt: Option<Vec2> = None;

    if is_closed {
        let m = trail.len() - 1;
        let mut idx = 0usize;
        cur = trail[0];
        for _ in 0..512 {
            if rem <= 1.0e-4 {
                break;
            }
            let next_idx = (idx + m - 1) % m;
            let next_pt = trail[next_idx];
            let seg_len = cur.distance_to(next_pt);
            if seg_len < 1.0e-4 {
                idx = next_idx;
                cur = next_pt;
                continue;
            }
            if seg_len <= rem {
                emit_travel(out, next_pt, travel_f, travel_cmd, is_flashforge, last_f);
                cur = next_pt;
                final_pt = Some(next_pt);
                idx = next_idx;
                rem -= seg_len;
            } else {
                let t = rem / seg_len;
                let pt = Vec2::new(cur.x + (next_pt.x - cur.x) * t, cur.y + (next_pt.y - cur.y) * t);
                emit_travel(out, pt, travel_f, travel_cmd, is_flashforge, last_f);
                final_pt = Some(pt);
                break;
            }
        }
    } else {
        let mut idx = trail.len() - 1;
        let mut dir: isize = -1;
        cur = trail[idx];
        for _ in 0..512 {
            if rem <= 1.0e-4 {
                break;
            }
            if idx == 0 {
                dir = 1;
            } else if idx == trail.len() - 1 {
                dir = -1;
            }
            let next_idx = (idx as isize + dir) as usize;
            let next_pt = trail[next_idx];
            let seg_len = cur.distance_to(next_pt);
            if seg_len < 1.0e-4 {
                idx = next_idx;
                cur = next_pt;
                continue;
            }
            if seg_len <= rem {
                emit_travel(out, next_pt, travel_f, travel_cmd, is_flashforge, last_f);
                cur = next_pt;
                final_pt = Some(next_pt);
                idx = next_idx;
                rem -= seg_len;
            } else {
                let t = rem / seg_len;
                let pt = Vec2::new(cur.x + (next_pt.x - cur.x) * t, cur.y + (next_pt.y - cur.y) * t);
                emit_travel(out, pt, travel_f, travel_cmd, is_flashforge, last_f);
                final_pt = Some(pt);
                break;
            }
        }
    }
    final_pt
}

/// Printed area an **Edge Wrap** orbit must stay on.
///
/// A point is on the surface when it lies inside the layer's closed solid `contours`, or within
/// `half_width` of the `bead` centerline just extruded. The bead is what lets a wrap orbit on a
/// structure one bead wide, such as a wipe-wall ring or a thin wall, where no circle fits inside
/// the model contours. An outer perimeter's bead lies inside its contour, so adding the bead never
/// lets a wrap leave the model.
struct WrapSurface<'a> {
    contours: &'a [crate::Polyline2D],
    bead: &'a [Vec2],
    half_width: f64,
}

impl WrapSurface<'_> {
    fn contains(&self, pt: Vec2) -> bool {
        point_in_solid(pt, self.contours)
            || self
                .bead
                .windows(2)
                .any(|w| dist_to_segment(pt, w[0], w[1]) <= self.half_width)
    }
}

fn dist_to_segment(pt: Vec2, a: Vec2, b: Vec2) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1.0e-18 {
        return pt.distance_to(a);
    }
    let t = (((pt.x - a.x) * dx + (pt.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    pt.distance_to(Vec2::new(a.x + dx * t, a.y + dy * t))
}

/// Emits **Edge Wrap**: tight octagonal orbits totaling `distance` mm that start and pass through
/// `at`, winding the residual string onto printed plastic before the nozzle crosses a gap.
///
/// The octagon is the largest of a few radii (0.45 down to 0.10 mm) whose vertices all lie on
/// `surface`. Circles to the left, right and behind `heading` are tried, so an orbit never pokes
/// ahead into the gap the nozzle is about to cross. Returns the last point, or `None` when no
/// octagon fits.
#[allow(clippy::too_many_arguments)]
fn emit_edge_wrap(
    out: &mut String,
    at: Vec2,
    heading: Vec2,
    surface: &WrapSurface,
    distance: f64,
    ccw: bool,
    travel_f: i32,
    travel_cmd: &str,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) -> Option<Vec2> {
    if distance <= 1.0e-6 {
        return None;
    }
    let p = at;
    let (tx, ty) = (heading.x, heading.y);
    let (nlx, nly) = (-ty, tx);
    let (nrx, nry) = (ty, -tx);

    const SIDES: usize = 8;
    let step_angle = (2.0 * std::f64::consts::PI / SIDES as f64) * if ccw { 1.0 } else { -1.0 };

    let s = std::f64::consts::FRAC_1_SQRT_2;
    let mut chosen = None;
    'outer: for r in [0.45_f64, 0.30, 0.20, 0.15, 0.10] {
        let candidates = [
            (p.x + nlx * r, p.y + nly * r),
            (p.x + nrx * r, p.y + nry * r),
            (p.x + (nlx - tx) * (r * s), p.y + (nly - ty) * (r * s)),
            (p.x + (nrx - tx) * (r * s), p.y + (nry - ty) * (r * s)),
            (p.x - tx * r, p.y - ty * r),
        ];
        for (cx, cy) in candidates {
            let base_angle = (p.y - cy).atan2(p.x - cx);
            let fits = (1..SIDES).all(|step| {
                let a = base_angle + step_angle * (step as f64);
                surface.contains(Vec2::new(cx + r * a.cos(), cy + r * a.sin()))
            });
            if fits {
                chosen = Some((cx, cy, r));
                break 'outer;
            }
        }
    }
    let (cx, cy, r) = chosen?;

    let base_angle = (p.y - cy).atan2(p.x - cx);
    let mut rem = distance;
    let mut cur = p;
    let mut final_pt: Option<Vec2> = None;
    for step in 1..=4096usize {
        if rem <= 1.0e-4 {
            break;
        }
        let a = base_angle + step_angle * (step as f64);
        let next_pt = Vec2::new(cx + r * a.cos(), cy + r * a.sin());
        let seg_len = cur.distance_to(next_pt);
        if seg_len < 1.0e-4 {
            cur = next_pt;
            continue;
        }
        if seg_len <= rem {
            emit_travel(out, next_pt, travel_f, travel_cmd, is_flashforge, last_f);
            cur = next_pt;
            final_pt = Some(next_pt);
            rem -= seg_len;
        } else {
            let t = rem / seg_len;
            let pt = Vec2::new(cur.x + (next_pt.x - cur.x) * t, cur.y + (next_pt.y - cur.y) * t);
            emit_travel(out, pt, travel_f, travel_cmd, is_flashforge, last_f);
            final_pt = Some(pt);
            break;
        }
    }
    final_pt
}

/// Emits **Edge Wrap** at the end of `trail`, the extrusion just finished, after retract.
///
/// The orbit may use the model `contours` and the `trail` bead itself, so it works the same on the
/// model, on the wipe wall and on the prime tower. When no octagon fits, such as on a trail too
/// short to hold one, the nozzle retraces backward along `trail` so it stays on the extruded bead.
#[allow(clippy::too_many_arguments)]
fn emit_trail_edge_wrap(
    out: &mut String,
    trail: &[Vec2],
    contours: &[crate::Polyline2D],
    half_width: f64,
    coast_distance: f64,
    ccw: bool,
    travel_f: i32,
    travel_cmd: &str,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) -> Option<Vec2> {
    if coast_distance <= 1.0e-6 || trail.len() < 2 {
        return None;
    }
    let p = *trail.last().unwrap();
    let prev = trail
        .iter()
        .rev()
        .skip(1)
        .copied()
        .find(|q| p.distance_to(*q) > 1.0e-4)?;
    let d = p.distance_to(prev);
    let heading = Vec2::new((p.x - prev.x) / d, (p.y - prev.y) / d);
    let surface = WrapSurface {
        contours,
        bead: trail,
        half_width,
    };
    emit_edge_wrap(
        out,
        p,
        heading,
        &surface,
        coast_distance,
        ccw,
        travel_f,
        travel_cmd,
        is_flashforge,
        last_f,
    )
    .or_else(|| {
        emit_trail_retrace(
            out,
            trail,
            coast_distance,
            travel_f,
            travel_cmd,
            is_flashforge,
            last_f,
        )
    })
}

/// Returns the point just inside the model where the straight move `from -> to` leaves the solid
/// `contours`, or `None` when the move does not start inside the model and end outside it.
///
/// The point sits `inset` mm back from the crossing, on the outer perimeter's bead, so an Edge
/// Wrap there anchors the string to the edge it is about to leave.
fn model_exit_point(from: Vec2, to: Vec2, contours: &[crate::Polyline2D], inset: f64) -> Option<Vec2> {
    if !point_in_solid(from, contours) || point_in_solid(to, contours) {
        return None;
    }
    let lerp = |t: f64| Vec2::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    // The first crossing matters, so scan forward before bisecting.
    const STEPS: usize = 64;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        if !point_in_solid(lerp(t), contours) {
            hi = t;
            break;
        }
        lo = t;
    }
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if point_in_solid(lerp(mid), contours) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let len = from.distance_to(to);
    if len <= 1.0e-9 {
        return None;
    }
    let t = (lo - inset / len).max(0.0);
    Some(lerp(t))
}

/// Repeats **Edge Wrap** where a travel toward the wipe wall leaves the model.
///
/// The wrap after retract winds the string at the end of the extrusion, but a travel that combs
/// inside the model can drag a fresh string out of the edge where it finally leaves. Moving to that
/// edge and wrapping again anchors the string to the model instead of pulling it across to the
/// wall. Returns the nozzle position when the move leaves the model, else `None` and emits nothing.
#[allow(clippy::too_many_arguments)]
fn emit_model_exit_wrap(
    out: &mut String,
    from: Vec2,
    to: Vec2,
    contours: &[crate::Polyline2D],
    half_width: f64,
    distance: f64,
    ccw: bool,
    travel_f: i32,
    travel_cmd: &str,
    is_flashforge: bool,
    last_f: &mut Option<i32>,
) -> Option<Vec2> {
    let anchor = model_exit_point(from, to, contours, 1.5 * half_width)?;
    if from.distance_to(anchor) > 1.0e-4 {
        emit_travel(out, anchor, travel_f, travel_cmd, is_flashforge, last_f);
    }
    let len = anchor.distance_to(to);
    if len <= 1.0e-9 {
        return Some(anchor);
    }
    let heading = Vec2::new((to.x - anchor.x) / len, (to.y - anchor.y) / len);
    let surface = WrapSurface {
        contours,
        bead: &[],
        half_width,
    };
    Some(
        emit_edge_wrap(
            out,
            anchor,
            heading,
            &surface,
            distance,
            ccw,
            travel_f,
            travel_cmd,
            is_flashforge,
            last_f,
        )
        .unwrap_or(anchor),
    )
}

/// Returns true when `pt` lies within `tol` of one of the wipe-wall `rings`.
fn on_rings(pt: Vec2, rings: &[crate::Polyline2D], tol: f64) -> bool {
    rings.iter().any(|ring| {
        let n = ring.points.len();
        let edges = if ring.closed { n } else { n.saturating_sub(1) };
        (0..edges).any(|i| dist_to_segment(pt, ring.points[i], ring.points[(i + 1) % n]) <= tol)
    })
}

fn corner_speed_scale(prev_dir: Option<Vec2>, cur_dir: Vec2, next_dir: Option<Vec2>) -> f64 {
    let mut min_dot = 1.0_f64;
    if let Some(p) = prev_dir {
        min_dot = min_dot.min(p.x * cur_dir.x + p.y * cur_dir.y);
    }
    if let Some(n) = next_dir {
        min_dot = min_dot.min(cur_dir.x * n.x + cur_dir.y * n.y);
    }
    if min_dot >= 0.35 {
        return 1.0;
    }
    // Linearly slow down from 1.0 at ~70° (dot=0.35) to 0.55 on a 180° reversal (dot=-1.0).
    let t = ((0.35 - min_dot) / 1.35).clamp(0.0, 1.0);
    1.0 - 0.45 * t
}

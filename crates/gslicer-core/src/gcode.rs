//! G-code emitter and filament/print-time estimators.

use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::geometry::Vec2;
use crate::settings::{PrinterProfile, SliceSettings};
use crate::slicer::{MoveKind, SliceLayer};

/// Emits G-code from sliced layers and estimates filament usage and print duration.
///
/// ```
/// use gslicer_core::{GCodeEmitter, MoveKind, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
/// let mut layer = SliceLayer::new(0, 0.2, 0.2);
/// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::Perimeter));
/// let gcode = GCodeEmitter::emit(&[layer], &PrinterProfile::default(), &SliceSettings::default());
/// assert!(gcode.contains(";LAYER:0"));
/// assert!(GCodeEmitter::estimate_filament_mm(&gcode) > 0.0);
/// ```
pub struct GCodeEmitter;

impl GCodeEmitter {
    /// Computes a collision-free two-pass bed-edge purge line for layer 0, if enabled and space allows.
    ///
    /// Returns `[p0, p1, p2, p3]` representing two parallel extrusion passes along the nearest clear
    /// bed edge, respecting corner (`[0..bed]`) and center (`[-bed/2..bed/2]`) bed origins.
    ///
    /// ```
    /// use gslicer_core::{GCodeEmitter, MoveKind, OriginMode, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(-10.0, -10.0), Vec2::new(10.0, 10.0), MoveKind::Perimeter));
    /// let mut profile = PrinterProfile::default();
    /// profile.origin_mode = OriginMode::Center;
    /// let settings = SliceSettings::default();
    /// let pts = GCodeEmitter::compute_purge_line(&layer, &profile, &settings).unwrap();
    /// assert!((pts[0].y - (-71.0)).abs() < 1.0e-6);
    /// assert!(pts[1].x > pts[0].x);
    ///
    /// let mut off = settings;
    /// off.purge_line = false;
    /// assert!(GCodeEmitter::compute_purge_line(&layer, &profile, &off).is_none());
    /// ```
    pub fn compute_purge_line(
        layer0: &SliceLayer,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> Option<[Vec2; 4]> {
        if !settings.purge_line || profile.bed_width < 20.0 || profile.bed_depth < 20.0 {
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
        if !has_bounds || l_min_y > fy1 + gap {
            let x0 = min_x + 15.0;
            let x1 = x0 + len_x;
            return Some([
                Vec2::new(x0, fy0),
                Vec2::new(x1, fy0),
                Vec2::new(x1, fy1),
                Vec2::new(x0, fy1),
            ]);
        }

        let lx0 = min_x + edge;
        let lx1 = lx0 + step;
        if !has_bounds || l_min_x > lx1 + gap {
            let y0 = min_y + 15.0;
            let y1 = y0 + len_y;
            return Some([
                Vec2::new(lx0, y0),
                Vec2::new(lx0, y1),
                Vec2::new(lx1, y1),
                Vec2::new(lx1, y0),
            ]);
        }

        let rx0 = max_x - edge;
        let rx1 = rx0 - step;
        if !has_bounds || l_max_x < rx1 - gap {
            let y0 = min_y + 15.0;
            let y1 = y0 + len_y;
            return Some([
                Vec2::new(rx0, y0),
                Vec2::new(rx0, y1),
                Vec2::new(rx1, y1),
                Vec2::new(rx1, y0),
            ]);
        }

        let by0 = max_y - edge;
        let by1 = by0 - step;
        if !has_bounds || l_max_y < by1 - gap {
            let x0 = min_x + 15.0;
            let x1 = x0 + len_x;
            return Some([
                Vec2::new(x0, by0),
                Vec2::new(x1, by0),
                Vec2::new(x1, by1),
                Vec2::new(x0, by1),
            ]);
        }

        None
    }

    /// Emits complete G-code for the given sliced layers, printer profile, and slice settings.
    ///
    /// ```
    /// use gslicer_core::{GCodeEmitter, MoveKind, PrinterProfile, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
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
    /// let l0 = gcode.split(";LAYER:0").nth(1).unwrap();
    /// assert!(l0.contains("F300"));
    /// assert!(!l0.contains("F7200"));
    ///
    /// // Verify exact model filament accounting and bounds when purge_line is disabled.
    /// settings.purge_line = false;
    /// let no_purge = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    /// assert!(!no_purge.contains(";PURGE_LINE"));
    /// let e10 = 10.0 * settings.extrusion_per_mm(0.2, profile.filament_diameter);
    /// assert!(no_purge.contains(&format!("E{e10:.5}")));
    /// assert!(no_purge.contains(&format!("E{:.5} F2100", e10 - 0.8)));
    /// let expected_e = 30.0 * settings.extrusion_per_mm(0.2, profile.filament_diameter);
    /// assert!((GCodeEmitter::estimate_filament_mm(&no_purge) - expected_e).abs() < 1.0e-3);
    ///
    /// let mut rel_prof = profile.clone();
    /// rel_prof.relative_extrusion = true;
    /// let rel_gcode = GCodeEmitter::emit(&[layer.clone()], &rel_prof, &settings);
    /// assert!(rel_gcode.contains("M83"));
    /// assert!(rel_gcode.contains("G1 E-0.80000 F2100"));
    /// assert!(rel_gcode.contains("G1 E0.80000 F2100"));
    /// assert!((GCodeEmitter::estimate_filament_mm(&rel_gcode) - expected_e).abs() < 1.0e-3);
    ///
    /// let mut ff = PrinterProfile::default();
    /// ff.use_g1_for_travel = true;
    /// ff.start_gcode = "M118 X{bound_x} Y{bound_y} Z{bound_z} T0\nM104 S{hotend_temp} T0\n".into();
    /// ff.end_gcode = "M104 S0 T0\n".into();
    /// let ff_gcode = GCodeEmitter::emit(&[layer], &ff, &settings);
    /// assert!(!ff_gcode.contains("G0 "));
    /// assert!(ff_gcode.contains("G1 Z0.200 F1200"));
    /// assert!(ff_gcode.contains("G1 X10.000 Y10.000 F300"));
    /// assert!(ff_gcode.contains("M118 X20.00 Y20.00 Z0.20 T0"));
    /// ```
    pub fn emit(layers: &[SliceLayer], profile: &PrinterProfile, settings: &SliceSettings) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "; Generated by GSlicer");
        let _ = writeln!(out, "; Layers: {}", layers.len());
        let _ = writeln!(out, "; Layer height: {:.3} mm", settings.layer_height);
        let _ = writeln!(out, "; Infill: {}%", settings.infill_percent);
        let _ = writeln!(
            out,
            "; First layer speed: {:.1} mm/s",
            settings.first_layer_speed
        );
        let _ = writeln!(
            out,
            "; Fan: {}% (off first {} layers)",
            settings.fan_speed_percent.min(100),
            settings.fan_disable_layers
        );
        let _ = writeln!(out, "; Support: {}", settings.support_type.as_str());

        let purge_pts = layers
            .first()
            .and_then(|l0| Self::compute_purge_line(l0, profile, settings));

        let mut max_abs_x = 0.0_f64;
        let mut max_abs_y = 0.0_f64;
        let mut max_z = 0.0_f64;
        for layer in layers {
            max_z = max_z.max(layer.z);
            for s in &layer.toolpaths {
                max_abs_x = max_abs_x.max(s.start.x.abs()).max(s.end.x.abs());
                max_abs_y = max_abs_y.max(s.start.y.abs()).max(s.end.y.abs());
            }
        }
        if let Some(pts) = purge_pts {
            for p in pts {
                max_abs_x = max_abs_x.max(p.x.abs());
                max_abs_y = max_abs_y.max(p.y.abs());
            }
        }

        let start_gcode = profile.format_start_gcode_with_bounds(max_abs_x, max_abs_y, max_z);
        out.push_str(&start_gcode);
        if !start_gcode.is_empty() && !start_gcode.ends_with('\n') {
            out.push('\n');
        }
        // Explicitly assert extruder mode after start_gcode so any G90 in custom start G-code
        // never leaves the printer in absolute E mode when relative_extrusion is enabled (or vice versa).
        if profile.relative_extrusion {
            let _ = writeln!(out, "M83");
        } else {
            let _ = writeln!(out, "M82");
            let _ = writeln!(out, "G92 E0");
        }

        let use_g1_travel =
            profile.use_g1_for_travel || profile.dialect.eq_ignore_ascii_case("flashforge-gx");
        let travel_cmd = if use_g1_travel { "G1" } else { "G0" };

        let mut cur_x = 0.0_f64;
        let mut cur_y = 0.0_f64;
        let mut e_pos = 0.0_f64;
        let mut e_residual = 0.0_f64;
        let mut retracted = false;
        let print_f = (settings.print_speed * 60.0).round() as i32;
        let first_layer_speed = if settings.first_layer_speed > 0.0 {
            settings.first_layer_speed
        } else {
            settings.print_speed
        };
        let first_layer_f = (first_layer_speed * 60.0).round() as i32;
        let travel_f = (settings.travel_speed * 60.0).round() as i32;
        let retract_f = (settings.retract_speed * 60.0).round() as i32;
        let fan_pwm = settings.fan_pwm();

        if let (Some(layer0), Some([p0, p1, p2, p3])) = (layers.first(), purge_pts) {
            let _ = writeln!(out, ";PURGE_LINE");
            if settings.fan_disable_layers > 0 || settings.fan_speed_percent == 0 {
                let _ = writeln!(out, "M107");
            }
            let mut purge_last_f: Option<i32> = None;
            // Travel to bed edge at safe Z before lowering to first-layer height.
            emit_travel(&mut out, p0, travel_f, travel_cmd, &mut purge_last_f);
            let _ = writeln!(out, "{travel_cmd} Z{:.3} F1200", layer0.z);
            let e_per_mm_purge =
                settings.extrusion_per_mm(layer0.height, profile.filament_diameter) * 1.5;
            for (a, b) in [(p0, p1), (p1, p2), (p2, p3)] {
                emit_extrude_move(
                    &mut out,
                    a,
                    b,
                    e_per_mm_purge,
                    first_layer_f,
                    profile.relative_extrusion,
                    &mut e_pos,
                    &mut e_residual,
                    &mut purge_last_f,
                );
            }
            if !profile.relative_extrusion {
                e_pos = 0.0;
                let _ = writeln!(out, "G92 E0");
            }
            if settings.retract_length > 0.0 {
                if profile.relative_extrusion {
                    emit_retract(&mut out, -settings.retract_length, retract_f, &mut purge_last_f);
                } else {
                    e_pos -= settings.retract_length;
                    emit_retract(&mut out, e_pos, retract_f, &mut purge_last_f);
                }
                retracted = true;
            }
            cur_x = p3.x;
            cur_y = p3.y;
        }

        for layer in layers {
            let _ = writeln!(
                out,
                ";LAYER:{}\n;Z:{:.3}\n{} Z{:.3} F1200",
                layer.index, layer.z, travel_cmd, layer.z
            );
            if !profile.relative_extrusion && layer.index > 0 {
                if retracted {
                    e_pos = -settings.retract_length;
                    let _ = writeln!(out, "G92 E{e_pos:.5}");
                } else {
                    e_pos = 0.0;
                    let _ = writeln!(out, "G92 E0");
                }
            }
            // Note: FlashForge Adventurer 3 Lite treats M106 as binary ON/OFF; M107 keeps the fan
            // off during the first `fan_disable_layers` layers for bed adhesion on all hardware.
            if layer.index == 0 && (settings.fan_disable_layers > 0 || settings.fan_speed_percent == 0)
            {
                let _ = writeln!(out, "M107");
            } else if layer.index == settings.fan_disable_layers && settings.fan_speed_percent > 0 {
                let _ = writeln!(out, "M106 S{fan_pwm}");
            }

            let layer_print_f = if layer.index == 0 {
                first_layer_f
            } else {
                print_f
            };
            let layer_travel_f = if layer.index == 0 {
                first_layer_f
            } else {
                travel_f
            };
            let mut last_f: Option<i32> = None;
            let e_per_mm = settings.extrusion_per_mm(layer.height, profile.filament_diameter);

            for s in &layer.toolpaths {
                if s.kind == MoveKind::Travel {
                    let d = s.start.distance_to(s.end);
                    if !retracted && settings.retract_length > 0.0 && d > 1.0 {
                        if profile.relative_extrusion {
                            emit_retract(
                                &mut out,
                                -settings.retract_length,
                                retract_f,
                                &mut last_f,
                            );
                        } else {
                            e_pos -= settings.retract_length;
                            emit_retract(&mut out, e_pos, retract_f, &mut last_f);
                        }
                        retracted = true;
                    }
                    emit_travel(&mut out, s.end, layer_travel_f, travel_cmd, &mut last_f);
                    cur_x = s.end.x;
                    cur_y = s.end.y;
                } else {
                    if (cur_x - s.start.x).abs() > 1.0e-4 || (cur_y - s.start.y).abs() > 1.0e-4 {
                        emit_travel(&mut out, s.start, layer_travel_f, travel_cmd, &mut last_f);
                        cur_x = s.start.x;
                        cur_y = s.start.y;
                    }
                    if retracted && settings.retract_length > 0.0 {
                        if profile.relative_extrusion {
                            emit_retract(
                                &mut out,
                                settings.retract_length,
                                retract_f,
                                &mut last_f,
                            );
                        } else {
                            e_pos += settings.retract_length;
                            emit_retract(&mut out, e_pos, retract_f, &mut last_f);
                        }
                        retracted = false;
                    }
                    if s.start.distance_to(s.end) > 1.0e-6 {
                        emit_extrude_move(
                            &mut out,
                            s.start,
                            s.end,
                            e_per_mm,
                            layer_print_f,
                            profile.relative_extrusion,
                            &mut e_pos,
                            &mut e_residual,
                            &mut last_f,
                        );
                        cur_x = s.end.x;
                        cur_y = s.end.y;
                    }
                }
            }
        }

        // Leave any trailing retraction as-is so end_gcode finishes cleanly without oozing.
        out.push_str(&profile.format_end_gcode());
        out
    }

    /// Estimates total print duration in seconds from sliced toolpaths and speeds.
    ///
    /// ```
    /// use gslicer_core::{GCodeEmitter, MoveKind, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// assert_eq!(GCodeEmitter::estimate_print_time_sec(&[], &SliceSettings::default()), 0);
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(50.0, 0.0), MoveKind::Perimeter));
    /// assert!(GCodeEmitter::estimate_print_time_sec(&[layer], &SliceSettings::default()) >= 1);
    /// ```
    pub fn estimate_print_time_sec(layers: &[SliceLayer], settings: &SliceSettings) -> u32 {
        if layers.is_empty() {
            return 0;
        }
        let mut total_sec = 0.0_f64;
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
        for layer in layers {
            total_sec += 0.5;
            let layer_v = if layer.index == 0 { first_v } else { print_v };
            let layer_travel_v = if layer.index == 0 { first_v } else { travel_v };
            for seg in &layer.toolpaths {
                let dist = seg.start.distance_to(seg.end);
                if seg.kind == MoveKind::Travel {
                    total_sec += dist / layer_travel_v;
                } else {
                    total_sec += dist / layer_v;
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
    /// use gslicer_core::GCodeEmitter;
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
    last_f: &mut Option<i32>,
) {
    if *last_f != Some(feedrate) {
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
    e_pos: &mut f64,
    e_residual: &mut f64,
    last_f: &mut Option<i32>,
) {
    let seg_len = from.distance_to(to);
    if seg_len <= 1.0e-6 {
        return;
    }
    let delta_e = seg_len * e_per_mm;
    if relative_extrusion {
        let raw = delta_e + *e_residual;
        let quant = (raw * 100_000.0).round() / 100_000.0;
        *e_residual = raw - quant;
        if quant > 0.0 {
            emit_extrude(out, to, quant, feedrate, last_f);
        } else {
            emit_travel(out, to, feedrate, "G1", last_f);
        }
    } else {
        *e_pos += delta_e;
        emit_extrude(out, to, *e_pos, feedrate, last_f);
    }
}

fn emit_extrude(
    out: &mut String,
    pt: Vec2,
    e_val: f64,
    feedrate: i32,
    last_f: &mut Option<i32>,
) {
    if *last_f != Some(feedrate) {
        let _ = writeln!(
            out,
            "G1 X{:.3} Y{:.3} E{e_val:.5} F{feedrate}",
            pt.x, pt.y
        );
        *last_f = Some(feedrate);
    } else {
        let _ = writeln!(out, "G1 X{:.3} Y{:.3} E{e_val:.5}", pt.x, pt.y);
    }
}

fn emit_retract(out: &mut String, delta_e: f64, feedrate: i32, last_f: &mut Option<i32>) {
    if *last_f != Some(feedrate) {
        let _ = writeln!(out, "G1 E{delta_e:.5} F{feedrate}");
        *last_f = Some(feedrate);
    } else {
        let _ = writeln!(out, "G1 E{delta_e:.5}");
    }
}

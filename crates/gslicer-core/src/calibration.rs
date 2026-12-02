//! Universal 4-layer hardware calibration and stress-test pattern generator.
//!
//! Produces a fast diagnostic print testing five feed speeds (`5, 10, 20, 35, 50 mm/s`),
//! continuous vs. `0.10 mm` micro-segmented extrusion, Bowden retract-and-resume recovery, and
//! `0.10 mm` vs. `0.20 mm` raft peel separation gaps.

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
/// ```
pub struct CalibrationPattern;

const LANE_SPEEDS: [f64; 5] = [5.0, 10.0, 20.0, 35.0, 50.0];
const LANE_LABELS: [&str; 5] = ["5", "10", "20", "35", "50"];
const LANE_YS: [f64; 5] = [23.5, 13.0, 2.5, -8.0, -18.5];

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
        let strokes: &[&[(f64, f64)]] = match ch {
            '0' => &[&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]],
            '1' => &[&[(0.5, 0.0), (0.5, 1.0)]],
            '2' => &[&[(0.0, 1.0), (1.0, 1.0), (1.0, 0.5), (0.0, 0.5), (0.0, 0.0), (1.0, 0.0)]],
            '3' => &[
                &[(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                &[(0.0, 0.5), (1.0, 0.5)],
            ],
            '5' => &[&[(1.0, 1.0), (0.0, 1.0), (0.0, 0.5), (1.0, 0.5), (1.0, 0.0), (0.0, 0.0)]],
            _ => &[],
        };
        for stroke in strokes {
            let pts: Vec<Vec2> = stroke
                .iter()
                .map(|&(u, v)| pt(ox + u * w, oy + v * h))
                .collect();
            append_poly_path(toolpaths, &pts, MoveKind::Perimeter, speed, cur);
        }
    }
}

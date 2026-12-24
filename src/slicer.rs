//! Planar mesh slicer producing contours, inset perimeters, rectilinear infill, and toolpaths.

use std::f64::consts::PI;

use crate::geometry::{Mesh, Triangle, Vec2, Vec3};
use crate::settings::{AdhesionType, SliceSettings, SupportType};
use crate::support::{point_in_contour, SupportPlan};

/// Two-dimensional line segment defined by endpoints `a` and `b`.
///
/// ```
/// use gslicer::{Segment2D, Vec2};
/// let s = Segment2D::new(Vec2::new(0.0, 0.0), Vec2::new(3.0, 4.0));
/// assert!((s.length() - 5.0).abs() < 1.0e-9);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Segment2D {
    pub a: Vec2,
    pub b: Vec2,
}

impl Segment2D {
    /// Creates a 2D line segment.
    pub fn new(a: Vec2, b: Vec2) -> Self {
        Self { a, b }
    }

    /// Returns the Euclidean length of the segment.
    pub fn length(&self) -> f64 {
        self.a.distance_to(self.b)
    }
}

/// Sequence of 2D vertices representing an open polyline or closed polygon contour.
///
/// ```
/// use gslicer::{Polyline2D, Vec2};
/// let mut p = Polyline2D::new();
/// p.points.push(Vec2::new(0.0, 0.0));
/// p.points.push(Vec2::new(10.0, 0.0));
/// p.points.push(Vec2::new(10.0, 5.0));
/// p.points.push(Vec2::new(0.0, 5.0));
/// p.closed = true;
/// assert!((p.length() - 30.0).abs() < 1.0e-9);
/// assert!((p.signed_area() - 50.0).abs() < 1.0e-9);
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Polyline2D {
    pub points: Vec<Vec2>,
    pub closed: bool,
}

impl Polyline2D {
    /// Initializes an empty open polyline.
    pub fn new() -> Self {
        Self {
            points: Vec::new(),
            closed: false,
        }
    }

    /// Returns the total path length, including the closing segment when `closed` is true.
    pub fn length(&self) -> f64 {
        if self.points.len() < 2 {
            return 0.0;
        }
        let mut total = 0.0;
        for w in self.points.windows(2) {
            total += w[0].distance_to(w[1]);
        }
        if self.closed {
            if let (Some(last), Some(first)) = (self.points.last(), self.points.first()) {
                total += last.distance_to(*first);
            }
        }
        total
    }

    /// Computes the signed area using the shoelace formula (positive for CCW, negative for CW).
    ///
    /// ```
    /// use gslicer::{Polyline2D, Vec2};
    /// let mut cw = Polyline2D::new();
    /// cw.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(0.0, 5.0),
    ///     Vec2::new(10.0, 5.0),
    ///     Vec2::new(10.0, 0.0),
    /// ];
    /// assert!((cw.signed_area() - (-50.0)).abs() < 1.0e-9);
    /// ```
    pub fn signed_area(&self) -> f64 {
        let n = self.points.len();
        if n < 3 {
            return 0.0;
        }
        let mut sum = 0.0;
        for i in 0..n {
            let p0 = self.points[i];
            let p1 = self.points[(i + 1) % n];
            sum += (p0.x * p1.y) - (p1.x * p0.y);
        }
        0.5 * sum
    }
}

/// Motion classification for toolpath segments.
///
/// ```
/// use gslicer::MoveKind;
/// assert_ne!(MoveKind::Perimeter, MoveKind::Travel);
/// assert_ne!(MoveKind::OuterPerimeter, MoveKind::Perimeter);
/// assert_ne!(MoveKind::Perimeter, MoveKind::Infill);
/// assert_ne!(MoveKind::SolidInfill, MoveKind::Infill);
/// assert_ne!(MoveKind::Support, MoveKind::Infill);
/// assert_ne!(MoveKind::Skirt, MoveKind::OuterPerimeter);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveKind {
    #[default]
    Travel,
    Skirt,
    Perimeter,
    OuterPerimeter,
    Infill,
    SolidInfill,
    Support,
    PrimeTower,
}

/// Single 2D toolpath move between `start` and `end` with an associated `MoveKind` and extruder index.
///
/// ```
/// use gslicer::{MoveKind, ToolpathSegment, Vec2};
/// let tp = ToolpathSegment::new(Vec2::new(1.0, 2.0), Vec2::new(3.0, 4.0), MoveKind::Infill);
/// assert_eq!(tp.kind, MoveKind::Infill);
/// assert_eq!(tp.speed_override, None);
/// assert_eq!(tp.tool, 0);
///
/// let fast = ToolpathSegment::with_speed(Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0), MoveKind::Perimeter, 35.0)
///     .with_tool(1)
///     .with_cmyk_mix([0.5, 0.25, 0.25, 0.0]);
/// assert_eq!(fast.speed_override, Some(35.0));
/// assert_eq!(fast.tool, 1);
/// assert_eq!(fast.cmyk_mix, Some([0.5, 0.25, 0.25, 0.0]));
/// assert_eq!(fast.flow_override, None);
/// assert_eq!(fast.with_flow(0.85).flow_override, Some(0.85));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ToolpathSegment {
    pub start: Vec2,
    pub end: Vec2,
    pub kind: MoveKind,
    pub speed_override: Option<f64>,
    /// Extrusion multiplier for this segment on top of the layer flow, such as bridge flow.
    pub flow_override: Option<f64>,
    pub tool: u8,
    pub cmyk_mix: Option<[f64; 4]>,
}

impl ToolpathSegment {
    /// Creates a toolpath segment inheriting the layer speed on tool `0`.
    pub fn new(start: Vec2, end: Vec2, kind: MoveKind) -> Self {
        Self {
            start,
            end,
            kind,
            speed_override: None,
            flow_override: None,
            tool: 0,
            cmyk_mix: None,
        }
    }

    /// Creates a toolpath segment with an explicit feed speed in millimeters per second.
    pub fn with_speed(start: Vec2, end: Vec2, kind: MoveKind, speed_mm_s: f64) -> Self {
        Self {
            start,
            end,
            kind,
            speed_override: Some(speed_mm_s),
            flow_override: None,
            tool: 0,
            cmyk_mix: None,
        }
    }

    /// Assigns an extruder tool index (`0` = primary/right, `1` = secondary/left).
    pub fn with_tool(mut self, tool: u8) -> Self {
        self.tool = tool;
        self
    }

    /// Scales this segment's extrusion by `flow` on top of the layer flow.
    pub fn with_flow(mut self, flow: f64) -> Self {
        self.flow_override = Some(flow);
        self
    }

    /// Assigns an optional per-segment CMYK filament mixing ratio `[C, M, Y, K]`.
    pub fn with_cmyk_mix(mut self, mix: [f64; 4]) -> Self {
        self.cmyk_mix = Some(mix);
        self
    }
}

/// Sliced horizontal layer holding contours, perimeters, infill, and ordered toolpaths.
///
/// ```
/// use gslicer::{MoveKind, SliceLayer, ToolpathSegment, Vec2, tool_rgb};
/// let mut layer = SliceLayer::new(0, 0.2, 0.2);
/// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::Perimeter));
/// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(10.0, 0.0), Vec2::new(5.0, 5.0), MoveKind::Travel));
/// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(5.0, 5.0), Vec2::new(8.0, 5.0), MoveKind::Infill));
/// let buf = layer.to_line_buffer();
/// assert_eq!(buf.len(), 36);
/// let (r0, g0, _) = tool_rgb(0);
/// assert!((buf[3] - r0).abs() < 1.0e-5 && (buf[4] - g0).abs() < 1.0e-5);
/// assert!((buf[15] - 0.45).abs() < 1.0e-5);
/// assert!((buf[27] - r0 * 0.80).abs() < 1.0e-5 && (buf[28] - g0 * 0.80).abs() < 1.0e-5);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct SliceLayer {
    pub index: usize,
    pub z: f64,
    pub height: f64,
    pub contours: Vec<Polyline2D>,
    pub skirt: Vec<Polyline2D>,
    pub perimeters: Vec<Polyline2D>,
    pub infill: Vec<Segment2D>,
    pub supports: Vec<Segment2D>,
    pub toolpaths: Vec<ToolpathSegment>,
}

impl Default for SliceLayer {
    fn default() -> Self {
        Self::new(0, 0.0, 0.2)
    }
}

impl SliceLayer {
    /// Creates a slice layer with the given index, Z height, and thickness.
    pub fn new(index: usize, z: f64, height: f64) -> Self {
        Self {
            index,
            z,
            height,
            contours: Vec::new(),
            skirt: Vec::new(),
            perimeters: Vec::new(),
            infill: Vec::new(),
            supports: Vec::new(),
            toolpaths: Vec::new(),
        }
    }

    /// Exports toolpaths as 12 floats per segment: `(sx, sy, z, r, g, b, ex, ey, z, r, g, b)`.
    pub fn to_line_buffer(&self) -> Vec<f32> {
        let mut buf = Vec::with_capacity(self.toolpaths.len() * 12);
        self.append_to_line_buffer(&mut buf);
        buf
    }

    /// Appends toolpath line vertices `(x, y, z, r, g, b)` to an existing float buffer.
    pub fn append_to_line_buffer(&self, buf: &mut Vec<f32>) {
        self.append_to_line_buffer_filtered(buf, true);
    }

    /// Appends toolpath line vertices `(x, y, z, r, g, b)` to `buf`, optionally omitting `Travel` moves.
    ///
    /// ```
    /// use gslicer::{MoveKind, SliceLayer, ToolpathSegment, Vec2, tool_rgb};
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(-5.0, 0.0), Vec2::new(0.0, 0.0), MoveKind::Skirt).with_tool(0));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0), MoveKind::Perimeter).with_tool(1));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(5.0, 0.0), Vec2::new(8.0, 0.0), MoveKind::Travel));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(8.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::SolidInfill).with_tool(0));
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(10.0, 0.0), Vec2::new(12.0, 0.0), MoveKind::Support).with_tool(0));
    /// let mut no_travel = Vec::new();
    /// layer.append_to_line_buffer_filtered(&mut no_travel, false);
    /// assert_eq!(no_travel.len(), 48);
    /// let (r0, g0, b0) = tool_rgb(0);
    /// let (r1, g1, b1) = tool_rgb(1);
    /// assert!((no_travel[3] - r0 * 0.80).abs() < 1.0e-5 && (no_travel[4] - g0 * 0.80).abs() < 1.0e-5); // T0 Skirt
    /// assert!((no_travel[15] - r1).abs() < 1.0e-5 && (no_travel[16] - g1).abs() < 1.0e-5 && (no_travel[17] - b1).abs() < 1.0e-5); // T1 Perimeter
    /// assert!((no_travel[27] - r0).abs() < 1.0e-5 && (no_travel[28] - g0).abs() < 1.0e-5 && (no_travel[29] - b0).abs() < 1.0e-5); // T0 SolidInfill
    /// assert!((no_travel[39] - r0 * 0.68).abs() < 1.0e-5 && (no_travel[40] - g0 * 0.68).abs() < 1.0e-5); // T0 Support
    /// ```
    pub fn append_to_line_buffer_filtered(&self, buf: &mut Vec<f32>, include_travel: bool) {
        let zf = self.z as f32;
        for tp in &self.toolpaths {
            if !include_travel && tp.kind == MoveKind::Travel {
                continue;
            }
            let (r, g, b) = if tp.kind != MoveKind::Travel {
                if let Some([c, m, y, k]) = tp.cmyk_mix {
                    let sum = c + m + y + k;
                    if sum > 1.0e-6 {
                        let c = (c / sum).clamp(0.0, 1.0);
                        let m = (m / sum).clamp(0.0, 1.0);
                        let y = (y / sum).clamp(0.0, 1.0);
                        let k = (k / sum).clamp(0.0, 1.0);
                        (
                            ((1.0 - c) * (1.0 - k)) as f32,
                            ((1.0 - m) * (1.0 - k)) as f32,
                            ((1.0 - y) * (1.0 - k)) as f32,
                        )
                    } else {
                        move_kind_rgb(tp.kind, tp.tool)
                    }
                } else {
                    move_kind_rgb(tp.kind, tp.tool)
                }
            } else {
                move_kind_rgb(tp.kind, tp.tool)
            };
            buf.push(tp.start.x as f32);
            buf.push(tp.start.y as f32);
            buf.push(zf);
            buf.push(r);
            buf.push(g);
            buf.push(b);
            buf.push(tp.end.x as f32);
            buf.push(tp.end.y as f32);
            buf.push(zf);
            buf.push(r);
            buf.push(g);
            buf.push(b);
        }
    }
}

fn move_kind_rgb(kind: MoveKind, tool: u8) -> (f32, f32, f32) {
    if kind == MoveKind::Travel {
        return (0.45f32, 0.45f32, 0.55f32);
    }
    let (r, g, b) = crate::geometry::tool_rgb(tool);
    let scale = match kind {
        MoveKind::OuterPerimeter | MoveKind::Perimeter | MoveKind::SolidInfill => 1.0f32,
        MoveKind::Infill | MoveKind::Skirt | MoveKind::PrimeTower => 0.80f32,
        MoveKind::Support => 0.68f32,
        MoveKind::Travel => 1.0f32,
    };
    (r * scale, g * scale, b * scale)
}

/// Planar mesh slicer producing contours, inset perimeters, rectilinear infill, and toolpaths.
///
/// ```
/// use gslicer::{SliceSettings, Slicer, StlParser};
/// let cube = StlParser::build_unit_cube(10.0);
/// let layers = Slicer::slice_mesh(&cube, &SliceSettings::default());
/// assert_eq!(layers.len(), 50);
/// ```
pub struct Slicer;

impl Slicer {
    /// Intersects a triangle with horizontal plane `z` using a half-open (`vz < z`) test.
    ///
    /// ```
    /// use gslicer::{Slicer, Triangle, Vec3};
    /// let tri = Triangle::new(
    ///     Vec3::new(0.0, 0.0, 0.0),
    ///     Vec3::new(10.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 10.0, 10.0),
    /// );
    /// let seg = Slicer::intersect_triangle_z(&tri, 5.0).unwrap();
    /// assert!((seg.length() - 5.0).abs() < 1.0e-6);
    /// assert!(Slicer::intersect_triangle_z(&tri, 0.0).is_none());
    /// assert!(Slicer::intersect_triangle_z(&tri, 10.0).is_none());
    /// ```
    pub fn intersect_triangle_z(tri: &Triangle, z: f64) -> Option<Segment2D> {
        let b0 = tri.v0.z < z;
        let b1 = tri.v1.z < z;
        let b2 = tri.v2.z < z;
        if b0 == b1 && b1 == b2 {
            return None;
        }

        let (iso, o1, o2) = if b0 != b1 && b0 != b2 {
            (tri.v0, tri.v1, tri.v2)
        } else if b1 != b0 && b1 != b2 {
            (tri.v1, tri.v2, tri.v0)
        } else {
            (tri.v2, tri.v0, tri.v1)
        };

        let p0 = interp_edge_z(iso, o1, z);
        let p1 = interp_edge_z(iso, o2, z);
        let seg = Segment2D::new(p0, p1);
        if seg.length() > 1.0e-7 {
            Some(seg)
        } else {
            None
        }
    }

    /// Collects all 2D intersection segments of a mesh at height `z`.
    ///
    /// ```
    /// use gslicer::{Slicer, StlParser};
    /// let cube = StlParser::build_unit_cube(10.0);
    /// assert_eq!(Slicer::slice_mesh_at_z(&cube, 5.0).len(), 8);
    /// ```
    pub fn slice_mesh_at_z(mesh: &Mesh, z: f64) -> Vec<Segment2D> {
        let mut result = Vec::new();
        for tri in &mesh.triangles {
            if let Some(seg) = Self::intersect_triangle_z(tri, z) {
                result.push(seg);
            }
        }
        result
    }

    /// Chains unordered segments matching within `eps` into open or closed `Polyline2D` contours.
    ///
    /// ```
    /// use gslicer::{Segment2D, Slicer, Vec2};
    /// let segs = vec![
    ///     Segment2D::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
    ///     Segment2D::new(Vec2::new(10.0, 10.0), Vec2::new(10.0, 0.0)),
    ///     Segment2D::new(Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0)),
    ///     Segment2D::new(Vec2::new(0.0, 10.0), Vec2::new(0.0, 0.0)),
    /// ];
    /// let contours = Slicer::stitch_contours(&segs, 1.0e-4);
    /// assert_eq!(contours.len(), 1);
    /// assert!(contours[0].closed);
    /// assert_eq!(contours[0].points.len(), 4);
    /// assert!((contours[0].length() - 40.0).abs() < 1.0e-6);
    /// ```
    pub fn stitch_contours(segments: &[Segment2D], eps: f64) -> Vec<Polyline2D> {
        let count = segments.len();
        let mut contours = Vec::new();
        if count == 0 {
            return contours;
        }
        let mut used = vec![false; count];

        for i in 0..count {
            if used[i] {
                continue;
            }
            used[i] = true;
            let seg0 = segments[i];
            let mut poly = Polyline2D::new();
            poly.points.push(seg0.a);
            poly.points.push(seg0.b);

            loop {
                let start_pt = poly.points[0];
                let end_pt = *poly.points.last().unwrap();
                let close_dist = end_pt.distance_to(start_pt);

                let match_res = find_best_match(segments, &used, end_pt, eps);
                let best_dist = match_res.map(|(_, d, _)| d).unwrap_or(eps + 1.0);

                if poly.points.len() >= 4
                    && close_dist <= eps
                    && (match_res.is_none() || close_dist <= best_dist + 1.0e-9)
                {
                    break;
                }
                match match_res {
                    None => break,
                    Some((idx, _, next_pt)) => {
                        used[idx] = true;
                        poly.points.push(next_pt);
                    }
                }
            }

            let first_pt = poly.points[0];
            let last_pt = *poly.points.last().unwrap();
            if poly.points.len() < 3 || first_pt.distance_to(last_pt) > eps {
                loop {
                    let head_pt = poly.points[0];
                    match find_best_match(segments, &used, head_pt, eps) {
                        None => break,
                        Some((idx, _, prev_pt)) => {
                            used[idx] = true;
                            poly.points.insert(0, prev_pt);
                        }
                    }
                }
            }

            let first_pt = poly.points[0];
            let last_pt = *poly.points.last().unwrap();
            if poly.points.len() >= 3 && first_pt.distance_to(last_pt) <= eps {
                poly.points.pop();
                poly.closed = true;
            }
            contours.push(poly);
        }
        contours
    }

    /// Simplifies a polyline or closed contour with Douglas-Peucker within `tolerance` mm.
    ///
    /// Removes redundant collinear points and sub-step triangle slivers while preserving
    /// closed loops of at least 3 vertices.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(5.0, 0.005),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let simplified = Slicer::simplify_contour(&sq, 0.025);
    /// assert!(simplified.closed);
    /// assert_eq!(simplified.points.len(), 4);
    /// ```
    pub fn simplify_contour(contour: &Polyline2D, tolerance: f64) -> Polyline2D {
        let mut clean: Vec<Vec2> = Vec::with_capacity(contour.points.len());
        for &pt in &contour.points {
            if clean
                .last()
                .map(|prev| prev.distance_to(pt) > 1.0e-5)
                .unwrap_or(true)
            {
                clean.push(pt);
            }
        }
        if contour.closed && clean.len() >= 2 && clean[0].distance_to(*clean.last().unwrap()) <= 1.0e-5 {
            clean.pop();
        }

        if tolerance <= 0.0 || clean.len() <= 3 {
            if contour.closed && clean.len() < 3 {
                return contour.clone();
            }
            return Polyline2D {
                points: clean,
                closed: contour.closed,
            };
        }

        if !contour.closed {
            return Polyline2D {
                points: rdp_open(&clean, tolerance),
                closed: false,
            };
        }

        let mut far_idx = 1usize;
        let mut far_dist = -1.0_f64;
        for (idx, &pt) in clean.iter().enumerate().skip(1) {
            let d = clean[0].distance_to(pt);
            if d > far_dist {
                far_dist = d;
                far_idx = idx;
            }
        }

        let chain1 = &clean[0..=far_idx];
        let mut chain2 = Vec::with_capacity(clean.len() - far_idx + 1);
        chain2.extend_from_slice(&clean[far_idx..]);
        chain2.push(clean[0]);

        let s1 = rdp_open(chain1, tolerance);
        let s2 = rdp_open(&chain2, tolerance);
        let mut merged = Vec::with_capacity(s1.len() + s2.len());
        merged.extend_from_slice(&s1[..s1.len().saturating_sub(1)]);
        merged.extend_from_slice(&s2[..s2.len().saturating_sub(1)]);

        if merged.len() < 3 {
            return Polyline2D {
                points: clean,
                closed: true,
            };
        }
        Polyline2D {
            points: merged,
            closed: true,
        }
    }

    /// Offsets a closed contour inward by `distance`, returning the largest valid loop.
    ///
    /// Self-intersecting pinch regions are split into clean non-overlapping loops and collapsed ears
    /// are discarded automatically (use [`Slicer::offset_contour_inward_multi`] to retain all islands).
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// sq.closed = true;
    /// let inset = Slicer::offset_contour_inward(&sq, 1.0).unwrap();
    /// assert!(inset.closed);
    /// assert!((inset.signed_area() - 64.0).abs() < 1.0e-6);
    /// assert!(Slicer::offset_contour_inward(&sq, 6.0).is_none());
    /// ```
    pub fn offset_contour_inward(contour: &Polyline2D, distance: f64) -> Option<Polyline2D> {
        offset_contour_directed_multi(contour, distance, false).into_iter().next()
    }

    /// Offsets a closed contour inward by `distance`, returning all surviving non-self-intersecting CCW islands sorted largest-first.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// // A 24x10 dumbbell pinched to a 0.4 mm waist splits into 2 clean loops when inset by 1.0 mm.
    /// let mut dumbbell = Polyline2D::new();
    /// dumbbell.closed = true;
    /// dumbbell.points = vec![
    ///     Vec2::new(-12.0, -5.0), Vec2::new(-2.0, -5.0), Vec2::new(0.0, -0.2), Vec2::new(2.0, -5.0),
    ///     Vec2::new(12.0, -5.0),  Vec2::new(12.0, 5.0),  Vec2::new(2.0, 5.0),  Vec2::new(0.0, 0.2),
    ///     Vec2::new(-2.0, 5.0),   Vec2::new(-12.0, 5.0),
    /// ];
    /// let loops = Slicer::offset_contour_inward_multi(&dumbbell, 1.0);
    /// assert_eq!(loops.len(), 2);
    /// assert!(loops.iter().all(|lp| lp.closed && lp.signed_area() > 20.0));
    /// ```
    pub fn offset_contour_inward_multi(contour: &Polyline2D, distance: f64) -> Vec<Polyline2D> {
        offset_contour_directed_multi(contour, distance, false)
    }

    /// Offsets a closed contour outward by `distance` (used to expand interior hole walls into the solid).
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut hole = Polyline2D::new();
    /// hole.points = vec![
    ///     Vec2::new(4.0, 4.0),
    ///     Vec2::new(6.0, 4.0),
    ///     Vec2::new(6.0, 6.0),
    ///     Vec2::new(4.0, 6.0),
    /// ];
    /// hole.closed = true;
    /// let expanded = Slicer::offset_contour_outward(&hole, 1.0).unwrap();
    /// assert!(expanded.closed);
    /// assert!((expanded.signed_area() - 16.0).abs() < 1.0e-6);
    /// ```
    pub fn offset_contour_outward(contour: &Polyline2D, distance: f64) -> Option<Polyline2D> {
        offset_contour_directed_multi(contour, distance, true).into_iter().next()
    }

    /// Offsets a closed contour outward by `distance`, returning all valid non-self-intersecting CCW loops sorted largest-first.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut hole = Polyline2D::new();
    /// hole.closed = true;
    /// hole.points = vec![
    ///     Vec2::new(4.0, 4.0), Vec2::new(6.0, 4.0), Vec2::new(6.0, 6.0), Vec2::new(4.0, 6.0),
    /// ];
    /// let loops = Slicer::offset_contour_outward_multi(&hole, 1.0);
    /// assert_eq!(loops.len(), 1);
    /// assert!((loops[0].signed_area() - 16.0).abs() < 1.0e-6);
    /// ```
    pub fn offset_contour_outward_multi(contour: &Polyline2D, distance: f64) -> Vec<Polyline2D> {
        offset_contour_directed_multi(contour, distance, true)
    }

    /// Computes the 2D convex hull of `points` as a CCW closed `Polyline2D` using Andrew's monotone chain.
    ///
    /// Returns `None` when fewer than 3 non-collinear finite points are provided.
    ///
    /// ```
    /// use gslicer::{Slicer, Vec2};
    /// let pts = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(5.0, 5.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let hull = Slicer::convex_hull_2d(&pts).unwrap();
    /// assert!(hull.closed);
    /// assert_eq!(hull.points.len(), 4);
    /// assert!((hull.signed_area() - 100.0).abs() < 1.0e-6);
    /// ```
    pub fn convex_hull_2d(points: &[Vec2]) -> Option<Polyline2D> {
        let mut sorted: Vec<Vec2> = points
            .iter()
            .copied()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .collect();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));

        let mut pts: Vec<Vec2> = Vec::with_capacity(sorted.len());
        for p in sorted {
            if pts.last().map(|q| q.distance_to(p) > 1.0e-7).unwrap_or(true) {
                pts.push(p);
            }
        }
        if pts.len() < 3 {
            return None;
        }

        let mut lower: Vec<Vec2> = Vec::new();
        for &p in &pts {
            while lower.len() >= 2
                && cross_2d(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 1.0e-9
            {
                lower.pop();
            }
            lower.push(p);
        }

        let mut upper: Vec<Vec2> = Vec::new();
        for &p in pts.iter().rev() {
            while upper.len() >= 2
                && cross_2d(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 1.0e-9
            {
                upper.pop();
            }
            upper.push(p);
        }

        lower.pop();
        upper.pop();
        lower.extend(upper);
        if lower.len() < 3 {
            return None;
        }
        let poly = Polyline2D {
            points: lower,
            closed: true,
        };
        (poly.signed_area().abs() > 1.0e-6).then_some(poly)
    }

    /// Generates `loops` convex rounded-offset skirt loops enclosing `contours` and `supports`.
    ///
    /// Loops are returned in outermost-to-innermost order so printing flows directly toward the part.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Segment2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let sup = Segment2D::new(Vec2::new(15.0, 2.0), Vec2::new(15.0, 8.0));
    /// let skirt = Slicer::generate_skirt(&[sq], &[sup], 2, 3.0, 0.42);
    /// assert_eq!(skirt.len(), 2);
    /// assert!(skirt[0].closed && skirt[1].closed);
    /// assert!(skirt[0].signed_area() > skirt[1].signed_area());
    /// ```
    pub fn generate_skirt(
        contours: &[Polyline2D],
        supports: &[Segment2D],
        loops: u32,
        distance: f64,
        extrusion_width: f64,
    ) -> Vec<Polyline2D> {
        if loops == 0 {
            return Vec::new();
        }
        let mut pts = Vec::new();
        for c in contours {
            pts.extend_from_slice(&c.points);
        }
        for s in supports {
            pts.push(s.a);
            pts.push(s.b);
        }
        let Some(hull) = Self::convex_hull_2d(&pts) else {
            return Vec::new();
        };

        let base_dist = distance.max(0.0);
        let step_w = extrusion_width.max(0.0);
        let mut out = Vec::with_capacity(loops as usize);
        for k in (0..loops).rev() {
            let d = base_dist + (k as f64) * step_w;
            if d <= 1.0e-6 {
                out.push(hull.clone());
            } else if let Some(ring) = offset_convex_ccw_rounded(&hull, d) {
                out.push(ring);
            }
        }
        out
    }

    /// Generates `brim_width` worth of concentric brim rings expanding outward from `outer_contours`.
    ///
    /// Returns loops in outermost-to-innermost order so printing anchors from the outside edge in.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let brim = Slicer::generate_brim(&[sq], 1.2, 0.4);
    /// assert_eq!(brim.len(), 3);
    /// assert!(brim[0].signed_area() > brim[1].signed_area() && brim[1].signed_area() > brim[2].signed_area());
    /// assert!(Slicer::generate_brim(&[], 5.0, 0.42).is_empty());
    /// ```
    pub fn generate_brim(
        outer_contours: &[Polyline2D],
        brim_width: f64,
        extrusion_width: f64,
    ) -> Vec<Polyline2D> {
        if outer_contours.is_empty() || brim_width <= 0.0 || extrusion_width <= 0.0 {
            return Vec::new();
        }
        let loops = (brim_width / extrusion_width).ceil().max(1.0) as u32;
        let mut out = Vec::with_capacity((loops as usize) * outer_contours.len());
        for contour in outer_contours {
            if !contour.closed || contour.points.len() < 3 {
                continue;
            }
            let hull = Self::convex_hull_2d(&contour.points);
            for k in (0..loops).rev() {
                let d = (k as f64 + 0.5) * extrusion_width;
                if let Some(ring) = Self::offset_contour_outward(contour, d)
                    .or_else(|| hull.as_ref().and_then(|h| offset_convex_ccw_rounded(h, d)))
                {
                    out.push(ring);
                }
            }
        }
        out
    }

    /// Computes net solid XY area across closed outer contours minus enclosed holes.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut outer = Polyline2D::new();
    /// outer.closed = true;
    /// outer.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let mut hole = Polyline2D::new();
    /// hole.closed = true;
    /// hole.points = vec![
    ///     Vec2::new(3.0, 3.0),
    ///     Vec2::new(7.0, 3.0),
    ///     Vec2::new(7.0, 7.0),
    ///     Vec2::new(3.0, 7.0),
    /// ];
    /// assert!((Slicer::contours_net_area(&[outer, hole]) - 84.0).abs() < 1.0e-6);
    /// ```
    pub fn contours_net_area(contours: &[Polyline2D]) -> f64 {
        let mut total = 0.0;
        for (i, c) in contours.iter().enumerate() {
            if !c.closed || c.points.len() < 3 {
                continue;
            }
            let area = c.signed_area().abs();
            let Some(&pt) = c.points.first() else {
                continue;
            };
            let mut nesting = 0usize;
            for (j, other) in contours.iter().enumerate() {
                if i != j && other.closed && point_in_contour(pt, other) {
                    nesting += 1;
                }
            }
            if nesting % 2 == 1 {
                total -= area;
            } else {
                total += area;
            }
        }
        total.max(0.0)
    }

    /// Computes a convex 2D raft outline projecting the entire 3D `mesh` shadow plus `supports`, expanded by `margin` mm.
    ///
    /// ```
    /// use gslicer::{Mesh, Segment2D, Slicer, StlParser, Vec2, Vec3};
    /// let mut mesh = Mesh::new("overhang_l");
    /// // Narrow base at x=[0..2], upper arm reaching x=14
    /// mesh.add_triangle(gslicer::Triangle::new(
    ///     Vec3::new(0.0, 0.0, 0.0),
    ///     Vec3::new(2.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 4.0, 0.0),
    /// ));
    /// mesh.add_triangle(gslicer::Triangle::new(
    ///     Vec3::new(0.0, 0.0, 10.0),
    ///     Vec3::new(14.0, 0.0, 10.0),
    ///     Vec3::new(14.0, 4.0, 10.0),
    /// ));
    /// let sup = Segment2D::new(Vec2::new(16.0, 1.0), Vec2::new(16.0, 3.0));
    /// let outline = Slicer::generate_mesh_raft_outline(&mesh, &[sup], 5.0).unwrap();
    /// let max_x = outline.points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    /// assert!(max_x > 20.0);
    /// assert!(Slicer::generate_mesh_raft_outline(&Mesh::default(), &[], 5.0).is_none());
    /// ```
    pub fn generate_mesh_raft_outline(
        mesh: &Mesh,
        supports: &[Segment2D],
        margin: f64,
    ) -> Option<Polyline2D> {
        let mut extra = Vec::with_capacity(supports.len() * 2);
        for s in supports {
            extra.push(s.a);
            extra.push(s.b);
        }
        let hull = mesh_shadow_hull(mesh, &extra)?;
        let expand = margin.max(0.0);
        let expanded = if expand > 1.0e-6 {
            offset_convex_ccw_rounded(&hull, expand).unwrap_or(hull)
        } else {
            hull
        };
        Some(Self::simplify_contour(&expanded, 0.05))
    }

    /// Computes a convex 2D raft outline enclosing `contours` and `supports`, expanded by `margin` mm.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Segment2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let sup = Segment2D::new(Vec2::new(15.0, 2.0), Vec2::new(15.0, 8.0));
    /// let outline = Slicer::generate_raft_outline(&[sq], &[sup], 5.0).unwrap();
    /// assert!(outline.closed);
    /// assert!(outline.signed_area() > 200.0);
    /// assert!(Slicer::generate_raft_outline(&[], &[], 5.0).is_none());
    /// ```
    pub fn generate_raft_outline(
        contours: &[Polyline2D],
        supports: &[Segment2D],
        margin: f64,
    ) -> Option<Polyline2D> {
        let mut pts = Vec::new();
        for c in contours {
            pts.extend_from_slice(&c.points);
        }
        for s in supports {
            pts.push(s.a);
            pts.push(s.b);
        }
        if pts.is_empty() {
            return None;
        }
        let hull = Self::convex_hull_2d(&pts).or_else(|| {
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for &p in &pts {
                if p.x.is_finite() && p.y.is_finite() {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
            }
            if !min_x.is_finite() {
                return None;
            }
            Some(Polyline2D {
                points: vec![
                    Vec2::new(min_x - 0.5, min_y - 0.5),
                    Vec2::new(max_x + 0.5, min_y - 0.5),
                    Vec2::new(max_x + 0.5, max_y + 0.5),
                    Vec2::new(min_x - 0.5, max_y + 0.5),
                ],
                closed: true,
            })
        })?;
        let expand = margin.max(0.0);
        let expanded = if expand > 1.0e-6 {
            offset_convex_ccw_rounded(&hull, expand).unwrap_or(hull)
        } else {
            hull
        };
        Some(Self::simplify_contour(&expanded, 0.05))
    }

    /// Generates `settings.raft_layers` raft foundation layers starting above `z_min`.
    ///
    /// Layer 0 prints a coarse bed-grip base at `first_layer_height`; upper layers build a dense
    /// alternating interface platform tagged as `MoveKind::Skirt`.
    ///
    /// ```
    /// use gslicer::{MoveKind, Polyline2D, SliceSettings, Slicer, Vec2};
    /// let mut outline = Polyline2D::new();
    /// outline.closed = true;
    /// outline.points = vec![
    ///     Vec2::new(-10.0, -10.0),
    ///     Vec2::new(10.0, -10.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(-10.0, 10.0),
    /// ];
    /// let settings = SliceSettings::default();
    /// let raft = Slicer::generate_raft_layers(&outline, 0.0, &settings);
    /// assert_eq!(raft.len(), 3);
    /// assert!((raft[0].z - 0.2).abs() < 1.0e-9);
    /// assert!((raft[2].z - 0.6).abs() < 1.0e-9);
    /// assert!(raft.iter().all(|l| !l.toolpaths.is_empty()
    ///     && l.toolpaths.iter().all(|t| t.kind == MoveKind::Skirt || t.kind == MoveKind::Travel)));
    /// ```
    pub fn generate_raft_layers(
        outline: &Polyline2D,
        z_min: f64,
        settings: &SliceSettings,
    ) -> Vec<SliceLayer> {
        let ew = settings.extrusion_width;
        if settings.raft_layers == 0 || !outline.closed || outline.points.len() < 3 || ew <= 0.0 {
            return Vec::new();
        }
        let raft_tool = settings.support_tool.unwrap_or(settings.model_tool);
        let mut layers = Vec::with_capacity(settings.raft_layers);
        for r in 0..settings.raft_layers {
            let layer_h = if r == 0 {
                settings.first_layer_height
            } else {
                settings.layer_height
            };
            let print_z = z_min + settings.first_layer_height + (r as f64) * settings.layer_height;
            let mut layer = SliceLayer::new(r, print_z, layer_h);
            let p0 = Self::offset_contour_inward(outline, 0.5 * ew)
                .unwrap_or_else(|| outline.clone());
            let mut loops = vec![p0.clone()];
            let (fill_bound, spacing, angle) = if r == 0 {
                let mut inner = p0.clone();
                if let Some(p1) = Self::offset_contour_inward(&p0, ew) {
                    inner = p1.clone();
                    loops.push(p1);
                }
                (inner, ew * 2.5, 0.0)
            } else if r + 1 == settings.raft_layers {
                (p0, ew * 1.05, 45.0)
            } else {
                let ang = if r % 2 == 1 { 90.0 } else { 0.0 };
                (p0, ew * 1.5, ang)
            };
            let fill = Self::generate_rectilinear_infill(&[fill_bound], spacing, angle);
            layer.skirt = loops;
            let mut cur_pos: Option<Vec2> = None;
            for poly in &layer.skirt {
                append_polyline(&mut layer.toolpaths, poly, MoveKind::Skirt, raft_tool, &mut cur_pos);
            }
            append_segments_serpentine(
                &mut layer.toolpaths,
                &fill,
                MoveKind::Skirt,
                raft_tool,
                &mut cur_pos,
            );
            layers.push(layer);
        }
        layers
    }
    ///
    /// ```
    /// use gslicer::{Polyline2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(10.0, 0.0),
    ///     Vec2::new(10.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// sq.closed = true;
    /// let lines = Slicer::generate_rectilinear_infill(&[sq.clone()], 2.0, 0.0);
    /// assert_eq!(lines.len(), 5);
    /// let diag = Slicer::generate_rectilinear_infill(&[sq.clone()], 2.0, 45.0);
    /// assert!(!diag.is_empty());
    /// assert!(Slicer::generate_rectilinear_infill(&[sq], 0.0, 0.0).is_empty());
    /// ```
    pub fn generate_rectilinear_infill(
        contours: &[Polyline2D],
        spacing: f64,
        angle_deg: f64,
    ) -> Vec<Segment2D> {
        let mut result = Vec::new();
        if spacing <= 0.0 || contours.is_empty() {
            return result;
        }

        let rad = angle_deg * PI / 180.0;
        let cos_a = rad.cos();
        let sin_a = rad.sin();

        let mut rotated_polys: Vec<Vec<Vec2>> = Vec::new();
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for poly in contours {
            if !poly.closed || poly.points.len() < 3 {
                continue;
            }
            let mut rpoly = Vec::with_capacity(poly.points.len());
            for &p in &poly.points {
                let rp = rotate_vec2(p, cos_a, -sin_a);
                min_y = min_y.min(rp.y);
                max_y = max_y.max(rp.y);
                rpoly.push(rp);
            }
            rotated_polys.push(rpoly);
        }

        if !min_y.is_finite() || !max_y.is_finite() {
            return result;
        }

        let mut scan_y = min_y + spacing * 0.5;
        let mut crossings = Vec::new();
        while scan_y < max_y {
            crossings.clear();
            for rpoly in &rotated_polys {
                let n = rpoly.len();
                for i in 0..n {
                    let p0 = rpoly[i];
                    let p1 = rpoly[(i + 1) % n];
                    if (p0.y <= scan_y && p1.y > scan_y) || (p1.y <= scan_y && p0.y > scan_y) {
                        let t = (scan_y - p0.y) / (p1.y - p0.y);
                        crossings.push(p0.x + t * (p1.x - p0.x));
                    }
                }
            }
            crossings.sort_by(|a, b| a.total_cmp(b));
            for pair in crossings.chunks_exact(2) {
                if pair[1] - pair[0] > 1.0e-4 {
                    let a = rotate_vec2(Vec2::new(pair[0], scan_y), cos_a, sin_a);
                    let b = rotate_vec2(Vec2::new(pair[1], scan_y), cos_a, sin_a);
                    result.push(Segment2D::new(a, b));
                }
            }
            scan_y += spacing;
        }
        result
    }

    /// Generates rectilinear infill separated into `(sparse_segments, solid_skin_segments)` using `neighbor_slices`.
    ///
    /// Regions uncovered by at least one neighbor slice receive solid `solid_spacing` infill
    /// expanded by `solid_spacing` under adjacent walls, while covered interiors receive `sparse_spacing`.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Segment2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(20.0, 0.0),
    ///     Vec2::new(20.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// let nbr = vec![
    ///     Segment2D::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
    ///     Segment2D::new(Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)),
    ///     Segment2D::new(Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0)),
    ///     Segment2D::new(Vec2::new(0.0, 10.0), Vec2::new(0.0, 0.0)),
    /// ];
    /// let (sparse, solid) = Slicer::generate_rectilinear_infill_and_skins(&[sq], &[&nbr], 0.5, 2.5, 0.0);
    /// assert!(!sparse.is_empty());
    /// assert!(solid.len() > sparse.len() * 2);
    /// ```
    pub fn generate_rectilinear_infill_and_skins(
        contours: &[Polyline2D],
        neighbor_slices: &[&[Segment2D]],
        solid_spacing: f64,
        sparse_spacing: f64,
        angle_deg: f64,
    ) -> (Vec<Segment2D>, Vec<Segment2D>) {
        if contours.is_empty() || solid_spacing <= 0.0 {
            return (Vec::new(), Vec::new());
        }
        if sparse_spacing > 0.0 && sparse_spacing <= solid_spacing + 1.0e-6 {
            return (
                Vec::new(),
                Self::generate_rectilinear_infill(contours, solid_spacing, angle_deg),
            );
        }
        if neighbor_slices.is_empty() {
            return if sparse_spacing > 0.0 {
                (
                    Self::generate_rectilinear_infill(contours, sparse_spacing, angle_deg),
                    Vec::new(),
                )
            } else {
                (Vec::new(), Vec::new())
            };
        }

        let rad = angle_deg * PI / 180.0;
        let cos_a = rad.cos();
        let sin_a = rad.sin();

        let mut layer_edges: Vec<(Vec2, Vec2)> = Vec::new();
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for poly in contours {
            if !poly.closed || poly.points.len() < 3 {
                continue;
            }
            let rpoly: Vec<Vec2> = poly
                .points
                .iter()
                .map(|&p| {
                    let rp = rotate_vec2(p, cos_a, -sin_a);
                    min_y = min_y.min(rp.y);
                    max_y = max_y.max(rp.y);
                    rp
                })
                .collect();
            for i in 0..rpoly.len() {
                layer_edges.push((rpoly[i], rpoly[(i + 1) % rpoly.len()]));
            }
        }
        if layer_edges.is_empty() || !min_y.is_finite() || !max_y.is_finite() {
            return (Vec::new(), Vec::new());
        }

        let rotated_neighbors: Vec<Vec<(Vec2, Vec2)>> = neighbor_slices
            .iter()
            .map(|segs| {
                segs.iter()
                    .map(|s| {
                        (
                            rotate_vec2(s.a, cos_a, -sin_a),
                            rotate_vec2(s.b, cos_a, -sin_a),
                        )
                    })
                    .collect()
            })
            .collect();

        // Pass A: 100% solid skin where at least one neighbor does not cover this layer.
        let mut skin_segs = Vec::new();
        let y0_solid = min_y + solid_spacing * 0.5;
        if y0_solid < max_y {
            let num_solid = (((max_y - y0_solid) / solid_spacing).ceil() as usize).max(1);
            let layer_rows = collect_scanline_crossings(&layer_edges, y0_solid, solid_spacing, num_solid);
            let nbr_rows: Vec<Vec<Vec<f64>>> = rotated_neighbors
                .iter()
                .map(|edges| collect_scanline_crossings(edges, y0_solid, solid_spacing, num_solid))
                .collect();

            for (k, crossings) in layer_rows.iter().enumerate() {
                let scan_y = y0_solid + (k as f64) * solid_spacing;
                if scan_y >= max_y {
                    break;
                }
                let layer_ivs = crossings_to_intervals(crossings);
                if layer_ivs.is_empty() {
                    continue;
                }
                let skin = split_scanline_skin(&layer_ivs, &nbr_rows, k, solid_spacing);
                for (x0, x1) in skin {
                    if x1 - x0 > 1.0e-4 {
                        let a = rotate_vec2(Vec2::new(x0, scan_y), cos_a, sin_a);
                        let b = rotate_vec2(Vec2::new(x1, scan_y), cos_a, sin_a);
                        skin_segs.push(Segment2D::new(a, b));
                    }
                }
            }
        }

        // Pass B: sparse interior infill strictly outside the solid skin region.
        let mut sparse_segs = Vec::new();
        if sparse_spacing > 0.0 {
            let y0_sparse = min_y + sparse_spacing * 0.5;
            if y0_sparse < max_y {
                let num_sparse = (((max_y - y0_sparse) / sparse_spacing).ceil() as usize).max(1);
                let layer_rows =
                    collect_scanline_crossings(&layer_edges, y0_sparse, sparse_spacing, num_sparse);
                let nbr_rows: Vec<Vec<Vec<f64>>> = rotated_neighbors
                    .iter()
                    .map(|edges| {
                        collect_scanline_crossings(edges, y0_sparse, sparse_spacing, num_sparse)
                    })
                    .collect();

                for (k, crossings) in layer_rows.iter().enumerate() {
                    let scan_y = y0_sparse + (k as f64) * sparse_spacing;
                    if scan_y >= max_y {
                        break;
                    }
                    let layer_ivs = crossings_to_intervals(crossings);
                    if layer_ivs.is_empty() {
                        continue;
                    }
                    let skin = split_scanline_skin(&layer_ivs, &nbr_rows, k, solid_spacing);
                    let sparse_ivs = subtract_intervals(&layer_ivs, &skin);
                    for (x0, x1) in sparse_ivs {
                        if x1 - x0 > 1.0e-4 {
                            let a = rotate_vec2(Vec2::new(x0, scan_y), cos_a, sin_a);
                            let b = rotate_vec2(Vec2::new(x1, scan_y), cos_a, sin_a);
                            sparse_segs.push(Segment2D::new(a, b));
                        }
                    }
                }
            }
        }

        (sparse_segs, skin_segs)
    }

    /// Generates rectilinear infill with 100% solid top/bottom skins for regions exposed to `neighbor_slices`.
    ///
    /// Areas covered by every slice in `neighbor_slices` receive `sparse_spacing` (when `> 0.0`),
    /// while any area uncovered by at least one neighbor receives solid `solid_spacing` infill
    /// expanded by `solid_spacing` under adjacent walls for anchoring.
    ///
    /// ```
    /// use gslicer::{Polyline2D, Segment2D, Slicer, Vec2};
    /// let mut sq = Polyline2D::new();
    /// sq.closed = true;
    /// sq.points = vec![
    ///     Vec2::new(0.0, 0.0),
    ///     Vec2::new(20.0, 0.0),
    ///     Vec2::new(20.0, 10.0),
    ///     Vec2::new(0.0, 10.0),
    /// ];
    /// // Neighbor only covers the left half [0..10], so the right half [10..20] is an exposed roof.
    /// let nbr = vec![
    ///     Segment2D::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)),
    ///     Segment2D::new(Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)),
    ///     Segment2D::new(Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0)),
    ///     Segment2D::new(Vec2::new(0.0, 10.0), Vec2::new(0.0, 0.0)),
    /// ];
    /// let segs = Slicer::generate_rectilinear_infill_with_skins(&[sq], &[&nbr], 0.5, 2.5, 0.0);
    /// let left_segs = segs.iter().filter(|s| (s.a.x + s.b.x) * 0.5 < 9.0).count();
    /// let right_segs = segs.iter().filter(|s| (s.a.x + s.b.x) * 0.5 > 11.0).count();
    /// assert!(right_segs > left_segs * 3);
    /// ```
    pub fn generate_rectilinear_infill_with_skins(
        contours: &[Polyline2D],
        neighbor_slices: &[&[Segment2D]],
        solid_spacing: f64,
        sparse_spacing: f64,
        angle_deg: f64,
    ) -> Vec<Segment2D> {
        let (mut sparse, solid) = Self::generate_rectilinear_infill_and_skins(
            contours,
            neighbor_slices,
            solid_spacing,
            sparse_spacing,
            angle_deg,
        );
        sparse.extend(solid);
        sparse
    }

    /// Slices a 3D mesh synchronously into ordered `SliceLayer` toolpaths.
    ///
    /// ```
    /// use gslicer::{SliceSettings, Slicer, StlParser};
    /// let cube = StlParser::build_unit_cube(20.0);
    /// let mut settings = SliceSettings::default();
    /// settings.layer_height = 1.0;
    /// settings.first_layer_height = 1.0;
    /// let layers = Slicer::slice_mesh(&cube, &settings);
    /// assert_eq!(layers.len(), 20);
    /// assert!((layers[0].z - 1.0).abs() < 1.0e-6);
    /// assert_eq!(layers[0].contours.len(), 1);
    /// assert_eq!(layers[0].perimeters.len(), 2);
    /// assert!(layers[0].infill.len() > layers[10].infill.len());
    /// assert!(layers[19].infill.len() > layers[10].infill.len());
    /// assert!(!layers[0].toolpaths.is_empty());
    /// ```
    pub fn slice_mesh(mesh: &Mesh, settings: &SliceSettings) -> Vec<SliceLayer> {
        let mut job = SliceJob::new(mesh, settings);
        while !job.is_finished() {
            job.step_layer();
        }
        job.into_layers()
    }

    /// Slices a single horizontal layer from a pre-filtered triangle slice.
    pub fn slice_layer_triangles(
        triangles: &[Triangle],
        index: usize,
        slice_z: f64,
        print_z: f64,
        layer_h: f64,
        settings: &SliceSettings,
    ) -> SliceLayer {
        let model_tool = model_tool_for(index, settings);
        let support_tool = settings.support_tool.unwrap_or(model_tool);
        Self::slice_layer_with_supports(
            triangles,
            None,
            &[],
            index,
            index,
            usize::MAX,
            0.0,
            slice_z,
            print_z,
            layer_h,
            settings,
            None,
            model_tool,
            support_tool,
            model_tool,
            None,
            false,
            &[],
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn slice_layer_with_supports(
        triangles: &[Triangle],
        pre_sliced: Option<&[Segment2D]>,
        neighbor_slices: &[&[Segment2D]],
        model_index: usize,
        output_index: usize,
        model_total_layers: usize,
        shadow_area: f64,
        slice_z: f64,
        print_z: f64,
        layer_h: f64,
        settings: &SliceSettings,
        support_plan: Option<&SupportPlan>,
        model_tool: u8,
        support_tool: u8,
        start_tool: u8,
        prime_tower_rect: Option<(f64, f64, f64, f64)>,
        emit_tower_shell: bool,
        wipe_wall_loops: &[Polyline2D],
        prev_end_pos: Option<Vec2>,
    ) -> SliceLayer {
        let mut layer = SliceLayer::new(output_index, print_z, layer_h);
        let owned_segs;
        let segs = match pre_sliced {
            Some(s) => s,
            None => {
                owned_segs = slice_bin_segments(triangles, slice_z);
                &owned_segs
            }
        };
        layer.contours = Self::stitch_contours(segs, 1.0e-4)
            .into_iter()
            .map(|c| Self::simplify_contour(&c, 0.025))
            .collect();

        let depths: Vec<usize> = (0..layer.contours.len())
            .map(|i| {
                if !layer.contours[i].closed {
                    return 0;
                }
                let Some(&pt) = layer.contours[i].points.first() else {
                    return 0;
                };
                let mut nesting = 0usize;
                for (j, other) in layer.contours.iter().enumerate() {
                    if i != j && other.closed && point_in_contour(pt, other) {
                        nesting += 1;
                    }
                }
                nesting
            })
            .collect();
        let is_hole: Vec<bool> = depths.iter().map(|&d| d % 2 == 1).collect();

        let mut perim_k0: Vec<Vec<Polyline2D>> = Vec::with_capacity(layer.contours.len());
        for (idx_c, contour) in layer.contours.iter().enumerate() {
            let hole = is_hole[idx_c];
            let mut loops =
                offset_contour_directed_multi(contour, 0.5 * settings.extrusion_width, hole);
            if loops.is_empty() {
                loops.push(contour.clone());
            }
            perim_k0.push(loops);
        }

        let mut is_outer_perim = Vec::new();
        let mut fuzzy_walls = Vec::new();
        let mut perim_levels: Vec<Vec<(Polyline2D, usize)>> = Vec::with_capacity(
            (settings.perimeters as usize).max(1),
        );
        if settings.perimeters == 0 {
            perim_levels.push(
                layer
                    .contours
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (c.clone(), depths[i]))
                    .collect(),
            );
        } else {
            perim_levels.push(
                perim_k0
                    .iter()
                    .enumerate()
                    .flat_map(|(i, loops)| {
                        let depth = depths[i];
                        loops.iter().map(move |lp| (lp.clone(), depth))
                    })
                    .collect(),
            );
        }
        let mut outer_alive = vec![true; layer.contours.len()];
        if settings.perimeters > 0 {
            for (loops, hole) in perim_k0.iter().zip(&is_hole) {
                for lp in loops {
                    layer.perimeters.push(lp.clone());
                    is_outer_perim.push(true);
                    fuzzy_walls.push(settings.fuzzy_skin_inside || !hole);
                }
            }
        }

        let clip_min_len = settings.extrusion_width * 0.5;
        for k in 1..settings.perimeters {
            let offset_dist = (0.5 + k as f64) * settings.extrusion_width;
            let mut raw_k: Vec<Vec<Polyline2D>> = Vec::with_capacity(layer.contours.len());
            for (idx_c, contour) in layer.contours.iter().enumerate() {
                let hole = is_hole[idx_c];
                if hole {
                    raw_k.push(offset_contour_directed_multi(contour, offset_dist, true));
                } else if outer_alive[idx_c] {
                    let loops = offset_contour_directed_multi(contour, offset_dist, false);
                    if loops.is_empty() {
                        outer_alive[idx_c] = false;
                    }
                    raw_k.push(loops);
                } else {
                    raw_k.push(Vec::new());
                }
            }

            let level_k: Vec<(Polyline2D, usize)> = raw_k
                .iter()
                .enumerate()
                .flat_map(|(i, loops)| {
                    let depth = depths[i];
                    loops.iter().map(move |lp| (lp.clone(), depth))
                })
                .collect();
            if !level_k.is_empty() {
                perim_levels.push(level_k);
            }

            for idx_c in 0..layer.contours.len() {
                if raw_k[idx_c].is_empty() {
                    continue;
                }
                let d = depths[idx_c];
                if d % 2 == 0 {
                    let mut child_holes: Vec<&Polyline2D> = Vec::new();
                    for (j, depth_j) in depths.iter().enumerate() {
                        if *depth_j == d + 1 {
                            child_holes.extend(raw_k[j].iter().filter(|lp| lp.closed));
                            child_holes.extend(perim_k0[j].iter().filter(|lp| lp.closed));
                            if layer.contours[j].closed {
                                child_holes.push(&layer.contours[j]);
                            }
                        }
                    }
                    for lp in &raw_k[idx_c] {
                        let clipped =
                            clip_loop_against_polygons(lp, &child_holes, clip_min_len, |p| {
                                child_holes.iter().all(|h| !point_in_contour(p, h))
                            });
                        for cp in clipped {
                            layer.perimeters.push(cp);
                            is_outer_perim.push(false);
                        }
                    }
                } else {
                    let mut parent_outers_k: Vec<&Polyline2D> = Vec::new();
                    let mut parent_outers_k0: Vec<&Polyline2D> = Vec::new();
                    let mut sibling_holes: Vec<&Polyline2D> = Vec::new();
                    for (j, depth_j) in depths.iter().enumerate() {
                        if *depth_j == d - 1 {
                            parent_outers_k.extend(raw_k[j].iter().filter(|lp| lp.closed));
                            parent_outers_k0.extend(perim_k0[j].iter().filter(|lp| lp.closed));
                        } else if j != idx_c && *depth_j == d {
                            sibling_holes.extend(raw_k[j].iter().filter(|lp| lp.closed));
                            sibling_holes.extend(perim_k0[j].iter().filter(|lp| lp.closed));
                            if layer.contours[j].closed {
                                sibling_holes.push(&layer.contours[j]);
                            }
                        }
                    }
                    if parent_outers_k.is_empty() {
                        continue;
                    }
                    let mut clip_polys = Vec::with_capacity(
                        parent_outers_k.len() + parent_outers_k0.len() + sibling_holes.len(),
                    );
                    clip_polys.extend(parent_outers_k.iter().copied());
                    clip_polys.extend(parent_outers_k0.iter().copied());
                    clip_polys.extend(sibling_holes.iter().copied());

                    for lp in &raw_k[idx_c] {
                        let clipped =
                            clip_loop_against_polygons(lp, &clip_polys, clip_min_len, |p| {
                                parent_outers_k.iter().any(|o| point_in_contour(p, o))
                                    && parent_outers_k0.iter().any(|o| point_in_contour(p, o))
                                    && sibling_holes.iter().all(|h| !point_in_contour(p, h))
                            });
                        for cp in clipped {
                            layer.perimeters.push(cp);
                            is_outer_perim.push(false);
                        }
                    }
                }
            }
        }

        let is_bottom_solid = model_index < settings.bottom_solid_layers;
        let is_top_solid = settings.top_solid_layers > 0
            && model_total_layers > 0
            && model_total_layers < usize::MAX
            && model_index >= model_total_layers.saturating_sub(settings.top_solid_layers);
        let is_solid_layer = is_bottom_solid || is_top_solid;

        let solid_spacing = if model_index == 0 {
            settings.extrusion_width * 0.90
        } else {
            settings.extrusion_width * 0.95
        };
        let min_gap = settings.extrusion_width * 0.75;
        let angle = if model_index % 2 == 0 { 45.0 } else { 135.0 };
        let solid_start = if is_solid_layer {
            layer.infill =
                generate_rectilinear_infill_layered(&perim_levels, min_gap, solid_spacing, angle);
            0
        } else if !neighbor_slices.is_empty() {
            let (mut sparse, solid) = generate_rectilinear_infill_and_skins_layered(
                &perim_levels,
                min_gap,
                neighbor_slices,
                solid_spacing,
                settings.infill_spacing(),
                angle,
            );
            let split = sparse.len();
            sparse.extend(solid);
            layer.infill = sparse;
            split
        } else if settings.infill_percent > 0 {
            layer.infill = generate_rectilinear_infill_layered(
                &perim_levels,
                min_gap,
                settings.infill_spacing(),
                angle,
            );
            layer.infill.len()
        } else {
            0
        };

        if let Some(plan) = support_plan {
            layer.supports = plan.layer_segments(model_index, &layer.contours, 0.55);
        }

        if model_index == 0 {
            let outer_contours: Vec<Polyline2D> = layer
                .contours
                .iter()
                .enumerate()
                .filter_map(|(i, c)| (!is_hole[i] && c.closed).then_some(c.clone()))
                .collect();
            let contact_area = Self::contours_net_area(&layer.contours);
            let target_contact = if shadow_area > 1.0e-6 {
                settings.min_bed_contact_area.min(shadow_area * 0.5)
            } else {
                settings.min_bed_contact_area
            };
            let collar_width = if settings.min_bed_contact_area > 0.0
                && settings.adhesion_type != AdhesionType::None
                && !outer_contours.is_empty()
                && contact_area < target_contact
            {
                let r_cur = (contact_area / PI).sqrt();
                let r_tgt = (target_contact / PI).sqrt();
                (r_tgt - r_cur).clamp(settings.extrusion_width * 2.0, 6.0)
            } else {
                0.0
            };

            layer.skirt = match settings.adhesion_type {
                AdhesionType::None => Vec::new(),
                AdhesionType::Raft => {
                    if collar_width > 0.0 {
                        Self::generate_brim(
                            &outer_contours,
                            collar_width,
                            settings.extrusion_width,
                        )
                    } else {
                        Vec::new()
                    }
                }
                AdhesionType::Skirt => {
                    let collar = if collar_width > 0.0 {
                        Self::generate_brim(
                            &outer_contours,
                            collar_width,
                            settings.extrusion_width,
                        )
                    } else {
                        Vec::new()
                    };
                    let mut out = if settings.skirt_loops > 0 {
                        let mut skirt_contours = layer.contours.clone();
                        skirt_contours.extend(collar.iter().cloned());
                        Self::generate_skirt(
                            &skirt_contours,
                            &layer.supports,
                            settings.skirt_loops,
                            settings.skirt_distance,
                            settings.extrusion_width,
                        )
                    } else {
                        Vec::new()
                    };
                    out.extend(collar);
                    out
                }
                AdhesionType::WipeWall => {
                    let wall_dist = settings
                        .skirt_distance
                        .max(6.0 + 2.0 * settings.drool_level.clamp(0.0, 1.0));
                    if !wipe_wall_loops.is_empty() {
                        wipe_wall_loops.to_vec()
                    } else {
                        Self::generate_skirt(
                            &layer.contours,
                            &layer.supports,
                            settings.skirt_loops.max(7),
                            wall_dist,
                            settings.extrusion_width,
                        )
                    }
                }
                AdhesionType::Brim => Self::generate_brim(
                    &outer_contours,
                    settings.brim_width.max(collar_width),
                    settings.extrusion_width,
                ),
            };
        } else if settings.adhesion_type == AdhesionType::WipeWall {
            let wall_dist = settings
                .skirt_distance
                .max(6.0 + 2.0 * settings.drool_level.clamp(0.0, 1.0));
            layer.skirt = if !wipe_wall_loops.is_empty() {
                select_wipe_wall_rings(wipe_wall_loops, model_index)
            } else {
                let all = Self::generate_skirt(
                    &layer.contours,
                    &layer.supports,
                    settings.skirt_loops.max(7),
                    wall_dist,
                    settings.extrusion_width,
                );
                select_wipe_wall_rings(&all, model_index)
            };
        }

        let inner_comb_loops: Vec<Polyline2D> = perim_levels
            .last()
            .into_iter()
            .flat_map(|lvl| lvl.iter())
            .filter(|(lp, depth)| depth % 2 == 0 && lp.closed && lp.points.len() >= 3)
            .map(|(lp, _)| lp.clone())
            .collect();

        let fuzzy_skin = settings.fuzzy_skin.then(|| FuzzySkin {
            thickness: settings.fuzzy_skin_thickness,
            point_dist: settings
                .fuzzy_skin_point_dist
                .max(settings.extrusion_width * FUZZY_MIN_SPACING),
            walls: &fuzzy_walls,
        });
        build_layer_toolpaths(
            &mut layer,
            &is_outer_perim,
            solid_start,
            settings.infill_spacing() * 1.75,
            solid_spacing * 1.75,
            &depths,
            model_tool,
            support_tool,
            start_tool,
            prime_tower_rect,
            emit_tower_shell,
            settings.prime_and_wipe,
            settings.extrusion_width,
            settings.combing,
            settings.drool_level,
            settings.max_unwiped_travel_mm(),
            settings.adhesion_type == AdhesionType::WipeWall,
            fuzzy_skin.as_ref(),
            &perim_k0,
            &inner_comb_loops,
            prev_end_pos,
        );
        layer
    }
}

fn model_tool_for(model_idx: usize, settings: &SliceSettings) -> u8 {
    if settings.swap_at_layer.is_some_and(|s| s > 0 && model_idx >= s) {
        if settings.model_tool == 0 { 1 } else { 0 }
    } else {
        settings.model_tool
    }
}

fn last_extrude_tool(layer: &SliceLayer, fallback: u8) -> u8 {
    layer
        .toolpaths
        .iter()
        .rev()
        .find(|tp| tp.kind != MoveKind::Travel)
        .map_or(fallback, |tp| tp.tool)
}

/// Incremental Z-binned slicer job suited for yielding between layers in browser `requestAnimationFrame` loops.
///
/// ```
/// use gslicer::{SliceJob, SliceSettings, StlParser};
/// let cube = StlParser::build_unit_cube(10.0);
/// let mut job = SliceJob::new(&cube, &SliceSettings::default());
/// assert_eq!(job.total_layers(), 50);
/// assert!(!job.is_finished());
/// let done_chunk = job.step_layers(20);
/// assert_eq!(done_chunk, 20);
/// assert_eq!(job.completed_layers(), 20);
/// while !job.is_finished() {
///     job.step_layers(20);
/// }
/// assert_eq!(job.into_layers().len(), 50);
/// ```
#[derive(Debug, Clone)]
pub struct SliceJob {
    settings: SliceSettings,
    bins: Vec<Vec<Triangle>>,
    tool_bins: Vec<(u8, Vec<Vec<Triangle>>)>,
    raw_slices: Vec<Option<Vec<Segment2D>>>,
    slice_zs: Vec<f64>,
    print_zs: Vec<f64>,
    layer_heights: Vec<f64>,
    support_plan: SupportPlan,
    raft_layers: Vec<SliceLayer>,
    raft_z_offset: f64,
    shadow_area: f64,
    wipe_wall_loops: Vec<Polyline2D>,
    prime_tower_rect: Option<(f64, f64, f64, f64)>,
    prime_tower_max_output_layer: usize,
    prev_tool: u8,
    layers: Vec<SliceLayer>,
    current_index: usize,
}

impl SliceJob {
    /// Prepares Z-layer metadata and bins mesh triangles by their Z span.
    pub fn new(mesh: &Mesh, settings: &SliceSettings) -> Self {
        let mut job = Self {
            settings: settings.clone(),
            bins: Vec::new(),
            tool_bins: Vec::new(),
            raw_slices: Vec::new(),
            slice_zs: Vec::new(),
            print_zs: Vec::new(),
            layer_heights: Vec::new(),
            support_plan: SupportPlan::default(),
            raft_layers: Vec::new(),
            raft_z_offset: 0.0,
            shadow_area: 0.0,
            wipe_wall_loops: Vec::new(),
            prime_tower_rect: None,
            prime_tower_max_output_layer: 0,
            prev_tool: settings.model_tool,
            layers: Vec::new(),
            current_index: 0,
        };

        if mesh.triangle_count() == 0 || !settings.validate() {
            return job;
        }
        let b = mesh.bounds();
        if !b.valid {
            return job;
        }

        let z0 = b.min.z + settings.first_layer_height * 0.5;
        let mut i = 0usize;
        loop {
            let slice_z = z0 + (i as f64) * settings.layer_height;
            if slice_z >= b.max.z - 1.0e-6 {
                break;
            }
            let print_z = b.min.z + settings.first_layer_height + (i as f64) * settings.layer_height;
            let layer_h = if i == 0 {
                settings.first_layer_height
            } else {
                settings.layer_height
            };
            job.slice_zs.push(slice_z);
            job.print_zs.push(print_z);
            job.layer_heights.push(layer_h);
            job.bins.push(Vec::new());
            job.raw_slices.push(None);
            i += 1;
        }

        let total = job.bins.len();
        if total == 0 {
            return job;
        }

        let distinct_tools = mesh.distinct_tools();
        let multi_part_tools = distinct_tools.len() > 1
            || (distinct_tools.len() == 1 && distinct_tools[0] != settings.model_tool);
        if multi_part_tools {
            job.tool_bins = distinct_tools
                .iter()
                .map(|&t| (t, vec![Vec::new(); total]))
                .collect();
        }

        let lh = settings.layer_height;
        for (tri_idx, &tri) in mesh.triangles.iter().enumerate() {
            let t_min = tri.v0.z.min(tri.v1.z).min(tri.v2.z);
            let t_max = tri.v0.z.max(tri.v1.z).max(tri.v2.z);
            let first_idx = ((t_min - z0) / lh).floor().max(0.0) as usize;
            let last_idx = (((t_max - z0) / lh).ceil().max(0.0) as usize).min(total - 1);
            if first_idx <= last_idx {
                for bin in &mut job.bins[first_idx..=last_idx] {
                    bin.push(tri);
                }
                if multi_part_tools {
                    let t = mesh.triangle_tools[tri_idx];
                    if let Some((_, tb)) = job.tool_bins.iter_mut().find(|(tool, _)| *tool == t) {
                        for bin in &mut tb[first_idx..=last_idx] {
                            bin.push(tri);
                        }
                    }
                }
            }
        }

        if settings.support_type != SupportType::None {
            job.support_plan = SupportPlan::build_with_bins(
                mesh,
                &job.slice_zs,
                &job.print_zs,
                &job.layer_heights,
                &job.bins,
                settings,
            );
        }

        job.shadow_area = mesh_shadow_hull(mesh, &[])
            .map(|h| h.signed_area().abs())
            .unwrap_or(0.0);

        if settings.adhesion_type == AdhesionType::WipeWall {
            let mut support_pts = Vec::new();
            if settings.support_type != SupportType::None {
                let segs0 = slice_bin_segments(&job.bins[0], job.slice_zs[0]);
                let contours0: Vec<Polyline2D> = Slicer::stitch_contours(&segs0, 1.0e-4)
                    .into_iter()
                    .map(|c| Slicer::simplify_contour(&c, 0.025))
                    .collect();
                for seg in job.support_plan.layer_segments(0, &contours0, 0.55) {
                    support_pts.push(seg.a);
                    support_pts.push(seg.b);
                }
                job.raw_slices[0] = Some(segs0);
            }
            if let Some(hull) = mesh_shadow_hull(mesh, &support_pts) {
                let loops = settings.skirt_loops.max(7);
                let wall_dist = settings
                    .skirt_distance
                    .max(6.0 + 2.0 * settings.drool_level.clamp(0.0, 1.0));
                job.wipe_wall_loops = Slicer::generate_skirt(
                    &[hull],
                    &[],
                    loops,
                    wall_dist,
                    settings.extrusion_width,
                );
            }
        }

        if settings.adhesion_type == AdhesionType::Raft && settings.raft_layers > 0 {
            let segs0 = slice_bin_segments(&job.bins[0], job.slice_zs[0]);
            let contours0: Vec<Polyline2D> = Slicer::stitch_contours(&segs0, 1.0e-4)
                .into_iter()
                .map(|c| Slicer::simplify_contour(&c, 0.025))
                .collect();
            job.raw_slices[0] = Some(segs0);

            let supports0 = if settings.support_type != SupportType::None {
                job.support_plan.layer_segments(0, &contours0, 0.55)
            } else {
                Vec::new()
            };

            if let Some(outline) =
                Slicer::generate_mesh_raft_outline(mesh, &supports0, settings.raft_margin)
                    .or_else(|| {
                        Slicer::generate_raft_outline(&contours0, &supports0, settings.raft_margin)
                    })
            {
                job.raft_layers = Slicer::generate_raft_layers(&outline, b.min.z, settings);
                if let Some(last_raft) = job.raft_layers.last() {
                    job.raft_z_offset = (last_raft.z - b.min.z) + settings.raft_air_gap;
                }
            }
        }

        let raft_len = job.raft_layers.len();
        let support_tool = settings.support_tool.unwrap_or(settings.model_tool);
        let mut last_dual: Option<usize> = None;
        if raft_len > 0 && support_tool != model_tool_for(0, settings) {
            last_dual = Some(raft_len);
        }
        for m_idx in 0..total {
            let mt = model_tool_for(m_idx, settings);
            if multi_part_tools {
                let active_tools = job
                    .tool_bins
                    .iter()
                    .filter(|(_, tb)| !tb[m_idx].is_empty())
                    .count();
                if active_tools > 1 {
                    let out_idx = raft_len + m_idx;
                    last_dual = Some(last_dual.map_or(out_idx, |p| p.max(out_idx)));
                }
            }
            if settings.support_type != SupportType::None
                && support_tool != mt
                && job.support_plan.has_raw_supports(m_idx)
            {
                let out_idx = raft_len + m_idx;
                last_dual = Some(last_dual.map_or(out_idx, |p| p.max(out_idx)));
            }
            if m_idx > 0 && mt != model_tool_for(m_idx - 1, settings) {
                let out_idx = raft_len + m_idx;
                last_dual = Some(last_dual.map_or(out_idx, |p| p.max(out_idx)));
            }
        }

        if settings.prime_and_wipe {
            last_dual = Some(raft_len + total - 1);
        }

        if let Some(max_out) = last_dual {
            job.prime_tower_max_output_layer = max_out;
            if settings.prime_tower {
                let size = settings.prime_tower_size;
                let rect = if (b.max.x - b.min.x) < 160.0 {
                    (b.max.x + 15.0, b.min.y, b.max.x + 15.0 + size, b.min.y + size)
                } else {
                    (b.min.x, b.max.y + 15.0, b.min.x + size, b.max.y + 15.0 + size)
                };
                job.prime_tower_rect = Some(rect);
                for (r_idx, r_layer) in job.raft_layers.iter_mut().enumerate() {
                    let mut cur_pos = r_layer.toolpaths.last().map(|s| s.end);
                    append_prime_tower(
                        &mut r_layer.toolpaths,
                        rect,
                        false,
                        r_idx,
                        settings.extrusion_width,
                        support_tool,
                        &mut cur_pos,
                    );
                }
            }
        }

        job.prev_tool = if raft_len > 0 {
            support_tool
        } else if multi_part_tools {
            job.tool_bins
                .iter()
                .find(|(_, tb)| !tb[0].is_empty())
                .map_or_else(|| model_tool_for(0, settings), |(t, _)| *t)
        } else {
            model_tool_for(0, settings)
        };

        job
    }

    /// Returns total planned layer count (including any prepended raft layers).
    pub fn total_layers(&self) -> usize {
        self.raft_layers.len() + self.bins.len()
    }

    /// Returns number of completed layers so far.
    pub fn completed_layers(&self) -> usize {
        self.current_index
    }

    /// Returns true when all layers have been sliced.
    pub fn is_finished(&self) -> bool {
        self.current_index >= self.total_layers()
    }

    fn ensure_raw_slice(&mut self, layer_idx: usize) {
        if self.raw_slices[layer_idx].is_none() {
            self.raw_slices[layer_idx] = Some(slice_bin_segments(
                &self.bins[layer_idx],
                self.slice_zs[layer_idx],
            ));
        }
    }

    /// Slices the next pending layer; returns true if more layers remain.
    pub fn step_layer(&mut self) -> bool {
        if self.is_finished() {
            return false;
        }
        let output_idx = self.current_index;
        if output_idx < self.raft_layers.len() {
            self.layers.push(self.raft_layers[output_idx].clone());
            self.current_index += 1;
            return !self.is_finished();
        }

        let model_idx = output_idx - self.raft_layers.len();
        let model_total = self.bins.len();
        self.ensure_raw_slice(model_idx);

        let is_bottom_solid = model_idx < self.settings.bottom_solid_layers;
        let is_top_solid = self.settings.top_solid_layers > 0
            && model_idx >= model_total.saturating_sub(self.settings.top_solid_layers);
        let is_global_solid = is_bottom_solid || is_top_solid;

        let mut neighbor_indices = Vec::new();
        if !is_global_solid
            && (self.settings.bottom_solid_layers > 0 || self.settings.top_solid_layers > 0)
        {
            let start = model_idx.saturating_sub(self.settings.bottom_solid_layers);
            let end = (model_idx + self.settings.top_solid_layers).min(model_total - 1);
            for k in start..=end {
                if k != model_idx {
                    self.ensure_raw_slice(k);
                    neighbor_indices.push(k);
                }
            }
        }

        let neighbor_slices: Vec<&[Segment2D]> = neighbor_indices
            .iter()
            .filter_map(|&k| self.raw_slices[k].as_deref())
            .collect();

        let plan = (self.settings.support_type != SupportType::None).then_some(&self.support_plan);
        let emit_tower_shell =
            self.prime_tower_rect.is_some() && output_idx <= self.prime_tower_max_output_layer;
        let prev_end_pos = self.layers.last().and_then(|l| {
            l.toolpaths
                .iter()
                .rev()
                .find(|s| s.kind != MoveKind::Travel)
                .map(|s| s.end)
        });
        let mut layer = if self.tool_bins.is_empty() {
            let model_tool = model_tool_for(model_idx, &self.settings);
            let support_tool = self.settings.support_tool.unwrap_or(model_tool);
            let l = Slicer::slice_layer_with_supports(
                &self.bins[model_idx],
                self.raw_slices[model_idx].as_deref(),
                &neighbor_slices,
                model_idx,
                output_idx,
                model_total,
                self.shadow_area,
                self.slice_zs[model_idx],
                self.print_zs[model_idx] + self.raft_z_offset,
                self.layer_heights[model_idx],
                &self.settings,
                plan,
                model_tool,
                support_tool,
                self.prev_tool,
                self.prime_tower_rect,
                emit_tower_shell,
                &self.wipe_wall_loops,
                prev_end_pos,
            );
            self.prev_tool = last_extrude_tool(&l, self.prev_tool);
            l
        } else {
            let print_z = self.print_zs[model_idx] + self.raft_z_offset;
            let layer_h = self.layer_heights[model_idx];
            let slice_z = self.slice_zs[model_idx];
            let mut combined = SliceLayer::new(output_idx, print_z, layer_h);
            let mut active_slices: Vec<(usize, Vec<Segment2D>)> = self
                .tool_bins
                .iter()
                .enumerate()
                .filter_map(|(i, (_, tb))| {
                    if tb[model_idx].is_empty() {
                        return None;
                    }
                    let segs = slice_bin_segments(&tb[model_idx], slice_z);
                    (!segs.is_empty()).then_some((i, segs))
                })
                .collect();
            if let Some(pos) = active_slices
                .iter()
                .position(|(i, _)| self.tool_bins[*i].0 == self.prev_tool)
            {
                if pos != 0 {
                    active_slices.swap(0, pos);
                }
            }
            let will_switch = active_slices.len() > 1
                || active_slices
                    .first()
                    .is_some_and(|(i, _)| self.tool_bins[*i].0 != self.prev_tool);

            let use_split_wipe_wall = self.settings.adhesion_type == AdhesionType::WipeWall
                && self.wipe_wall_loops.len() >= 2;
            let layer_wall: Vec<Polyline2D> = if use_split_wipe_wall {
                select_wipe_wall_rings(&self.wipe_wall_loops, model_idx)
            } else {
                Vec::new()
            };
            let inactive_wipe_tool: Option<u8> = if use_split_wipe_wall
                && active_slices.len() == 1
                && self.settings.tool_standby_temp_drop == 0
            {
                let inactive_needed: Vec<u8> = self
                    .tool_bins
                    .iter()
                    .enumerate()
                    .filter(|(i, (_, tb))| {
                        !active_slices.iter().any(|(ai, _)| ai == i)
                            && tb[model_idx + 1..].iter().any(|b| !b.is_empty())
                    })
                    .map(|(_, (t, _))| *t)
                    .collect();
                if inactive_needed.is_empty() {
                    None
                } else if inactive_needed.contains(&self.prev_tool) {
                    Some(self.prev_tool)
                } else {
                    Some(inactive_needed[model_idx % inactive_needed.len()])
                }
            } else {
                None
            };
            let append_inactive_wipe =
                |combined: &mut SliceLayer, tool: u8, poly: &Polyline2D| {
                    let mut wipe_pos: Option<Vec2> = None;
                    let mut wipe_tps = Vec::new();
                    append_polyline(&mut wipe_tps, poly, MoveKind::Skirt, tool, &mut wipe_pos);
                    combined.skirt.push(poly.clone());
                    combined.toolpaths.extend(wipe_tps);
                };
            let wipe_before = inactive_wipe_tool.is_some_and(|t| t == self.prev_tool);
            if wipe_before {
                if let Some(t) = inactive_wipe_tool {
                    append_inactive_wipe(&mut combined, t, &layer_wall[0]);
                    self.prev_tool = t;
                }
            }

            for (ord_idx, (tb_idx, segs)) in active_slices.iter().enumerate() {
                let (part_tool, ref tb) = self.tool_bins[*tb_idx];
                let mut part_neighbors: Vec<Vec<Segment2D>> = Vec::new();
                for &k in &neighbor_indices {
                    part_neighbors.push(slice_bin_segments(&tb[k], self.slice_zs[k]));
                }
                let part_neighbor_refs: Vec<&[Segment2D]> =
                    part_neighbors.iter().map(|v| v.as_slice()).collect();
                let support_tool = self.settings.support_tool.unwrap_or(part_tool);
                let switching_now = part_tool != self.prev_tool;
                let part_emit_shell = !will_switch && ord_idx == 0 && emit_tower_shell;
                let part_prime_rect = if switching_now || part_emit_shell {
                    self.prime_tower_rect
                } else {
                    None
                };
                let part_wall: &[Polyline2D] = if use_split_wipe_wall {
                    if active_slices.len() >= 2 {
                        if ord_idx == 0 {
                            &layer_wall[1..]
                        } else if ord_idx == 1 {
                            &layer_wall[0..1]
                        } else {
                            &[]
                        }
                    } else if inactive_wipe_tool.is_some() {
                        &layer_wall[1..]
                    } else {
                        &layer_wall[..]
                    }
                } else {
                    &self.wipe_wall_loops
                };
                let mut part_layer = Slicer::slice_layer_with_supports(
                    &tb[model_idx],
                    Some(segs.as_slice()),
                    &part_neighbor_refs,
                    model_idx,
                    output_idx,
                    model_total,
                    self.shadow_area,
                    slice_z,
                    print_z,
                    layer_h,
                    &self.settings,
                    if ord_idx == 0 { plan } else { None },
                    part_tool,
                    support_tool,
                    self.prev_tool,
                    part_prime_rect,
                    part_emit_shell,
                    part_wall,
                    if ord_idx == 0 { prev_end_pos } else { None },
                );
                if (use_split_wipe_wall && ord_idx >= 2)
                    || (!use_split_wipe_wall && ord_idx > 0)
                {
                    if use_split_wipe_wall {
                        part_layer.skirt.clear();
                    }
                    part_layer.toolpaths.retain(|s| s.kind != MoveKind::Skirt);
                }
                self.prev_tool = last_extrude_tool(&part_layer, part_tool);
                combined.contours.extend(part_layer.contours);
                combined.skirt.extend(part_layer.skirt);
                combined.perimeters.extend(part_layer.perimeters);
                combined.infill.extend(part_layer.infill);
                combined.supports.extend(part_layer.supports);
                combined.toolpaths.extend(part_layer.toolpaths);
            }
            if !wipe_before {
                if let Some(t) = inactive_wipe_tool {
                    append_inactive_wipe(&mut combined, t, &layer_wall[0]);
                    self.prev_tool = t;
                }
            }
            combined
        };
        if model_idx > 0 {
            if let Some(prev_layer) = self.layers.last() {
                apply_bridge_speed(
                    &mut layer,
                    &prev_layer.contours,
                    self.settings.first_layer_speed,
                    self.settings.extrusion_width,
                    self.settings.bridge_flow,
                    self.settings.bridge_flow_lead_in,
                );
            }
        }
        self.layers.push(layer);
        if model_idx >= self.settings.bottom_solid_layers {
            self.raw_slices[model_idx - self.settings.bottom_solid_layers] = None;
        }
        self.current_index += 1;
        !self.is_finished()
    }

    /// Slices up to `max_layers` layers and returns the completed layer count.
    pub fn step_layers(&mut self, max_layers: usize) -> usize {
        let limit = max_layers.max(1);
        for _ in 0..limit {
            if !self.step_layer() {
                break;
            }
        }
        self.current_index
    }

    /// Returns borrowed slice of layers computed so far.
    pub fn layers(&self) -> &[SliceLayer] {
        &self.layers
    }

    /// Consumes the job and returns the computed layers.
    pub fn into_layers(self) -> Vec<SliceLayer> {
        self.layers
    }
}

fn interp_edge_z(p: Vec3, q: Vec3, z: f64) -> Vec2 {
    let dz = q.z - p.z;
    if dz.abs() <= 1.0e-12 {
        return Vec2::new(p.x, p.y);
    }
    let t = (z - p.z) / dz;
    Vec2::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y))
}

fn find_best_match(
    segments: &[Segment2D],
    used: &[bool],
    target: Vec2,
    eps: f64,
) -> Option<(usize, f64, Vec2)> {
    let mut best: Option<(usize, f64, Vec2)> = None;
    for (j, seg) in segments.iter().enumerate() {
        if used[j] {
            continue;
        }
        let da = target.distance_to(seg.a);
        if da <= eps && best.map(|(_, bd, _)| da < bd).unwrap_or(true) {
            best = Some((j, da, seg.b));
        }
        let db = target.distance_to(seg.b);
        if db <= eps && best.map(|(_, bd, _)| db < bd).unwrap_or(true) {
            best = Some((j, db, seg.a));
        }
    }
    best
}

fn normalized_ccw_points(contour: &Polyline2D, reverse_order: bool) -> Vec<Vec2> {
    let iter: Box<dyn Iterator<Item = &Vec2>> = if reverse_order {
        Box::new(contour.points.iter().rev())
    } else {
        Box::new(contour.points.iter())
    };
    let mut clean: Vec<Vec2> = Vec::with_capacity(contour.points.len());
    for &pt in iter {
        if clean
            .last()
            .map(|prev| prev.distance_to(pt) > 1.0e-9)
            .unwrap_or(true)
        {
            clean.push(pt);
        }
    }
    if clean.len() >= 2 && clean[0].distance_to(*clean.last().unwrap()) <= 1.0e-9 {
        clean.pop();
    }
    clean
}

fn clean_ccw_ring(pts_in: Vec<Vec2>) -> Vec<Vec2> {
    let mut pts = pts_in;
    // Strip zero-length stubs and tiny hairpin teeth (< 0.1 mm reversal) that destabilize normals.
    for _ in 0..pts.len().max(1) {
        if pts.len() < 4 {
            break;
        }
        let n = pts.len();
        let mut remove_idx: Option<usize> = None;
        for i in 0..n {
            let prev = pts[(i + n - 1) % n];
            let curr = pts[i];
            let next = pts[(i + 1) % n];
            let e1 = curr.sub(prev);
            let e2 = next.sub(curr);
            let l1 = e1.length();
            let l2 = e2.length();
            if l1 <= 1.0e-5 || l2 <= 1.0e-5 {
                remove_idx = Some(i);
                break;
            }
            let dot = (e1.x * e2.x + e1.y * e2.y) / (l1 * l2);
            if dot < -0.996 && l1.min(l2) < 0.1 {
                remove_idx = Some(i);
                break;
            }
        }
        if let Some(idx) = remove_idx {
            pts.remove(idx);
        } else {
            break;
        }
    }
    pts
}

fn segment_intersection_params(p: Vec2, q: Vec2, r: Vec2, s: Vec2) -> Option<(f64, f64)> {
    let d1 = q.sub(p);
    let d2 = s.sub(r);
    let denom = d1.x * d2.y - d1.y * d2.x;
    if denom.abs() <= 1.0e-12 {
        return None;
    }
    let rp = r.sub(p);
    let t = (rp.x * d2.y - rp.y * d2.x) / denom;
    let u = (rp.x * d1.y - rp.y * d1.x) / denom;
    if t >= -1.0e-7 && t <= 1.0 + 1.0e-7 && u >= -1.0e-7 && u <= 1.0 + 1.0e-7 {
        Some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
    } else {
        None
    }
}

fn point_seg_dist_sq(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b.sub(a);
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 <= 1.0e-18 {
        let d = p.sub(a);
        return d.x * d.x + d.y * d.y;
    }
    let ap = p.sub(a);
    let t = ((ap.x * ab.x + ap.y * ab.y) / len2).clamp(0.0, 1.0);
    let proj = a.add(ab.scale(t));
    let d = p.sub(proj);
    d.x * d.x + d.y * d.y
}

fn vec2_dist_sq(a: Vec2, b: Vec2) -> f64 {
    let d = a.sub(b);
    d.x * d.x + d.y * d.y
}

fn loop_points_and_mids_all(poly: &Polyline2D, mut pred: impl FnMut(Vec2) -> bool) -> bool {
    let n = poly.points.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let a = poly.points[i];
        let b = poly.points[(i + 1) % n];
        if !pred(a) || !pred(Vec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)) {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
struct OffsetPrim {
    a: Vec2,
    b: Vec2,
    arc_center: Option<Vec2>,
}

/// Builds exact offset primitives for a CCW ring: shifted edges (un-trimmed at converging corners)
/// plus diverging corner miters (<= 90 deg) or circular arcs (> 90 deg).
///
/// Leaving shifted edges full-length without pre-trimming or emitting raw chords across shallow
/// converging notches (such as recessed model text) avoids placing invalid bridge chords inside
/// the clearance zone and prevents gaps along shallow curved hulls after intersection splitting.
fn build_exact_offset_primitives(pts: &[Vec2], distance: f64, outward: bool) -> Vec<OffsetPrim> {
    let n = pts.len();
    let sign = if outward { -1.0 } else { 1.0 };
    struct OffsetEdge {
        p1: Vec2,
        u: Vec2,
        n: Vec2,
        a: Vec2,
        b: Vec2,
    }

    let mut edges: Vec<OffsetEdge> = Vec::with_capacity(n);
    for i in 0..n {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        let d = p1.sub(p0);
        let len = d.length();
        if len <= 1.0e-12 {
            continue;
        }
        let u = Vec2::new(d.x / len, d.y / len);
        let nv = Vec2::new((-u.y) * sign, u.x * sign);
        edges.push(OffsetEdge {
            p1,
            u,
            n: nv,
            a: p0.add(nv.scale(distance)),
            b: p1.add(nv.scale(distance)),
        });
    }
    let m = edges.len();
    if m < 3 {
        return Vec::new();
    }

    let mut arcs: Vec<OffsetPrim> = Vec::new();
    for i in 0..m {
        let j = (i + 1) % m;
        let eu = edges[i].u;
        let en = edges[i].n;
        let nu = edges[j].u;
        let nn = edges[j].n;
        let cross = eu.x * nu.y - eu.y * nu.x;
        let dot = eu.x * nu.x + eu.y * nu.y;
        let turn = cross.atan2(dot);
        // Only diverging corners need miters or circular arcs; converging edges intersect downstream.
        if turn * sign >= -1.0e-6 {
            continue;
        }

        let vertex = edges[i].p1;
        if dot >= -1.0e-4 {
            let bisector = en.add(nn);
            let b_len = bisector.length();
            if b_len > 1.0e-9 {
                let b_unit = Vec2::new(bisector.x / b_len, bisector.y / b_len);
                let denom = b_unit.dot(en);
                if denom >= 0.706 {
                    let mp = vertex.add(b_unit.scale(distance / denom));
                    edges[i].b = mp;
                    edges[j].a = mp;
                    continue;
                }
            }
        }

        let a0 = en.y.atan2(en.x);
        let sweep = turn;
        let steps = ((sweep.abs() / (PI / 18.0)).ceil() as usize).max(1);
        let mut prev_p = edges[i].b;
        let next_a = edges[j].a;
        for s in 1..=steps {
            let cur_p = if s == steps {
                next_a
            } else {
                let theta = a0 + sweep * (s as f64) / (steps as f64);
                vertex.add(Vec2::new(theta.cos(), theta.sin()).scale(distance))
            };
            if vec2_dist_sq(prev_p, cur_p) > 1.0e-12 {
                arcs.push(OffsetPrim {
                    a: prev_p,
                    b: cur_p,
                    arc_center: Some(vertex),
                });
            }
            prev_p = cur_p;
        }
    }

    let mut prims = Vec::with_capacity(edges.len() + arcs.len());
    for e in edges {
        prims.push(OffsetPrim {
            a: e.a,
            b: e.b,
            arc_center: None,
        });
    }
    prims.extend(arcs);
    prims
}

/// Splits primitives at pairwise intersections and keeps sub-segments on the target side
/// whose true Euclidean clearance from `orig` is at least `distance - eps_d`.
fn split_and_filter_offset_primitives(
    prims: &[OffsetPrim],
    orig: &Polyline2D,
    orig_aabbs: &[(Vec2, Vec2, f64, f64, f64, f64)],
    distance: f64,
    outward: bool,
) -> Vec<(Vec2, Vec2)> {
    let k = prims.len();
    if k < 3 {
        return Vec::new();
    }
    let aabbs: Vec<(f64, f64, f64, f64)> = prims
        .iter()
        .map(|p| {
            (
                p.a.x.min(p.b.x) - 1.0e-5,
                p.a.x.max(p.b.x) + 1.0e-5,
                p.a.y.min(p.b.y) - 1.0e-5,
                p.a.y.max(p.b.y) + 1.0e-5,
            )
        })
        .collect();

    let mut splits: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; k];
    for i in 0..k {
        let (ax0, ax1, ay0, ay1) = aabbs[i];
        let pa = prims[i].a;
        let pb = prims[i].b;
        for j in (i + 1)..k {
            let (bx0, bx1, by0, by1) = aabbs[j];
            if ax1 < bx0 || bx1 < ax0 || ay1 < by0 || by1 < ay0 {
                continue;
            }
            if let Some((t, u)) = segment_intersection_params(pa, pb, prims[j].a, prims[j].b) {
                if t > 1.0e-6 && t < 1.0 - 1.0e-6 {
                    splits[i].push(t);
                }
                if u > 1.0e-6 && u < 1.0 - 1.0e-6 {
                    splits[j].push(u);
                }
            }
        }
    }

    let eps_d = (distance * 0.002).max(1.0e-5);
    let min_d_sq = (distance - eps_d) * (distance - eps_d);
    let want_inside = !outward;
    let mut kept = Vec::with_capacity(k);

    for (i, prim) in prims.iter().enumerate() {
        let ts = &mut splits[i];
        ts.sort_by(|a, b| a.total_cmp(b));
        let mut uniq = Vec::with_capacity(ts.len());
        uniq.push(ts[0]);
        for &t in &ts[1..] {
            if t - *uniq.last().unwrap() > 1.0e-6 {
                uniq.push(t);
            }
        }
        if *uniq.last().unwrap() < 1.0 - 1.0e-6 {
            uniq.push(1.0);
        } else {
            *uniq.last_mut().unwrap() = 1.0;
        }

        let d = prim.b.sub(prim.a);
        for w in uniq.windows(2) {
            let t0 = w[0];
            let t1 = w[1];
            let p0 = prim.a.add(d.scale(t0));
            let p1 = prim.a.add(d.scale(t1));
            if vec2_dist_sq(p0, p1) < 1.0e-11 {
                continue;
            }
            let mut mid = Vec2::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
            if let Some(center) = prim.arc_center {
                // Project arc chord midpoint back onto exact radius `distance` to compensate for chord sag.
                let v = mid.sub(center);
                let vl = v.length();
                if vl > 1.0e-9 {
                    mid = center.add(v.scale(distance / vl));
                }
            }
            if point_in_contour(mid, orig) != want_inside {
                continue;
            }
            let mut ok = true;
            for &(a, b, x0, x1, y0, y1) in orig_aabbs {
                if mid.x + distance < x0
                    || mid.x - distance > x1
                    || mid.y + distance < y0
                    || mid.y - distance > y1
                {
                    continue;
                }
                if point_seg_dist_sq(mid, a, b) < min_d_sq {
                    ok = false;
                    break;
                }
            }
            if ok {
                kept.push((p0, p1));
            }
        }
    }

    kept
}

/// Welds surviving directed offset segments, prunes open dead-end stubs, and traces CCW loops.
fn stitch_offset_loops(kept: &[(Vec2, Vec2)], weld_tol: f64) -> Vec<Vec<Vec2>> {
    if kept.len() < 3 {
        return Vec::new();
    }
    let weld_tol2 = weld_tol * weld_tol;
    let mut verts: Vec<Vec2> = Vec::with_capacity(kept.len() * 2);
    let intern_vertex = |verts: &mut Vec<Vec2>, pt: Vec2| -> usize {
        for (vi, &v) in verts.iter().enumerate() {
            if vec2_dist_sq(v, pt) <= weld_tol2 {
                return vi;
            }
        }
        verts.push(pt);
        verts.len() - 1
    };

    struct GraphEdge {
        u: usize,
        v: usize,
        dir: Vec2,
        alive: bool,
    }
    let mut edges: Vec<GraphEdge> = Vec::with_capacity(kept.len());
    for &(p0, p1) in kept {
        let u = intern_vertex(&mut verts, p0);
        let v = intern_vertex(&mut verts, p1);
        if u != v {
            let dir = verts[v].sub(verts[u]);
            let len = dir.length();
            if len > 1.0e-8 {
                edges.push(GraphEdge {
                    u,
                    v,
                    dir: Vec2::new(dir.x / len, dir.y / len),
                    alive: true,
                });
            }
        }
    }

    // Prune open dead-end stubs (from grazing arc/edge intersections) before cycle tracing.
    let mut changed = true;
    while changed {
        changed = false;
        let mut in_deg = vec![0usize; verts.len()];
        let mut out_deg = vec![0usize; verts.len()];
        for e in &edges {
            if e.alive {
                out_deg[e.u] += 1;
                in_deg[e.v] += 1;
            }
        }
        for e in &mut edges {
            if e.alive && (in_deg[e.u] == 0 || out_deg[e.v] == 0) {
                e.alive = false;
                changed = true;
            }
        }
    }

    let edge_count = edges.len();
    let active: Vec<usize> = edges
        .iter()
        .enumerate()
        .filter_map(|(ei, e)| e.alive.then_some(ei))
        .collect();
    if active.len() < 3 {
        return Vec::new();
    }

    let mut out_adj: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    for &ei in &active {
        out_adj[edges[ei].u].push(ei);
    }

    let mut used: Vec<bool> = edges.iter().map(|e| !e.alive).collect();
    let mut loops = Vec::new();
    for &start_edge in &active {
        if used[start_edge] {
            continue;
        }
        let mut path_edges: Vec<usize> = vec![start_edge];
        let mut path_verts: Vec<usize> = vec![edges[start_edge].u, edges[start_edge].v];
        let mut in_path = vec![false; edge_count];
        in_path[start_edge] = true;

        for _ in 0..(active.len() + 2) {
            let cur_edge = *path_edges.last().unwrap();
            let cur_v = *path_verts.last().unwrap();
            if cur_v == path_verts[0] {
                for &ei in &path_edges {
                    used[ei] = true;
                }
                let poly_pts: Vec<Vec2> = path_verts[..path_verts.len() - 1]
                    .iter()
                    .map(|&vi| verts[vi])
                    .collect();
                if poly_pts.len() >= 3 {
                    loops.push(poly_pts);
                }
                break;
            }

            let in_dir = edges[cur_edge].dir;
            let mut best_next: Option<usize> = None;
            let mut best_turn = f64::NEG_INFINITY;
            for &cand in &out_adj[cur_v] {
                if used[cand] || in_path[cand] {
                    continue;
                }
                let out_dir = edges[cand].dir;
                let cross = in_dir.x * out_dir.y - in_dir.y * out_dir.x;
                let dot = in_dir.x * out_dir.x + in_dir.y * out_dir.y;
                let mut turn = cross.atan2(dot);
                if (turn.abs() - PI).abs() < 1.0e-5 {
                    turn = -PI;
                }
                if turn > best_turn {
                    best_turn = turn;
                    best_next = Some(cand);
                }
            }

            let Some(next_e) = best_next else {
                break;
            };
            let next_v = edges[next_e].v;
            if let Some(loop_pos) = path_verts.iter().position(|&v| v == next_v) {
                if loop_pos > 0 {
                    // Extract elementary closed sub-cycle without consuming the stem before `loop_pos`,
                    // then rewind to `next_v` to finish tracing the stem's own cycle.
                    let sub_pts: Vec<Vec2> =
                        path_verts[loop_pos..].iter().map(|&vi| verts[vi]).collect();
                    if sub_pts.len() >= 3 {
                        loops.push(sub_pts);
                    }
                    for &ei in &path_edges[loop_pos..] {
                        used[ei] = true;
                        in_path[ei] = false;
                    }
                    used[next_e] = true;
                    path_edges.truncate(loop_pos);
                    path_verts.truncate(loop_pos + 1);
                    continue;
                }
            }
            path_edges.push(next_e);
            path_verts.push(next_v);
            in_path[next_e] = true;
        }
        used[start_edge] = true;
    }

    loops
}

fn offset_contour_directed_multi(
    contour: &Polyline2D,
    distance: f64,
    outward: bool,
) -> Vec<Polyline2D> {
    if !contour.closed || contour.points.len() < 3 || distance <= 0.0 {
        return Vec::new();
    }
    let area = contour.signed_area();
    if area.abs() <= 1.0e-9 {
        return Vec::new();
    }
    let pts = clean_ccw_ring(normalized_ccw_points(contour, area < 0.0));
    if pts.len() < 3 {
        return Vec::new();
    }
    let orig = Polyline2D {
        points: pts.clone(),
        closed: true,
    };
    let orig_aabbs: Vec<(Vec2, Vec2, f64, f64, f64, f64)> = (0..pts.len())
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            (a, b, a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y))
        })
        .collect();

    let prims = build_exact_offset_primitives(&pts, distance, outward);
    if prims.len() < 3 {
        return Vec::new();
    }

    let kept =
        split_and_filter_offset_primitives(&prims, &orig, &orig_aabbs, distance, outward);
    let weld_tol = (distance * 0.005).clamp(1.0e-5, 5.0e-3);
    let raw_loops = stitch_offset_loops(&kept, weld_tol);

    let mut valid: Vec<Polyline2D> = raw_loops
        .into_iter()
        .filter_map(|loop_pts| {
            let poly = Polyline2D {
                points: loop_pts,
                closed: true,
            };
            if poly.signed_area() <= 1.0e-3 {
                return None;
            }
            let simplified = Slicer::simplify_contour(&poly, 0.005);
            (simplified.points.len() >= 3 && simplified.signed_area() > 1.0e-3)
                .then_some(simplified)
        })
        .collect();

    valid.sort_by(|a, b| b.signed_area().total_cmp(&a.signed_area()));
    valid
}

fn slice_bin_segments(triangles: &[Triangle], z: f64) -> Vec<Segment2D> {
    let mut segs = Vec::new();
    for tri in triangles {
        if let Some(seg) = Slicer::intersect_triangle_z(tri, z) {
            segs.push(seg);
        }
    }
    segs
}

fn collect_scanline_crossings(
    edges: &[(Vec2, Vec2)],
    scan_y0: f64,
    spacing: f64,
    num_scans: usize,
) -> Vec<Vec<f64>> {
    let mut rows = vec![Vec::new(); num_scans];
    if num_scans == 0 || spacing <= 0.0 {
        return rows;
    }
    for &(p0, p1) in edges {
        let y_lo = p0.y.min(p1.y);
        let y_hi = p0.y.max(p1.y);
        if y_hi - y_lo <= 1.0e-12 {
            continue;
        }
        let k_start = (((y_lo - scan_y0) / spacing).floor().max(0.0) as usize).saturating_sub(1);
        let k_end = ((((y_hi - scan_y0) / spacing).ceil().max(0.0) as usize) + 1).min(num_scans - 1);
        let dx = p1.x - p0.x;
        let dy = p1.y - p0.y;
        for (k, row) in rows.iter_mut().enumerate().take(k_end + 1).skip(k_start) {
            let y = scan_y0 + (k as f64) * spacing;
            if (p0.y <= y && p1.y > y) || (p1.y <= y && p0.y > y) {
                row.push(p0.x + ((y - p0.y) / dy) * dx);
            }
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.total_cmp(b));
    }
    rows
}

fn crossings_to_intervals(sorted_crossings: &[f64]) -> Vec<(f64, f64)> {
    let mut ivs = Vec::with_capacity(sorted_crossings.len() / 2);
    for pair in sorted_crossings.chunks_exact(2) {
        if pair[1] - pair[0] > 1.0e-4 {
            ivs.push((pair[0], pair[1]));
        }
    }
    ivs
}

fn union_intervals(intervals: &mut Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    if intervals.is_empty() {
        return Vec::new();
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(intervals.len());
    for &(start, end) in intervals.iter() {
        if end - start <= 1.0e-5 {
            continue;
        }
        if let Some(last) = merged.last_mut() {
            if start <= last.1 + 1.0e-6 {
                last.1 = last.1.max(end);
                continue;
            }
        }
        merged.push((start, end));
    }
    merged
}

struct RotatedDepthPoly {
    depth: usize,
    edges: Vec<(Vec2, Vec2)>,
    min_y: f64,
    max_y: f64,
}

fn prepare_rotated_depth_polys(
    contours: &[(Polyline2D, usize)],
    cos_a: f64,
    sin_a: f64,
) -> (Vec<RotatedDepthPoly>, usize, f64, f64) {
    let mut polys = Vec::new();
    let mut max_depth = 0usize;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for (poly, depth) in contours {
        if !poly.closed || poly.points.len() < 3 {
            continue;
        }
        max_depth = max_depth.max(*depth);
        let mut p_min_y = f64::INFINITY;
        let mut p_max_y = f64::NEG_INFINITY;
        let rpoly: Vec<Vec2> = poly
            .points
            .iter()
            .map(|&p| {
                let rp = rotate_vec2(p, cos_a, -sin_a);
                min_y = min_y.min(rp.y);
                max_y = max_y.max(rp.y);
                p_min_y = p_min_y.min(rp.y);
                p_max_y = p_max_y.max(rp.y);
                rp
            })
            .collect();
        let edges = (0..rpoly.len())
            .map(|i| (rpoly[i], rpoly[(i + 1) % rpoly.len()]))
            .collect();
        polys.push(RotatedDepthPoly {
            depth: *depth,
            edges,
            min_y: p_min_y,
            max_y: p_max_y,
        });
    }

    (polys, max_depth, min_y, max_y)
}

fn collect_layered_scanline_intervals(
    polys: &[RotatedDepthPoly],
    max_depth: usize,
    scan_y0: f64,
    spacing: f64,
    num_scans: usize,
) -> Vec<Vec<(f64, f64)>> {
    let mut rows = vec![Vec::new(); num_scans];
    if num_scans == 0 || spacing <= 0.0 || polys.is_empty() {
        return rows;
    }

    let mut per_depth_rows: Vec<Vec<Vec<(f64, f64)>>> = (0..=max_depth)
        .map(|_| vec![Vec::new(); num_scans])
        .collect();
    let mut crossings = Vec::new();

    for poly in polys {
        if poly.max_y - poly.min_y <= 1.0e-12 {
            continue;
        }
        let k_start =
            (((poly.min_y - scan_y0) / spacing).floor().max(0.0) as usize).saturating_sub(1);
        let k_end =
            ((((poly.max_y - scan_y0) / spacing).ceil().max(0.0) as usize) + 1).min(num_scans - 1);
        for k in k_start..=k_end {
            let y = scan_y0 + (k as f64) * spacing;
            crossings.clear();
            for &(p0, p1) in &poly.edges {
                if (p0.y <= y && p1.y > y) || (p1.y <= y && p0.y > y) {
                    let dy = p1.y - p0.y;
                    crossings.push(p0.x + ((y - p0.y) / dy) * (p1.x - p0.x));
                }
            }
            if crossings.len() >= 2 {
                crossings.sort_by(|a, b| a.total_cmp(b));
                per_depth_rows[poly.depth][k].extend(crossings_to_intervals(&crossings));
            }
        }
    }

    for (k, row_out) in rows.iter_mut().enumerate() {
        let mut active: Vec<(f64, f64)> = Vec::new();
        for (d, depth_rows) in per_depth_rows.iter_mut().enumerate() {
            if depth_rows[k].is_empty() {
                continue;
            }
            let merged = union_intervals(&mut depth_rows[k]);
            if merged.is_empty() {
                continue;
            }
            if d % 2 == 0 {
                if active.is_empty() {
                    active = merged;
                } else {
                    active.extend(merged);
                    active = union_intervals(&mut active);
                }
            } else if !active.is_empty() {
                active = subtract_intervals(&active, &merged);
            }
        }
        *row_out = active;
    }
    rows
}

/// Computes per-scanline infill/skin intervals across progressive perimeter inset levels.
///
/// Where a deeper perimeter pass `k` survives inside an interval from `k - 1`, the interval narrows
/// to `k`. Where `k` crosses past an opposing wall or hole and vanishes, any remaining gap of at
/// least `min_gap` from `k - 1` is preserved so mixed-thickness parts (like 3DBenchy's cargo box)
/// still fill thin wall rims even when deeper perimeters survive on thicker walls.
fn collect_perim_level_scanline_rows(
    levels: &[Vec<(Polyline2D, usize)>],
    cos_a: f64,
    sin_a: f64,
    spacing: f64,
    min_gap: f64,
) -> (Vec<Vec<(f64, f64)>>, f64, f64) {
    if levels.is_empty() || spacing <= 0.0 {
        return (Vec::new(), 0.0, 0.0);
    }
    let (polys0, max_depth0, min_y, max_y) =
        prepare_rotated_depth_polys(&levels[0], cos_a, sin_a);
    if polys0.is_empty() || !min_y.is_finite() || !max_y.is_finite() {
        return (Vec::new(), 0.0, 0.0);
    }
    let y0 = min_y + spacing * 0.5;
    if y0 >= max_y {
        return (Vec::new(), y0, max_y);
    }
    let num_scans = (((max_y - y0) / spacing).ceil() as usize).max(1);
    let mut rows = collect_layered_scanline_intervals(&polys0, max_depth0, y0, spacing, num_scans);

    for level in &levels[1..] {
        let (polys_k, max_depth_k, _, _) = prepare_rotated_depth_polys(level, cos_a, sin_a);
        if polys_k.is_empty() {
            break;
        }
        let next_rows =
            collect_layered_scanline_intervals(&polys_k, max_depth_k, y0, spacing, num_scans);
        for row_idx in 0..rows.len() {
            if rows[row_idx].is_empty() {
                continue;
            }
            let next_row = &next_rows[row_idx];
            let nbr_start = row_idx.saturating_sub(2);
            let nbr_end = (row_idx + 2).min(next_rows.len().saturating_sub(1));
            let mut updated = Vec::with_capacity(rows[row_idx].len());
            for &(a, b) in &rows[row_idx] {
                let mut overlapped = false;
                for &(na, nb) in next_row {
                    let lo = a.max(na);
                    let hi = b.min(nb);
                    if hi - lo > 1.0e-5 {
                        updated.push((lo, hi));
                        overlapped = true;
                    }
                }
                if !overlapped && b - a >= min_gap {
                    // Only keep an uncovered interval if `level_k` isn't right next to it within 2
                    // scanlines (which happens on 90-deg corners of wide walls).
                    let adj_to_next = (nbr_start..=nbr_end).any(|ri| {
                        ri != row_idx
                            && next_rows[ri]
                                .iter()
                                .any(|&(na, nb)| b.min(nb) > a.max(na) - spacing)
                    });
                    if !adj_to_next {
                        updated.push((a, b));
                    }
                }
            }
            rows[row_idx] = updated;
        }
    }

    (rows, y0, max_y)
}

fn generate_rectilinear_infill_layered(
    perim_levels: &[Vec<(Polyline2D, usize)>],
    min_gap: f64,
    spacing: f64,
    angle_deg: f64,
) -> Vec<Segment2D> {
    let mut result = Vec::new();
    if spacing <= 0.0 || perim_levels.is_empty() {
        return result;
    }
    let rad = angle_deg * PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let (rows, y0, max_y) =
        collect_perim_level_scanline_rows(perim_levels, cos_a, sin_a, spacing, min_gap);
    if rows.is_empty() {
        return result;
    }
    for (k, ivs) in rows.iter().enumerate() {
        let scan_y = y0 + (k as f64) * spacing;
        if scan_y >= max_y {
            break;
        }
        for &(x0, x1) in ivs {
            if x1 - x0 > 1.0e-4 {
                let a = rotate_vec2(Vec2::new(x0, scan_y), cos_a, sin_a);
                let b = rotate_vec2(Vec2::new(x1, scan_y), cos_a, sin_a);
                result.push(Segment2D::new(a, b));
            }
        }
    }
    result
}

fn generate_rectilinear_infill_and_skins_layered(
    perim_levels: &[Vec<(Polyline2D, usize)>],
    min_gap: f64,
    neighbor_slices: &[&[Segment2D]],
    solid_spacing: f64,
    sparse_spacing: f64,
    angle_deg: f64,
) -> (Vec<Segment2D>, Vec<Segment2D>) {
    if perim_levels.is_empty() || solid_spacing <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    if sparse_spacing > 0.0 && sparse_spacing <= solid_spacing + 1.0e-6 {
        return (
            Vec::new(),
            generate_rectilinear_infill_layered(perim_levels, min_gap, solid_spacing, angle_deg),
        );
    }
    if neighbor_slices.is_empty() {
        return if sparse_spacing > 0.0 {
            (
                generate_rectilinear_infill_layered(perim_levels, min_gap, sparse_spacing, angle_deg),
                Vec::new(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
    }

    let rad = angle_deg * PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();

    let rotated_neighbors: Vec<Vec<(Vec2, Vec2)>> = neighbor_slices
        .iter()
        .map(|segs| {
            segs.iter()
                .map(|s| {
                    (
                        rotate_vec2(s.a, cos_a, -sin_a),
                        rotate_vec2(s.b, cos_a, -sin_a),
                    )
                })
                .collect()
        })
        .collect();

    let mut skin_segs = Vec::new();
    let (layer_rows_solid, y0_solid, max_y_solid) =
        collect_perim_level_scanline_rows(perim_levels, cos_a, sin_a, solid_spacing, min_gap);
    if !layer_rows_solid.is_empty() {
        let num_solid = layer_rows_solid.len();
        let nbr_rows: Vec<Vec<Vec<f64>>> = rotated_neighbors
            .iter()
            .map(|edges| collect_scanline_crossings(edges, y0_solid, solid_spacing, num_solid))
            .collect();

        for (k, layer_ivs) in layer_rows_solid.iter().enumerate() {
            let scan_y = y0_solid + (k as f64) * solid_spacing;
            if scan_y >= max_y_solid {
                break;
            }
            if layer_ivs.is_empty() {
                continue;
            }
            let skin = split_scanline_skin(layer_ivs, &nbr_rows, k, solid_spacing);
            for (x0, x1) in skin {
                if x1 - x0 > 1.0e-4 {
                    let a = rotate_vec2(Vec2::new(x0, scan_y), cos_a, sin_a);
                    let b = rotate_vec2(Vec2::new(x1, scan_y), cos_a, sin_a);
                    skin_segs.push(Segment2D::new(a, b));
                }
            }
        }
    }

    let mut sparse_segs = Vec::new();
    if sparse_spacing > 0.0 {
        let (layer_rows_sparse, y0_sparse, max_y_sparse) =
            collect_perim_level_scanline_rows(perim_levels, cos_a, sin_a, sparse_spacing, min_gap);
        if !layer_rows_sparse.is_empty() {
            let num_sparse = layer_rows_sparse.len();
            let nbr_rows: Vec<Vec<Vec<f64>>> = rotated_neighbors
                .iter()
                .map(|edges| collect_scanline_crossings(edges, y0_sparse, sparse_spacing, num_sparse))
                .collect();

            for (k, layer_ivs) in layer_rows_sparse.iter().enumerate() {
                let scan_y = y0_sparse + (k as f64) * sparse_spacing;
                if scan_y >= max_y_sparse {
                    break;
                }
                if layer_ivs.is_empty() {
                    continue;
                }
                let skin = split_scanline_skin(layer_ivs, &nbr_rows, k, solid_spacing);
                let sparse_ivs = subtract_intervals(layer_ivs, &skin);
                for (x0, x1) in sparse_ivs {
                    if x1 - x0 > 1.0e-4 {
                        let a = rotate_vec2(Vec2::new(x0, scan_y), cos_a, sin_a);
                        let b = rotate_vec2(Vec2::new(x1, scan_y), cos_a, sin_a);
                        sparse_segs.push(Segment2D::new(a, b));
                    }
                }
            }
        }
    }

    (sparse_segs, skin_segs)
}

fn poly_aabb(poly: &Polyline2D) -> Option<(f64, f64, f64, f64)> {
    if !poly.closed || poly.points.len() < 3 {
        return None;
    }
    let mut x0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y0 = f64::INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for &p in &poly.points {
        x0 = x0.min(p.x);
        x1 = x1.max(p.x);
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    Some((x0, x1, y0, y1))
}

/// Clips a closed perimeter loop against boundary polygons, keeping only sub-chains matching `keep`.
fn clip_loop_against_polygons(
    poly: &Polyline2D,
    clip_polys: &[&Polyline2D],
    min_len: f64,
    keep: impl Fn(Vec2) -> bool,
) -> Vec<Polyline2D> {
    let n = poly.points.len();
    if !poly.closed || n < 3 {
        return Vec::new();
    }

    let clip_aabbs: Vec<(&Polyline2D, f64, f64, f64, f64)> = clip_polys
        .iter()
        .filter_map(|&cp| poly_aabb(cp).map(|(x0, x1, y0, y1)| (cp, x0, x1, y0, y1)))
        .collect();

    if loop_points_and_mids_all(poly, &keep) {
        let mut intersects = false;
        'outer: for i in 0..n {
            let a = poly.points[i];
            let b = poly.points[(i + 1) % n];
            let ex0 = a.x.min(b.x) - 1.0e-6;
            let ex1 = a.x.max(b.x) + 1.0e-6;
            let ey0 = a.y.min(b.y) - 1.0e-6;
            let ey1 = a.y.max(b.y) + 1.0e-6;
            for &(cp, cx0, cx1, cy0, cy1) in &clip_aabbs {
                if ex1 < cx0 || ex0 > cx1 || ey1 < cy0 || ey0 > cy1 {
                    continue;
                }
                let m = cp.points.len();
                for j in 0..m {
                    if segment_intersection_params(a, b, cp.points[j], cp.points[(j + 1) % m]).is_some()
                    {
                        intersects = true;
                        break 'outer;
                    }
                }
            }
        }
        if !intersects {
            return vec![poly.clone()];
        }
    }

    let mut kept_segs: Vec<(Vec2, Vec2)> = Vec::new();
    let mut ts: Vec<f64> = Vec::new();
    for i in 0..n {
        let a = poly.points[i];
        let b = poly.points[(i + 1) % n];
        if a.distance_to(b) <= 1.0e-7 {
            continue;
        }
        ts.clear();
        ts.push(0.0);
        ts.push(1.0);
        let ex0 = a.x.min(b.x) - 1.0e-6;
        let ex1 = a.x.max(b.x) + 1.0e-6;
        let ey0 = a.y.min(b.y) - 1.0e-6;
        let ey1 = a.y.max(b.y) + 1.0e-6;
        for &(cp, cx0, cx1, cy0, cy1) in &clip_aabbs {
            if ex1 < cx0 || ex0 > cx1 || ey1 < cy0 || ey0 > cy1 {
                continue;
            }
            let m = cp.points.len();
            for j in 0..m {
                if let Some((t, _)) =
                    segment_intersection_params(a, b, cp.points[j], cp.points[(j + 1) % m])
                {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() <= 1.0e-7);

        let d = b.sub(a);
        for w in ts.windows(2) {
            if w[1] - w[0] <= 1.0e-7 {
                continue;
            }
            let p0 = a.add(d.scale(w[0]));
            let p1 = a.add(d.scale(w[1]));
            let mid = a.add(d.scale(0.5 * (w[0] + w[1])));
            if p0.distance_to(p1) > 1.0e-6 && keep(mid) {
                kept_segs.push((p0, p1));
            }
        }
    }

    if kept_segs.is_empty() {
        return Vec::new();
    }

    let mut chains: Vec<Vec<Vec2>> = Vec::new();
    for (p0, p1) in kept_segs {
        if let Some(last_chain) = chains.last_mut() {
            if last_chain.last().unwrap().distance_to(p0) <= 1.0e-5 {
                if last_chain.last().unwrap().distance_to(p1) > 1.0e-6 {
                    last_chain.push(p1);
                }
                continue;
            }
        }
        chains.push(vec![p0, p1]);
    }

    if chains.len() >= 2 {
        let wraps = chains
            .last()
            .unwrap()
            .last()
            .unwrap()
            .distance_to(chains[0][0])
            <= 1.0e-5;
        if wraps {
            let mut merged = chains.pop().unwrap();
            let first = chains.remove(0);
            merged.extend_from_slice(&first[1..]);
            chains.insert(0, merged);
        }
    }

    chains
        .into_iter()
        .filter_map(|mut pts| {
            if pts.len() < 2 {
                return None;
            }
            let is_closed = pts.len() >= 4 && pts[0].distance_to(*pts.last().unwrap()) <= 1.0e-5;
            if is_closed {
                pts.pop();
            }
            if pts.len() < if is_closed { 3 } else { 2 } {
                return None;
            }
            let mut len = 0.0_f64;
            for w in pts.windows(2) {
                len += w[0].distance_to(w[1]);
            }
            if is_closed {
                len += pts.last().unwrap().distance_to(pts[0]);
            }
            (len >= min_len).then_some(Polyline2D {
                points: pts,
                closed: is_closed,
            })
        })
        .collect()
}

fn point_in_layered_contours(pt: Vec2, contours: &[Polyline2D], depths: &[usize]) -> bool {
    let mut inside_outer = false;
    for (i, c) in contours.iter().enumerate() {
        if !c.closed {
            continue;
        }
        let d = depths.get(i).copied().unwrap_or(0);
        if point_in_contour(pt, c) {
            if d % 2 == 1 {
                return false;
            }
            inside_outer = true;
        }
    }
    inside_outer
}

fn intersect_intervals(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let start = a[i].0.max(b[j].0);
        let end = a[i].1.min(b[j].1);
        if end - start > 1.0e-5 {
            out.push((start, end));
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn subtract_intervals(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut j = 0usize;
    for &(mut start, end) in a {
        while j < b.len() && b[j].1 <= start + 1.0e-6 {
            j += 1;
        }
        let mut k = j;
        while k < b.len() && b[k].0 < end - 1.0e-6 {
            if b[k].0 > start + 1.0e-5 {
                out.push((start, b[k].0));
            }
            if b[k].1 >= end - 1.0e-6 {
                start = end;
                break;
            }
            start = b[k].1;
            k += 1;
        }
        if end - start > 1.0e-5 {
            out.push((start, end));
        }
    }
    out
}

fn expand_and_clamp_intervals(
    skin: &[(f64, f64)],
    bounds: &[(f64, f64)],
    expand: f64,
) -> Vec<(f64, f64)> {
    if skin.is_empty() || bounds.is_empty() {
        return Vec::new();
    }
    let mut expanded: Vec<(f64, f64)> = skin
        .iter()
        .map(|&(a, b)| (a - expand, b + expand))
        .collect();
    expanded.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(expanded.len());
    for (a, b) in expanded {
        if let Some(last) = merged.last_mut() {
            if a <= last.1 + 1.0e-6 {
                last.1 = last.1.max(b);
                continue;
            }
        }
        merged.push((a, b));
    }
    intersect_intervals(&merged, bounds)
}

fn split_scanline_skin(
    layer_ivs: &[(f64, f64)],
    nbr_rows: &[Vec<Vec<f64>>],
    scan_idx: usize,
    solid_spacing: f64,
) -> Vec<(f64, f64)> {
    let mut interior = layer_ivs.to_vec();
    for rows in nbr_rows {
        if interior.is_empty() {
            break;
        }
        let n_ivs = crossings_to_intervals(&rows[scan_idx]);
        interior = intersect_intervals(&interior, &n_ivs);
    }
    let raw_skin: Vec<(f64, f64)> = subtract_intervals(layer_ivs, &interior)
        .into_iter()
        .filter(|&(a, b)| b - a >= solid_spacing * 0.5)
        .collect();
    expand_and_clamp_intervals(&raw_skin, layer_ivs, solid_spacing)
}

fn rotate_vec2(p: Vec2, cos_a: f64, sin_a: f64) -> Vec2 {
    Vec2::new(p.x * cos_a - p.y * sin_a, p.x * sin_a + p.y * cos_a)
}

fn rdp_open(pts: &[Vec2], tolerance: f64) -> Vec<Vec2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;

    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let a = pts[start];
        let b = pts[end];
        let mut max_d = -1.0_f64;
        let mut max_idx = start;
        for (idx, &p) in pts.iter().enumerate().take(end).skip(start + 1) {
            let d = point_line_distance(p, a, b);
            if d > max_d {
                max_d = d;
                max_idx = idx;
            }
        }
        if max_d > tolerance {
            keep[max_idx] = true;
            stack.push((start, max_idx));
            stack.push((max_idx, end));
        }
    }

    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect()
}

fn point_line_distance(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b.sub(a);
    let len = ab.length();
    if len <= 1.0e-12 {
        return p.distance_to(a);
    }
    ((p.x - a.x) * ab.y - (p.y - a.y) * ab.x).abs() / len
}

fn cross_2d(o: Vec2, a: Vec2, b: Vec2) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn point_strictly_inside_ccw_convex(p: Vec2, hull: &[Vec2]) -> bool {
    let n = hull.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let e0 = hull[i];
        let e1 = hull[(i + 1) % n];
        if cross_2d(e0, e1, p) <= 1.0e-7 {
            return false;
        }
    }
    true
}

pub(crate) fn mesh_shadow_hull(mesh: &Mesh, extra_points: &[Vec2]) -> Option<Polyline2D> {
    let mut extremes: [Option<(f64, Vec2)>; 8] = [None; 8];
    let mut update_extremes = |p: Vec2| {
        if !p.x.is_finite() || !p.y.is_finite() {
            return;
        }
        let keys = [p.x, -p.x, p.y, -p.y, p.x + p.y, -(p.x + p.y), p.x - p.y, -(p.x - p.y)];
        for (slot, key) in extremes.iter_mut().zip(keys) {
            match slot {
                Some((best, _)) if key >= *best => {}
                _ => *slot = Some((key, p)),
            }
        }
    };

    for tri in &mesh.triangles {
        update_extremes(Vec2::new(tri.v0.x, tri.v0.y));
        update_extremes(Vec2::new(tri.v1.x, tri.v1.y));
        update_extremes(Vec2::new(tri.v2.x, tri.v2.y));
    }
    for &p in extra_points {
        update_extremes(p);
    }

    let extreme_pts: Vec<Vec2> = extremes.iter().filter_map(|e| e.map(|(_, p)| p)).collect();
    if extreme_pts.is_empty() {
        return None;
    }

    let inner_hull = Slicer::convex_hull_2d(&extreme_pts);
    let mut candidates = extreme_pts.clone();
    let mut push_candidate = |p: Vec2| {
        if !p.x.is_finite() || !p.y.is_finite() {
            return;
        }
        let inside = inner_hull
            .as_ref()
            .is_some_and(|h| point_strictly_inside_ccw_convex(p, &h.points));
        if !inside {
            candidates.push(p);
        }
    };

    for tri in &mesh.triangles {
        push_candidate(Vec2::new(tri.v0.x, tri.v0.y));
        push_candidate(Vec2::new(tri.v1.x, tri.v1.y));
        push_candidate(Vec2::new(tri.v2.x, tri.v2.y));
    }
    candidates.extend(extra_points.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite()));

    Slicer::convex_hull_2d(&candidates).or_else(|| {
        let min_x = extremes[0]?.1.x;
        let max_x = extremes[1]?.1.x;
        let min_y = extremes[2]?.1.y;
        let max_y = extremes[3]?.1.y;
        Some(Polyline2D {
            points: vec![
                Vec2::new(min_x - 0.5, min_y - 0.5),
                Vec2::new(max_x + 0.5, min_y - 0.5),
                Vec2::new(max_x + 0.5, max_y + 0.5),
                Vec2::new(min_x - 0.5, max_y + 0.5),
            ],
            closed: true,
        })
    })
}

fn offset_convex_ccw_rounded(hull: &Polyline2D, radius: f64) -> Option<Polyline2D> {
    let n = hull.points.len();
    if !hull.closed || n < 3 || radius <= 0.0 {
        return None;
    }
    let mut out_pts: Vec<Vec2> = Vec::with_capacity(n * 3);
    for i in 0..n {
        let prev = hull.points[(i + n - 1) % n];
        let curr = hull.points[i];
        let next = hull.points[(i + 1) % n];

        let e_in = curr.sub(prev);
        let e_out = next.sub(curr);
        let l_in = e_in.length();
        let l_out = e_out.length();
        if l_in <= 1.0e-12 || l_out <= 1.0e-12 {
            continue;
        }

        // For a CCW polygon, the outward edge normal lies to the right of edge direction.
        let n_in = Vec2::new(e_in.y / l_in, -e_in.x / l_in);
        let n_out = Vec2::new(e_out.y / l_out, -e_out.x / l_out);
        let a0 = n_in.y.atan2(n_in.x);
        let a1 = n_out.y.atan2(n_out.x);
        let mut sweep = a1 - a0;
        if sweep < 0.0 {
            sweep += 2.0 * PI;
        }
        if sweep > PI + 1.0e-6 {
            sweep = 0.0;
        }

        let steps = ((sweep / (PI / 8.0)).ceil() as usize).clamp(1, 8);
        for s in 0..=steps {
            let theta = a0 + sweep * (s as f64) / (steps as f64);
            let pt = Vec2::new(curr.x + radius * theta.cos(), curr.y + radius * theta.sin());
            if out_pts
                .last()
                .map(|last| last.distance_to(pt) > 1.0e-6)
                .unwrap_or(true)
            {
                out_pts.push(pt);
            }
        }
    }
    if out_pts.len() >= 2 && out_pts[0].distance_to(*out_pts.last().unwrap()) <= 1.0e-6 {
        out_pts.pop();
    }
    (out_pts.len() >= 3).then_some(Polyline2D {
        points: out_pts,
        closed: true,
    })
}

fn dist_to_segment(pt: Vec2, a: Vec2, b: Vec2) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1.0e-12 {
        return pt.distance_to(a);
    }
    let t = (((pt.x - a.x) * abx + (pt.y - a.y) * aby) / len_sq).clamp(0.0, 1.0);
    let proj = Vec2::new(a.x + abx * t, a.y + aby * t);
    pt.distance_to(proj)
}

fn point_supported_by_contours(pt: Vec2, contours: &[Polyline2D], tol: f64) -> bool {
    let mut inside = false;
    for c in contours {
        if !c.closed || c.points.len() < 3 {
            continue;
        }
        if point_in_contour(pt, c) {
            inside = !inside;
        }
        let n = c.points.len();
        for i in 0..n {
            if dist_to_segment(pt, c.points[i], c.points[(i + 1) % n]) <= tol {
                return true;
            }
        }
    }
    inside
}

/// Splits extrusion segment `s` where it leaves or regains support from `prev_contours`, and
/// says which pieces are bridges.
///
/// The ends and midpoint are tested first. Only when they disagree is the segment sampled every
/// 0.25 mm, which keeps the cost low on layers that are all supported or all bridged. Unsupported
/// stretches shorter than 0.4 mm are treated as supported, like a bridge segment shorter than that.
fn split_at_support(s: &ToolpathSegment, prev_contours: &[Polyline2D], tol: f64) -> Vec<(ToolpathSegment, bool)> {
    const MIN_BRIDGE: f64 = 0.4;
    const STEP: f64 = 0.25;
    let len = s.start.distance_to(s.end);
    let at = |t: f64| Vec2::new(s.start.x + (s.end.x - s.start.x) * t, s.start.y + (s.end.y - s.start.y) * t);
    let air = |t: f64| !point_supported_by_contours(at(t), prev_contours, tol);
    let mid_air = air(0.5);
    if len < MIN_BRIDGE {
        return vec![(*s, false)];
    }
    if air(0.0) == mid_air && air(1.0) == mid_air {
        return vec![(*s, mid_air)];
    }
    let n = ((len / STEP).ceil() as usize).clamp(2, 400);
    let flags: Vec<bool> = (0..n).map(|k| air((k as f64 + 0.5) / n as f64)).collect();
    // Runs of equal flags as (first sample, end sample, over air).
    let mut runs: Vec<(usize, usize, bool)> = Vec::new();
    for (k, &f) in flags.iter().enumerate() {
        match runs.last_mut() {
            Some(r) if r.2 == f => r.1 = k + 1,
            _ => runs.push((k, k + 1, f)),
        }
    }
    let piece = len / n as f64;
    for r in &mut runs {
        if r.2 && ((r.1 - r.0) as f64) * piece < MIN_BRIDGE {
            r.2 = false;
        }
    }
    let mut merged: Vec<(usize, usize, bool)> = Vec::new();
    for r in runs {
        match merged.last_mut() {
            Some(m) if m.2 == r.2 => m.1 = r.1,
            _ => merged.push(r),
        }
    }
    merged
        .into_iter()
        .map(|(a, b, bridge)| {
            let mut p = *s;
            p.start = if a == 0 { s.start } else { at(a as f64 / n as f64) };
            p.end = if b == n { s.end } else { at(b as f64 / n as f64) };
            (p, bridge)
        })
        .collect()
}

/// Slows extrusions over air to `bridge_speed` and thins them to `bridge_flow`.
///
/// A bridge is extrusion that is not over the previous layer's `prev_contours`; segments are split
/// where they leave support (`split_at_support`). Bridge flow below 1.0 stretches the bead between
/// its anchors, and the tension keeps it from sagging. The hot end answers a flow change late, so
/// flow drops `lead_in` mm before each bridge along the extrusion that leads into it, splitting the
/// segment where the lead-in begins. That way the pressure has fallen by the time the nozzle leaves
/// the support. After the bridge, flow returns to normal at once, and normal extrusion is expected
/// to restore the pressure.
fn apply_bridge_speed(
    layer: &mut SliceLayer,
    prev_contours: &[Polyline2D],
    bridge_speed: f64,
    ew: f64,
    bridge_flow: f64,
    lead_in: f64,
) {
    if prev_contours.is_empty() || bridge_speed <= 0.0 {
        return;
    }
    let tol = ew * 0.65;
    let mut tps: Vec<ToolpathSegment> = Vec::with_capacity(layer.toolpaths.len());
    let mut bridge: Vec<bool> = Vec::with_capacity(layer.toolpaths.len());
    for s in &layer.toolpaths {
        let candidate = matches!(
            s.kind,
            MoveKind::Perimeter | MoveKind::OuterPerimeter | MoveKind::SolidInfill | MoveKind::Infill
        ) && s.speed_override.is_none();
        if !candidate {
            tps.push(*s);
            bridge.push(false);
            continue;
        }
        for (mut p, is_bridge) in split_at_support(s, prev_contours, tol) {
            if is_bridge {
                p.speed_override = Some(bridge_speed);
            }
            tps.push(p);
            bridge.push(is_bridge);
        }
    }
    let flow_active = bridge_flow.is_finite() && bridge_flow > 0.0 && (bridge_flow - 1.0).abs() > 1.0e-6;
    if !flow_active || !bridge.contains(&true) {
        layer.toolpaths = tps;
        return;
    }

    // Walk backward from each bridge along connected extrusion to find the lead-in: for each
    // segment, how many mm at its end run at bridge flow.
    let lead_in = if lead_in.is_finite() { lead_in.max(0.0) } else { 0.0 };
    let mut lead = vec![0.0_f64; tps.len()];
    let mut rem = 0.0_f64;
    for i in (0..tps.len()).rev() {
        let s = &tps[i];
        if bridge[i] {
            rem = lead_in;
            continue;
        }
        let joined = tps.get(i + 1).is_some_and(|n| {
            n.kind != MoveKind::Travel && n.tool == s.tool && s.end.approx_eq(n.start, 1.0e-4)
        });
        if s.kind == MoveKind::Travel || !joined || rem <= 1.0e-6 {
            rem = 0.0;
            continue;
        }
        let len = s.start.distance_to(s.end);
        lead[i] = rem.min(len);
        rem -= lead[i];
    }

    let mut out = Vec::with_capacity(tps.len() + 8);
    for (i, s) in tps.iter().enumerate() {
        if bridge[i] {
            out.push(s.with_flow(bridge_flow));
            continue;
        }
        let len = s.start.distance_to(s.end);
        let d = lead[i];
        if d <= 1.0e-6 {
            out.push(*s);
        } else if d >= len - 1.0e-6 {
            out.push(s.with_flow(bridge_flow));
        } else {
            let t = (len - d) / len;
            let split = Vec2::new(s.start.x + (s.end.x - s.start.x) * t, s.start.y + (s.end.y - s.start.y) * t);
            let mut head = *s;
            head.end = split;
            let mut tail = *s;
            tail.start = split;
            out.push(head);
            out.push(tail.with_flow(bridge_flow));
        }
    }
    layer.toolpaths = out;
}

fn select_wipe_wall_rings(loops: &[Polyline2D], model_index: usize) -> Vec<Polyline2D> {
    if model_index == 0 || loops.len() < 7 {
        return loops.to_vec();
    }
    // `generate_skirt` orders rings outermost-first: [7, 6, 5, 4, 3, 2, 1].
    // Keep rings 6, 4, and 2 vertically (skipping 1, 3, 5, 7) for a wider anchored base.
    let base = loops.len() - 7;
    vec![
        loops[base + 1].clone(),
        loops[base + 3].clone(),
        loops[base + 5].clone(),
    ]
}

fn append_polylines_nearest(
    toolpaths: &mut Vec<ToolpathSegment>,
    polys: &[&Polyline2D],
    kind: MoveKind,
    tool: u8,
    reverse_dir: bool,
    cur_pos: &mut Option<Vec2>,
) {
    if polys.is_empty() {
        return;
    }
    let mut used = vec![false; polys.len()];
    for _ in 0..polys.len() {
        let chosen = if let Some(pos) = *cur_pos {
            let mut best_i = None;
            let mut best_d = f64::INFINITY;
            for (i, poly) in polys.iter().enumerate() {
                if used[i] || poly.points.len() < 2 {
                    continue;
                }
                let d = if poly.closed {
                    poly.points
                        .iter()
                        .map(|&p| pos.distance_to(p))
                        .fold(f64::INFINITY, f64::min)
                } else {
                    pos.distance_to(poly.points[0])
                        .min(pos.distance_to(*poly.points.last().unwrap()))
                };
                if d < best_d {
                    best_d = d;
                    best_i = Some(i);
                }
            }
            best_i
        } else if reverse_dir {
            used.iter().rposition(|&u| !u)
        } else {
            used.iter().position(|&u| !u)
        };
        let Some(idx) = chosen else {
            break;
        };
        used[idx] = true;
        append_polyline_dir(toolpaths, polys[idx], kind, tool, reverse_dir, cur_pos);
    }
}

fn rect_polyline(x0: f64, y0: f64, x1: f64, y1: f64) -> Polyline2D {
    Polyline2D {
        points: vec![
            Vec2::new(x0, y0),
            Vec2::new(x1, y0),
            Vec2::new(x1, y1),
            Vec2::new(x0, y1),
        ],
        closed: true,
    }
}

fn append_prime_tower(
    toolpaths: &mut Vec<ToolpathSegment>,
    rect: (f64, f64, f64, f64),
    dense: bool,
    layer_idx: usize,
    ew: f64,
    tool: u8,
    cur_pos: &mut Option<Vec2>,
) {
    let (rx0, ry0, rx1, ry1) = rect;
    let w = rx1 - rx0;
    let d = ry1 - ry0;
    if w < ew * 4.0 || d < ew * 4.0 || ew <= 0.0 {
        return;
    }
    let first_layer = layer_idx == 0;

    // Solid 2-layer raft pad (expanded +12 mm on all sides) so the tower anchors like a full raft.
    let raft_pad = 12.0;
    if layer_idx <= 1 {
        let px0 = rx0 - raft_pad;
        let py0 = ry0 - raft_pad;
        let px1 = rx1 + raft_pad;
        let py1 = ry1 + raft_pad;
        let pad_outer = rect_polyline(px0 + 0.5 * ew, py0 + 0.5 * ew, px1 - 0.5 * ew, py1 - 0.5 * ew);
        let pad_inner = rect_polyline(px0 + 1.5 * ew, py0 + 1.5 * ew, px1 - 1.5 * ew, py1 - 1.5 * ew);
        append_polyline(toolpaths, &pad_outer, MoveKind::PrimeTower, tool, cur_pos);
        append_polyline(toolpaths, &pad_inner, MoveKind::PrimeTower, tool, cur_pos);
        let fill_bounds = rect_polyline(px0 + ew * 2.0, py0 + ew * 2.0, px1 - ew * 2.0, py1 - ew * 2.0);
        let angle = if layer_idx == 0 { 0.0 } else { 90.0 };
        let pad_fill = Slicer::generate_rectilinear_infill(&[fill_bounds], ew * 0.95, angle);
        append_segments_serpentine_with_connect(
            toolpaths,
            &pad_fill,
            MoveKind::PrimeTower,
            tool,
            cur_pos,
            0.0,
            &[],
            &[],
        );
        return;
    }

    // Angled 45-degree gusset supports connecting the raft pad up to the post (layers 2..=22).
    if layer_idx <= 22 {
        let t = 1.0 - ((layer_idx - 2) as f64 / 20.0);
        let flare = raft_pad * t;
        if flare >= ew {
            let cx = 0.5 * (rx0 + rx1);
            let cy = 0.5 * (ry0 + ry1);
            let fin_w = (ew * 2.2).max(1.0);
            let fins = [
                rect_polyline(rx0 - flare, cy - fin_w, rx0 + ew, cy + fin_w),
                rect_polyline(rx1 - ew, cy - fin_w, rx1 + flare, cy + fin_w),
                rect_polyline(cx - fin_w, ry0 - flare, cx + fin_w, ry0 + ew),
                rect_polyline(cx - fin_w, ry1 - ew, cx + fin_w, ry1 + flare),
            ];
            for fin in &fins {
                append_polyline(toolpaths, fin, MoveKind::PrimeTower, tool, cur_pos);
            }
            let diag_braces = [
                Segment2D::new(Vec2::new(rx0 - flare * 0.7, ry0 - flare * 0.7), Vec2::new(rx0 + ew, ry0 + ew)),
                Segment2D::new(Vec2::new(rx1 + flare * 0.7, ry0 - flare * 0.7), Vec2::new(rx1 - ew, ry0 + ew)),
                Segment2D::new(Vec2::new(rx1 + flare * 0.7, ry1 + flare * 0.7), Vec2::new(rx1 - ew, ry1 - ew)),
                Segment2D::new(Vec2::new(rx0 - flare * 0.7, ry1 + flare * 0.7), Vec2::new(rx0 + ew, ry1 - ew)),
            ];
            append_segments_serpentine_with_connect(
                toolpaths,
                &diag_braces,
                MoveKind::PrimeTower,
                tool,
                cur_pos,
                0.0,
                &[],
                &[],
            );
        }
    }

    let p0 = 0.5 * ew;
    let outer = rect_polyline(rx0 + p0, ry0 + p0, rx1 - p0, ry1 - p0);
    append_polyline(toolpaths, &outer, MoveKind::PrimeTower, tool, cur_pos);

    let p1 = 1.5 * ew;
    let inner = rect_polyline(rx0 + p1, ry0 + p1, rx1 - p1, ry1 - p1);
    append_polyline(toolpaths, &inner, MoveKind::PrimeTower, tool, cur_pos);

    if dense || first_layer {
        let spacing = ew * 0.95;
        let angle = if (tool % 2 == 0) ^ first_layer { 0.0 } else { 90.0 };
        let fill_bounds = rect_polyline(rx0 + ew * 2.0, ry0 + ew * 2.0, rx1 - ew * 2.0, ry1 - ew * 2.0);
        let fill = Slicer::generate_rectilinear_infill(&[fill_bounds], spacing, angle);
        append_segments_serpentine_with_connect(
            toolpaths,
            &fill,
            MoveKind::PrimeTower,
            tool,
            cur_pos,
            0.0,
            &[],
            &[],
        );
    } else {
        let mid_x = 0.5 * (rx0 + rx1);
        let mid_y = 0.5 * (ry0 + ry1);
        let braces = [
            Segment2D::new(Vec2::new(rx0 + ew * 1.5, mid_y), Vec2::new(rx1 - ew * 1.5, mid_y)),
            Segment2D::new(Vec2::new(mid_x, ry0 + ew * 1.5), Vec2::new(mid_x, ry1 - ew * 1.5)),
            Segment2D::new(Vec2::new(rx0 + ew * 1.5, ry0 + ew * 1.5), Vec2::new(rx1 - ew * 1.5, ry1 - ew * 1.5)),
            Segment2D::new(Vec2::new(rx0 + ew * 1.5, ry1 - ew * 1.5), Vec2::new(rx1 - ew * 1.5, ry0 + ew * 1.5)),
        ];
        append_segments_serpentine_with_connect(
            toolpaths,
            &braces,
            MoveKind::PrimeTower,
            tool,
            cur_pos,
            0.0,
            &[],
            &[],
        );
    }
}

/// Deterministic SplitMix64 hash mapped to `[-1.0, 1.0]` for fuzzy skin offsets.
fn fuzzy_unit_noise(seed: u64, edge_idx: usize, step_idx: usize) -> f64 {
    let mut x = seed
        ^ (edge_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (step_idx as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    let unit = (x >> 11) as f64 / ((1u64 << 53) as f64);
    unit * 2.0 - 1.0
}

/// Closest fuzzy skin points, as a fraction of the extrusion width.
///
/// A bead smears out detail narrower than itself, so closer points add G-code and slow the
/// printer at every corner without adding texture. They also extrude less than one
/// `min_extrusion_step` each, which leaves moves without an `E` word.
const FUZZY_MIN_SPACING: f64 = 0.75;

/// Fuzzy skin points closer to a straight line than this fraction of the thickness are dropped.
const FUZZY_SIMPLIFY: f64 = 0.25;

/// Fuzzy skin for one layer.
struct FuzzySkin<'a> {
    thickness: f64,
    point_dist: f64,
    /// Which entries of `SliceLayer::perimeters` get the texture.
    walls: &'a [bool],
}

/// Subdivides an outer perimeter edge-by-edge and offsets intermediate samples along the edge normal,
/// then drops the points that barely change the path.
fn fuzz_outer_polyline(
    poly: &Polyline2D,
    thickness: f64,
    point_dist: f64,
    seed: u64,
) -> Polyline2D {
    if poly.points.len() < 2 || thickness <= 0.0 || point_dist <= 0.0 {
        return poly.clone();
    }
    let edge_count = if poly.closed {
        poly.points.len()
    } else {
        poly.points.len() - 1
    };
    let mut points = Vec::with_capacity(poly.points.len() * 2);
    for edge_idx in 0..edge_count {
        let p0 = poly.points[edge_idx];
        let p1 = poly.points[(edge_idx + 1) % poly.points.len()];
        points.push(p0);
        let dx = p1.x - p0.x;
        let dy = p1.y - p0.y;
        let len = dx.hypot(dy);
        if len <= 1.0e-6 {
            continue;
        }
        let nx = -dy / len;
        let ny = dx / len;
        let steps = (len / point_dist).ceil().max(1.0) as usize;
        for step in 1..steps {
            let u = step as f64 / steps as f64;
            let offset = fuzzy_unit_noise(seed, edge_idx, step) * thickness;
            points.push(Vec2::new(
                p0.x + dx * u + nx * offset,
                p0.y + dy * u + ny * offset,
            ));
        }
    }
    if !poly.closed {
        if let Some(&last) = poly.points.last() {
            points.push(last);
        }
    }
    let fuzzed = Polyline2D {
        points,
        closed: poly.closed,
    };
    Slicer::simplify_contour(&fuzzed, thickness * FUZZY_SIMPLIFY)
}

#[allow(clippy::too_many_arguments)]
fn append_model_layer_moves(
    layer: &mut SliceLayer,
    is_outer_perim: &[bool],
    solid_start: usize,
    infill_connect_max: f64,
    solid_connect_max: f64,
    depths: &[usize],
    model_tool: u8,
    fuzzy_skin: Option<&FuzzySkin>,
    cur_pos: &mut Option<Vec2>,
) {
    let reverse_dir = layer.index % 2 == 1;
    for poly in &layer.skirt {
        append_polyline_dir(&mut layer.toolpaths, poly, MoveKind::Skirt, model_tool, reverse_dir, cur_pos);
    }
    let inner_perims: Vec<&Polyline2D> = layer
        .perimeters
        .iter()
        .enumerate()
        .filter_map(|(idx, poly)| (!is_outer_perim.get(idx).copied().unwrap_or(false)).then_some(poly))
        .collect();

    let outer_perims_owned: Vec<Polyline2D> = layer
        .perimeters
        .iter()
        .enumerate()
        .filter_map(|(idx, poly)| {
            if !is_outer_perim.get(idx).copied().unwrap_or(true) {
                return None;
            }
            Some(match fuzzy_skin {
                Some(fuzzy) if fuzzy.walls.get(idx).copied().unwrap_or(false) => {
                    let seed = ((layer.index as u64) << 32) ^ (idx as u64).wrapping_add(1);
                    fuzz_outer_polyline(poly, fuzzy.thickness, fuzzy.point_dist, seed)
                }
                _ => poly.clone(),
            })
        })
        .collect();

    if outer_perims_owned.is_empty() {
        append_polylines_nearest(
            &mut layer.toolpaths,
            &inner_perims,
            MoveKind::Perimeter,
            model_tool,
            reverse_dir,
            cur_pos,
        );
    } else {
        // Group each inner perimeter with its containing outer island so an island finishes all walls before traveling.
        let outer_areas: Vec<f64> = outer_perims_owned
            .iter()
            .map(|op| op.signed_area().abs())
            .collect();
        let mut island_inners: Vec<Vec<&Polyline2D>> = vec![Vec::new(); outer_perims_owned.len()];
        for ip in inner_perims {
            let Some(&probe) = ip.points.first() else {
                continue;
            };
            let mut best_idx = None;
            let mut best_area = f64::INFINITY;
            for (oi, op) in outer_perims_owned.iter().enumerate() {
                if op.closed && point_in_contour(probe, op) && outer_areas[oi] < best_area {
                    best_area = outer_areas[oi];
                    best_idx = Some(oi);
                }
            }
            let target = best_idx.unwrap_or_else(|| {
                outer_perims_owned
                    .iter()
                    .enumerate()
                    .filter(|(_, op)| !op.points.is_empty())
                    .min_by(|(_, a), (_, b)| {
                        probe
                            .distance_to(a.points[0])
                            .total_cmp(&probe.distance_to(b.points[0]))
                    })
                    .map(|(oi, _)| oi)
                    .unwrap_or(0)
            });
            island_inners[target].push(ip);
        }

        let mut used = vec![false; outer_perims_owned.len()];
        for _ in 0..outer_perims_owned.len() {
            let chosen = if let Some(pos) = *cur_pos {
                let mut best_oi = None;
                let mut best_d = f64::INFINITY;
                for (oi, op) in outer_perims_owned.iter().enumerate() {
                    if used[oi] || op.points.is_empty() {
                        continue;
                    }
                    let d_outer = op
                        .points
                        .iter()
                        .map(|&p| pos.distance_to(p))
                        .fold(f64::INFINITY, f64::min);
                    let d_inner = island_inners[oi]
                        .iter()
                        .filter_map(|ip| ip.points.first())
                        .map(|&p| pos.distance_to(p))
                        .fold(f64::INFINITY, f64::min);
                    let d = d_outer.min(d_inner);
                    if d < best_d {
                        best_d = d;
                        best_oi = Some(oi);
                    }
                }
                best_oi
            } else if reverse_dir {
                used.iter().rposition(|&u| !u)
            } else {
                used.iter().position(|&u| !u)
            };
            let Some(oi) = chosen else {
                break;
            };
            used[oi] = true;
            append_polylines_nearest(
                &mut layer.toolpaths,
                &island_inners[oi],
                MoveKind::Perimeter,
                model_tool,
                reverse_dir,
                cur_pos,
            );
            append_polyline_dir(
                &mut layer.toolpaths,
                &outer_perims_owned[oi],
                MoveKind::OuterPerimeter,
                model_tool,
                reverse_dir,
                cur_pos,
            );
        }
    }

    let split = solid_start.min(layer.infill.len());
    append_segments_serpentine_with_connect(
        &mut layer.toolpaths,
        &layer.infill[..split],
        MoveKind::Infill,
        model_tool,
        cur_pos,
        infill_connect_max,
        &layer.contours,
        depths,
    );
    append_segments_serpentine_with_connect(
        &mut layer.toolpaths,
        &layer.infill[split..],
        MoveKind::SolidInfill,
        model_tool,
        cur_pos,
        solid_connect_max,
        &layer.contours,
        depths,
    );
}

#[allow(clippy::too_many_arguments)]
fn build_layer_toolpaths(
    layer: &mut SliceLayer,
    is_outer_perim: &[bool],
    solid_start: usize,
    infill_connect_max: f64,
    solid_connect_max: f64,
    depths: &[usize],
    model_tool: u8,
    support_tool: u8,
    start_tool: u8,
    prime_tower_rect: Option<(f64, f64, f64, f64)>,
    emit_tower_shell: bool,
    prime_and_wipe: bool,
    ew: f64,
    combing: bool,
    drool_level: f64,
    max_unwiped_travel: f64,
    use_wipe_wall: bool,
    fuzzy_skin: Option<&FuzzySkin>,
    perim_k0: &[Vec<Polyline2D>],
    inner_comb_loops: &[Polyline2D],
    prev_end_pos: Option<Vec2>,
) {
    let mut cur_pos: Option<Vec2> = prev_end_pos;
    let dual_in_layer = !layer.supports.is_empty() && support_tool != model_tool;

    if dual_in_layer {
        if start_tool == support_tool {
            append_support_segments_chained(
                &mut layer.toolpaths,
                &layer.supports,
                MoveKind::Support,
                support_tool,
                &mut cur_pos,
            );
            if let Some(rect) = prime_tower_rect {
                append_prime_tower(
                    &mut layer.toolpaths,
                    rect,
                    true,
                    layer.index,
                    ew,
                    model_tool,
                    &mut cur_pos,
                );
            }
            append_model_layer_moves(
                layer,
                is_outer_perim,
                solid_start,
                infill_connect_max,
                solid_connect_max,
                depths,
                model_tool,
                fuzzy_skin,
                &mut cur_pos,
            );
        } else {
            append_model_layer_moves(
                layer,
                is_outer_perim,
                solid_start,
                infill_connect_max,
                solid_connect_max,
                depths,
                model_tool,
                fuzzy_skin,
                &mut cur_pos,
            );
            if let Some(rect) = prime_tower_rect {
                append_prime_tower(
                    &mut layer.toolpaths,
                    rect,
                    true,
                    layer.index,
                    ew,
                    support_tool,
                    &mut cur_pos,
                );
            }
            append_support_segments_chained(
                &mut layer.toolpaths,
                &layer.supports,
                MoveKind::Support,
                support_tool,
                &mut cur_pos,
            );
        }
    } else {
        if let Some(rect) = prime_tower_rect {
            if start_tool != model_tool || (prime_and_wipe && emit_tower_shell) {
                append_prime_tower(
                    &mut layer.toolpaths,
                    rect,
                    start_tool != model_tool,
                    layer.index,
                    ew,
                    model_tool,
                    &mut cur_pos,
                );
            }
        }

        append_model_layer_moves(
            layer,
            is_outer_perim,
            solid_start,
            infill_connect_max,
            solid_connect_max,
            depths,
            model_tool,
            fuzzy_skin,
            &mut cur_pos,
        );
        append_support_segments_chained(
            &mut layer.toolpaths,
            &layer.supports,
            MoveKind::Support,
            support_tool,
            &mut cur_pos,
        );

        if let Some(rect) = prime_tower_rect {
            if start_tool == model_tool && !prime_and_wipe && emit_tower_shell {
                append_prime_tower(
                    &mut layer.toolpaths,
                    rect,
                    false,
                    layer.index,
                    ew,
                    model_tool,
                    &mut cur_pos,
                );
            }
        }
    }

    let wipe_wall = if use_wipe_wall {
        layer.skirt.last().cloned()
    } else {
        None
    };
    if combing || wipe_wall.is_some() {
        apply_combing_to_toolpaths(
            layer,
            depths,
            perim_k0,
            inner_comb_loops,
            ew,
            combing,
            drool_level,
            max_unwiped_travel,
            wipe_wall.as_ref(),
        );
    }
}

fn segment_stays_inside_layered_contours(
    a: Vec2,
    b: Vec2,
    contours: &[Polyline2D],
    depths: &[usize],
) -> bool {
    const SAMPLES: usize = 8;
    for i in 1..SAMPLES {
        let t = (i as f64) / (SAMPLES as f64);
        let p = Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        if !point_in_layered_contours(p, contours, depths) {
            return false;
        }
    }
    true
}

fn comb_travel_along_loop(
    start: Vec2,
    end: Vec2,
    lp: &Polyline2D,
    contours: &[Polyline2D],
    depths: &[usize],
    straight_dist: f64,
    max_detour_factor: f64,
) -> Option<Vec<Vec2>> {
    let n = lp.points.len();
    if n < 3 {
        return None;
    }
    let mut ia = 0usize;
    let mut ib = 0usize;
    let mut da_min = f64::INFINITY;
    let mut db_min = f64::INFINITY;
    for (idx, &p) in lp.points.iter().enumerate() {
        let da = start.distance_to(p);
        if da < da_min {
            da_min = da;
            ia = idx;
        }
        let db = end.distance_to(p);
        if db < db_min {
            db_min = db;
            ib = idx;
        }
    }
    if ia == ib {
        return None;
    }

    let mut fwd_pts = Vec::new();
    let mut fwd_len = da_min + db_min;
    let mut cur = ia;
    fwd_pts.push(lp.points[cur]);
    while cur != ib {
        let next = (cur + 1) % n;
        fwd_len += lp.points[cur].distance_to(lp.points[next]);
        cur = next;
        fwd_pts.push(lp.points[cur]);
    }

    let mut rev_pts = Vec::new();
    let mut rev_len = da_min + db_min;
    cur = ia;
    rev_pts.push(lp.points[cur]);
    while cur != ib {
        let next = (cur + n - 1) % n;
        rev_len += lp.points[cur].distance_to(lp.points[next]);
        cur = next;
        rev_pts.push(lp.points[cur]);
    }

    let (chosen_pts, chosen_len) = if fwd_len <= rev_len {
        (fwd_pts, fwd_len)
    } else {
        (rev_pts, rev_len)
    };
    if chosen_len > straight_dist * max_detour_factor {
        return None;
    }
    if !segment_stays_inside_layered_contours(start, chosen_pts[0], contours, depths)
        || !segment_stays_inside_layered_contours(
            *chosen_pts.last().unwrap(),
            end,
            contours,
            depths,
        )
    {
        return None;
    }
    Some(chosen_pts)
}

fn wipe_travel_along_wall(start: Vec2, end: Vec2, wall: &Polyline2D) -> Option<Vec<Vec2>> {
    let n = wall.points.len();
    if n < 3 {
        return None;
    }
    let mut ia = 0usize;
    let mut ib = 0usize;
    let mut da_min = f64::INFINITY;
    let mut db_min = f64::INFINITY;
    for (idx, &p) in wall.points.iter().enumerate() {
        let da = start.distance_to(p);
        if da < da_min {
            da_min = da;
            ia = idx;
        }
        let db = end.distance_to(p);
        if db < db_min {
            db_min = db;
            ib = idx;
        }
    }
    if ia == ib {
        let next = (ia + 1) % n;
        return Some(vec![wall.points[ia], wall.points[next], wall.points[ia]]);
    }

    let mut fwd_pts = Vec::new();
    let mut fwd_len = 0.0;
    let mut cur = ia;
    fwd_pts.push(wall.points[cur]);
    while cur != ib {
        let next = (cur + 1) % n;
        fwd_len += wall.points[cur].distance_to(wall.points[next]);
        cur = next;
        fwd_pts.push(wall.points[cur]);
    }

    let mut rev_pts = Vec::new();
    let mut rev_len = 0.0;
    cur = ia;
    rev_pts.push(wall.points[cur]);
    while cur != ib {
        let next = (cur + n - 1) % n;
        rev_len += wall.points[cur].distance_to(wall.points[next]);
        cur = next;
        rev_pts.push(wall.points[cur]);
    }

    Some(if fwd_len <= rev_len { fwd_pts } else { rev_pts })
}

/// Reroutes open-air `MoveKind::Travel` segments along interior perimeters (combing) or,
/// when a wipe wall is active and open-air travel exceeds `max_unwiped_travel`, around the wipe wall.
#[allow(clippy::too_many_arguments)]
fn apply_combing_to_toolpaths(
    layer: &mut SliceLayer,
    depths: &[usize],
    perim_k0: &[Vec<Polyline2D>],
    inner_comb_loops: &[Polyline2D],
    ew: f64,
    combing: bool,
    drool_level: f64,
    max_unwiped_travel: f64,
    wipe_wall: Option<&Polyline2D>,
) {
    if !combing && wipe_wall.is_none() {
        return;
    }
    let mut comb_loops: Vec<Polyline2D> = inner_comb_loops
        .iter()
        .filter(|lp| lp.closed && lp.points.len() >= 3)
        .map(|lp| Slicer::simplify_contour(lp, 0.08))
        .collect();
    comb_loops.extend(
        perim_k0
            .iter()
            .enumerate()
            .filter(|(i, _)| depths.get(*i).copied().unwrap_or(0) % 2 == 0)
            .flat_map(|(_, loops)| loops.iter())
            .filter(|lp| lp.closed && lp.points.len() >= 3)
            .map(|lp| Slicer::simplify_contour(lp, 0.08)),
    );

    let max_snap = (ew * 4.0).max(1.5);
    let min_comb_dist = max_unwiped_travel.min(1.5);
    let max_detour_factor = 4.0 + 4.0 * drool_level.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(layer.toolpaths.len());
    for tp in layer.toolpaths.drain(..) {
        if tp.kind != MoveKind::Travel {
            out.push(tp);
            continue;
        }
        let straight = tp.start.distance_to(tp.end);
        if straight < min_comb_dist
            || (!layer.contours.is_empty()
                && segment_stays_inside_layered_contours(tp.start, tp.end, &layer.contours, depths))
        {
            out.push(tp);
            continue;
        }

        let mut routed = None;
        if combing && !layer.contours.is_empty() {
            for lp in &comb_loops {
                let near_start = point_in_contour(tp.start, lp)
                    || lp.points.iter().any(|&p| tp.start.distance_to(p) <= max_snap);
                let near_end = point_in_contour(tp.end, lp)
                    || lp.points.iter().any(|&p| tp.end.distance_to(p) <= max_snap);
                if near_start && near_end {
                    if let Some(pts) = comb_travel_along_loop(
                        tp.start,
                        tp.end,
                        lp,
                        &layer.contours,
                        depths,
                        straight,
                        max_detour_factor,
                    ) {
                        routed = Some(pts);
                        break;
                    }
                }
            }
        }

        if routed.is_none() && straight >= max_unwiped_travel {
            if let Some(wall) = wipe_wall {
                // Skip wiping on the wall itself if we are already on the wall (e.g. skirt-to-skirt).
                let on_wall_start = wall.points.iter().any(|&p| tp.start.distance_to(p) <= max_snap);
                let on_wall_end = wall.points.iter().any(|&p| tp.end.distance_to(p) <= max_snap);
                if !(on_wall_start && on_wall_end) {
                    routed = wipe_travel_along_wall(tp.start, tp.end, wall);
                }
            }
        }

        if let Some(pts) = routed {
            let mut prev = tp.start;
            for pt in pts {
                if prev.distance_to(pt) > 1.0e-4 {
                    out.push(ToolpathSegment::new(prev, pt, MoveKind::Travel));
                    prev = pt;
                }
            }
            if prev.distance_to(tp.end) > 1.0e-4 {
                out.push(ToolpathSegment::new(prev, tp.end, MoveKind::Travel));
            }
        } else {
            out.push(tp);
        }
    }
    layer.toolpaths = out;
}

fn append_polyline(
    toolpaths: &mut Vec<ToolpathSegment>,
    poly: &Polyline2D,
    kind: MoveKind,
    tool: u8,
    cur_pos: &mut Option<Vec2>,
) {
    append_polyline_dir(toolpaths, poly, kind, tool, false, cur_pos);
}

fn append_polyline_dir(
    toolpaths: &mut Vec<ToolpathSegment>,
    poly: &Polyline2D,
    kind: MoveKind,
    tool: u8,
    reverse_dir: bool,
    cur_pos: &mut Option<Vec2>,
) {
    let n = poly.points.len();
    if n < 2 {
        return;
    }
    if poly.closed {
        let start_idx = match *cur_pos {
            Some(pos) => poly
                .points
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| pos.distance_to(**a).total_cmp(&pos.distance_to(**b)))
                .map(|(i, _)| i)
                .unwrap_or(0),
            None => 0,
        };
        let p0 = poly.points[start_idx];
        if let Some(pos) = *cur_pos {
            if pos.distance_to(p0) > 1.0e-4 {
                toolpaths.push(ToolpathSegment::new(pos, p0, MoveKind::Travel));
            }
        }
        let mut prev = p0;
        for step in 1..=n {
            let next_idx = if reverse_dir {
                (start_idx + n - (step % n)) % n
            } else {
                (start_idx + step) % n
            };
            let next = poly.points[next_idx];
            toolpaths.push(ToolpathSegment::new(prev, next, kind).with_tool(tool));
            prev = next;
        }
        *cur_pos = Some(p0);
        return;
    }

    let reverse = cur_pos.is_some_and(|pos| {
        pos.distance_to(*poly.points.last().unwrap()) < pos.distance_to(poly.points[0])
    });
    let p0 = if reverse {
        *poly.points.last().unwrap()
    } else {
        poly.points[0]
    };
    if let Some(pos) = *cur_pos {
        if pos.distance_to(p0) > 1.0e-4 {
            toolpaths.push(ToolpathSegment::new(pos, p0, MoveKind::Travel));
        }
    }
    if reverse {
        for i in (1..n).rev() {
            toolpaths.push(
                ToolpathSegment::new(poly.points[i], poly.points[i - 1], kind).with_tool(tool),
            );
        }
        *cur_pos = Some(poly.points[0]);
    } else {
        for w in poly.points.windows(2) {
            toolpaths.push(ToolpathSegment::new(w[0], w[1], kind).with_tool(tool));
        }
        *cur_pos = poly.points.last().copied();
    }
}

fn append_segments_serpentine(
    toolpaths: &mut Vec<ToolpathSegment>,
    segments: &[Segment2D],
    kind: MoveKind,
    tool: u8,
    cur_pos: &mut Option<Vec2>,
) {
    append_segments_serpentine_with_connect(
        toolpaths,
        segments,
        kind,
        tool,
        cur_pos,
        0.0,
        &[],
        &[],
    );
}

#[allow(clippy::too_many_arguments)]
fn append_segments_serpentine_with_connect(
    toolpaths: &mut Vec<ToolpathSegment>,
    segments: &[Segment2D],
    kind: MoveKind,
    tool: u8,
    cur_pos: &mut Option<Vec2>,
    connect_max: f64,
    solid_contours: &[Polyline2D],
    depths: &[usize],
) {
    if segments.is_empty() {
        return;
    }
    // Nearest-neighbor island chaining keeps each contiguous region together instead of
    // ping-ponging across open gaps on every scanline row.
    let mut used = vec![false; segments.len()];
    for step_idx in 0..segments.len() {
        let chosen = if let Some(pos) = *cur_pos {
            let mut best_idx = None;
            let mut best_dist = f64::INFINITY;
            let mut best_rev = false;
            for (i, &seg) in segments.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let da = pos.distance_to(seg.a);
                let db = pos.distance_to(seg.b);
                let (d, rev) = if db < da { (db, true) } else { (da, false) };
                if d < best_dist {
                    best_dist = d;
                    best_idx = Some(i);
                    best_rev = rev;
                }
            }
            best_idx.map(|i| (i, best_rev))
        } else {
            used.iter().position(|&u| !u).map(|i| (i, false))
        };

        let Some((idx, rev)) = chosen else {
            break;
        };
        used[idx] = true;
        let seg = segments[idx];
        let (start, end) = if rev { (seg.b, seg.a) } else { (seg.a, seg.b) };
        if let Some(pos) = *cur_pos {
            let dist = pos.distance_to(start);
            if dist > 1.0e-4 {
                let mid = Vec2::new((pos.x + start.x) * 0.5, (pos.y + start.y) * 0.5);
                if step_idx > 0
                    && connect_max > 0.0
                    && dist <= connect_max
                    && !solid_contours.is_empty()
                    && point_in_layered_contours(mid, solid_contours, depths)
                {
                    toolpaths.push(ToolpathSegment::new(pos, start, kind).with_tool(tool));
                } else {
                    toolpaths.push(ToolpathSegment::new(pos, start, MoveKind::Travel));
                }
            }
        }
        toolpaths.push(ToolpathSegment::new(start, end, kind).with_tool(tool));
        *cur_pos = Some(end);
    }
}

/// Groups contiguous support segments into open/closed chains and travels once per ring/chain.
///
/// Rotating each closed tree ring to the vertex nearest `cur_pos` keeps all 12 ring walls in one
/// continuous loop instead of flipping direction mid-ring and triggering mid-ring retractions.
fn append_support_segments_chained(
    toolpaths: &mut Vec<ToolpathSegment>,
    segments: &[Segment2D],
    kind: MoveKind,
    tool: u8,
    cur_pos: &mut Option<Vec2>,
) {
    if segments.is_empty() {
        return;
    }
    let mut chains: Vec<(Vec<Vec2>, bool)> = Vec::new();
    let mut pts: Vec<Vec2> = vec![segments[0].a, segments[0].b];

    for &seg in &segments[1..] {
        let tail = *pts.last().unwrap();
        if tail.distance_to(seg.a) <= 1.0e-4 {
            pts.push(seg.b);
        } else {
            let closed = pts.len() >= 3 && pts[0].distance_to(*pts.last().unwrap()) <= 1.0e-4;
            if closed {
                pts.pop();
            }
            chains.push((pts, closed));
            pts = vec![seg.a, seg.b];
        }
    }
    let closed = pts.len() >= 3 && pts[0].distance_to(*pts.last().unwrap()) <= 1.0e-4;
    if closed {
        pts.pop();
    }
    chains.push((pts, closed));

    let mut used = vec![false; chains.len()];
    for _ in 0..chains.len() {
        let ref_pt = cur_pos.unwrap_or_else(|| Vec2::new(0.0, 0.0));
        let mut best_chain = None;
        let mut best_dist = f64::INFINITY;
        let mut best_start = 0usize;
        let mut best_reverse = false;

        for (ci, (cpts, is_closed)) in chains.iter().enumerate() {
            if used[ci] || cpts.len() < 2 {
                continue;
            }
            if *is_closed {
                for (vi, &v) in cpts.iter().enumerate() {
                    let d = ref_pt.distance_to(v);
                    if d < best_dist {
                        best_dist = d;
                        best_chain = Some(ci);
                        best_start = vi;
                        best_reverse = false;
                    }
                }
            } else {
                let d0 = ref_pt.distance_to(cpts[0]);
                let d1 = ref_pt.distance_to(*cpts.last().unwrap());
                let (d, rev) = if d1 < d0 { (d1, true) } else { (d0, false) };
                if d < best_dist {
                    best_dist = d;
                    best_chain = Some(ci);
                    best_start = 0;
                    best_reverse = rev;
                }
            }
        }

        let Some(ci) = best_chain else {
            break;
        };
        used[ci] = true;
        let (ref cpts, is_closed) = chains[ci];
        if is_closed {
            let n = cpts.len();
            let start_pt = cpts[best_start];
            if let Some(pos) = *cur_pos {
                if pos.distance_to(start_pt) > 1.0e-4 {
                    toolpaths.push(ToolpathSegment::new(pos, start_pt, MoveKind::Travel));
                }
            }
            let mut prev = start_pt;
            for step in 1..=n {
                let next = cpts[(best_start + step) % n];
                toolpaths.push(ToolpathSegment::new(prev, next, kind).with_tool(tool));
                prev = next;
            }
            *cur_pos = Some(start_pt);
        } else if best_reverse {
            let start_pt = *cpts.last().unwrap();
            if let Some(pos) = *cur_pos {
                if pos.distance_to(start_pt) > 1.0e-4 {
                    toolpaths.push(ToolpathSegment::new(pos, start_pt, MoveKind::Travel));
                }
            }
            for w in cpts.windows(2).rev() {
                toolpaths.push(ToolpathSegment::new(w[1], w[0], kind).with_tool(tool));
            }
            *cur_pos = Some(cpts[0]);
        } else {
            let start_pt = cpts[0];
            if let Some(pos) = *cur_pos {
                if pos.distance_to(start_pt) > 1.0e-4 {
                    toolpaths.push(ToolpathSegment::new(pos, start_pt, MoveKind::Travel));
                }
            }
            for w in cpts.windows(2) {
                toolpaths.push(ToolpathSegment::new(w[0], w[1], kind).with_tool(tool));
            }
            *cur_pos = cpts.last().copied();
        }
    }
}

//! Breakaway normal and tree support structure generation for overhanging mesh geometry.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use crate::geometry::{Mesh, Triangle, Vec2};
use crate::settings::{SliceSettings, SupportPlacement, SupportType};
use crate::slicer::{Polyline2D, Segment2D, Slicer};

/// Precomputed per-layer support toolpath segments (`Normal` breakaway zig-zag or `Tree` trunks).
///
/// ```
/// use gslicer_core::{Mesh, SliceSettings, SupportPlacement, SupportPlan, SupportType, Triangle, Vec3};
///
/// // Create a floating horizontal overhang plate from z=6..8 above z=0, plus a lower deck on x=[0..4].
/// let mut mesh = Mesh::new("overhang");
/// let v00 = Vec3::new(0.0, 0.0, 6.0);
/// let v10 = Vec3::new(10.0, 0.0, 6.0);
/// let v11 = Vec3::new(10.0, 10.0, 6.0);
/// let v01 = Vec3::new(0.0, 10.0, 6.0);
/// // Downward-facing triangles (normal -Z)
/// mesh.add_triangle(Triangle::new(v00, v11, v10));
/// mesh.add_triangle(Triangle::new(v00, v01, v11));
/// // Side cap at z=8 so bounds are 6..8
/// mesh.add_triangle(Triangle::new(
///     Vec3::new(0.0, 0.0, 8.0),
///     Vec3::new(10.0, 0.0, 8.0),
///     Vec3::new(10.0, 10.0, 8.0),
/// ));
/// // Lower upward deck covering only x=[0..4] at z=2, leaving x=[4..10] open to the build plate.
/// mesh.add_triangle(Triangle::new(
///     Vec3::new(0.0, 0.0, 2.0),
///     Vec3::new(4.0, 0.0, 2.0),
///     Vec3::new(4.0, 10.0, 2.0),
/// ));
/// mesh.add_triangle(Triangle::new(
///     Vec3::new(0.0, 0.0, 2.0),
///     Vec3::new(4.0, 10.0, 2.0),
///     Vec3::new(0.0, 10.0, 2.0),
/// ));
/// // Ground contact point at z=0
/// mesh.add_triangle(Triangle::new(
///     Vec3::new(0.0, 0.0, 0.0),
///     Vec3::new(1.0, 0.0, 0.0),
///     Vec3::new(0.0, 1.0, 0.0),
/// ));
///
/// let slice_zs: Vec<f64> = (0..30).map(|i| 0.1 + i as f64 * 0.2).collect();
/// let print_zs: Vec<f64> = (0..30).map(|i| 0.2 + i as f64 * 0.2).collect();
/// let heights = vec![0.2; 30];
///
/// let mut settings = SliceSettings::default();
/// settings.support_type = SupportType::Tree;
/// let plan = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
/// assert!(!plan.layer_segments(0, &[], 0.55).is_empty());
/// assert!(plan.layer_segments(29, &[], 0.55).is_empty());
///
/// // With BuildPlateOnly, normal supports above x=[0..4] are dropped while open x=[4..10] remain.
/// settings.support_type = SupportType::Normal;
/// settings.support_placement = SupportPlacement::BuildPlateOnly;
/// let plate_plan = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
/// let segs = plate_plan.layer_segments(15, &[], 0.55);
/// assert!(!segs.is_empty());
/// assert!(segs.iter().all(|s| s.a.x >= 4.0 || s.b.x >= 4.0));
///
/// // Overhang angle threshold filters sloped faces cleanly by surface angle.
/// let mut ramp = Mesh::new("ramp_45");
/// ramp.add_triangle(Triangle::new(
///     Vec3::new(0.0, 0.0, 4.0),
///     Vec3::new(0.0, 10.0, 4.0),
///     Vec3::new(10.0, 0.0, 14.0),
/// ));
/// ramp.add_triangle(Triangle::new(
///     Vec3::new(-2.0, 0.0, 0.0),
///     Vec3::new(-1.0, 0.0, 0.0),
///     Vec3::new(-2.0, 1.0, 0.0),
/// ));
/// let ramp_zs: Vec<f64> = (0..70).map(|i| 0.1 + i as f64 * 0.2).collect();
/// let ramp_pzs: Vec<f64> = (0..70).map(|i| 0.2 + i as f64 * 0.2).collect();
/// let ramp_hs = vec![0.2; 70];
/// let mut steep_cfg = SliceSettings::default();
/// steep_cfg.support_type = SupportType::Normal;
/// // Disable base stabilization here to isolate pure angle-threshold filtering.
/// steep_cfg.min_bed_contact_area = 0.0;
/// steep_cfg.support_overhang_angle = 30.0;
/// assert!(!SupportPlan::build(&ramp, &ramp_zs, &ramp_pzs, &ramp_hs, &steep_cfg)
///     .layer_segments(10, &[], 0.55)
///     .is_empty());
/// steep_cfg.support_overhang_angle = 60.0;
/// assert!(SupportPlan::build(&ramp, &ramp_zs, &ramp_pzs, &ramp_hs, &steep_cfg)
///     .layer_segments(10, &[], 0.55)
///     .is_empty());
/// ```
#[derive(Debug, Clone, Default)]
pub struct SupportPlan {
    per_layer: Vec<LayerSupportData>,
}

#[derive(Debug, Clone)]
enum LayerSupportData {
    Segments(Vec<Segment2D>),
    TreeRings(Vec<TreeRing>),
}

impl Default for LayerSupportData {
    fn default() -> Self {
        Self::Segments(Vec::new())
    }
}

#[derive(Debug, Clone)]
struct TreeRing {
    center: Vec2,
    segments: Vec<Segment2D>,
    is_brim: bool,
}

#[derive(Debug, Clone, Copy)]
struct OverhangPoint {
    x: f64,
    y: f64,
    z: f64,
    area_xy: f64,
    edge_len: f64,
    is_stabilizer: bool,
}

#[derive(Debug, Clone, Copy)]
struct NormalSpan {
    z_bottom: f64,
    z_top: f64,
}

#[derive(Debug, Clone, Copy)]
struct TreeBranch {
    id: usize,
    plate_only: bool,
    x: f64,
    y: f64,
    radius: f64,
    tip_layer: usize,
}

#[derive(Debug, Clone, Copy)]
struct TraceNode {
    branch_id: usize,
    x: f64,
    y: f64,
    trunk_radius: f64,
    depth_from_tip: f64,
}

/// Pre-sliced 2D cross-section obstacle with a bounding box for fast clearance and containment queries.
#[derive(Debug, Clone, Default)]
struct LayerObstacle {
    segs: Vec<Segment2D>,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

impl LayerObstacle {
    fn from_segments(segs: Vec<Segment2D>) -> Self {
        if segs.is_empty() {
            return Self {
                segs,
                min_x: f64::INFINITY,
                max_x: f64::NEG_INFINITY,
                min_y: f64::INFINITY,
                max_y: f64::NEG_INFINITY,
            };
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for seg in &segs {
            min_x = min_x.min(seg.a.x).min(seg.b.x);
            max_x = max_x.max(seg.a.x).max(seg.b.x);
            min_y = min_y.min(seg.a.y).min(seg.b.y);
            max_y = max_y.max(seg.a.y).max(seg.b.y);
        }
        Self {
            segs,
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }

    fn aabb_outside(&self, pt: Vec2, margin: f64) -> bool {
        self.segs.is_empty()
            || pt.x < self.min_x - margin
            || pt.x > self.max_x + margin
            || pt.y < self.min_y - margin
            || pt.y > self.max_y + margin
    }

    fn contains(&self, pt: Vec2) -> bool {
        !self.aabb_outside(pt, 0.0) && point_in_segments(pt, &self.segs)
    }

    fn closest_point(&self, pt: Vec2, max_dist: f64) -> Option<(Vec2, f64)> {
        if self.segs.is_empty() || (max_dist.is_finite() && self.aabb_outside(pt, max_dist)) {
            return None;
        }
        let mut best_dist = max_dist;
        let mut best_sq = if max_dist.is_finite() {
            max_dist * max_dist
        } else {
            f64::INFINITY
        };
        let mut best_pt: Option<Vec2> = None;

        for seg in &self.segs {
            if best_dist.is_finite() {
                let smin_x = seg.a.x.min(seg.b.x);
                let smax_x = seg.a.x.max(seg.b.x);
                if pt.x < smin_x - best_dist || pt.x > smax_x + best_dist {
                    continue;
                }
                let smin_y = seg.a.y.min(seg.b.y);
                let smax_y = seg.a.y.max(seg.b.y);
                if pt.y < smin_y - best_dist || pt.y > smax_y + best_dist {
                    continue;
                }
            }
            let (q, d_sq) = closest_point_on_segment(pt, seg.a, seg.b);
            if d_sq < best_sq {
                best_sq = d_sq;
                best_dist = d_sq.sqrt();
                best_pt = Some(q);
            }
        }
        best_pt.map(|q| (q, best_dist))
    }

    fn clearance_dist(&self, pt: Vec2, max_check: f64) -> f64 {
        if self.segs.is_empty() {
            return max_check;
        }
        if self.contains(pt) {
            return 0.0;
        }
        match self.closest_point(pt, max_check) {
            Some((_, d)) => d,
            None => max_check,
        }
    }
}

impl SupportPlan {
    /// Builds a support plan across all planned slice layers for the given mesh and settings.
    pub fn build(
        mesh: &Mesh,
        slice_zs: &[f64],
        print_zs: &[f64],
        layer_heights: &[f64],
        settings: &SliceSettings,
    ) -> Self {
        Self::build_internal(mesh, slice_zs, print_zs, layer_heights, None, settings)
    }

    /// Builds a support plan reusing pre-binned layer triangles from `SliceJob`.
    pub(crate) fn build_with_bins(
        mesh: &Mesh,
        slice_zs: &[f64],
        print_zs: &[f64],
        layer_heights: &[f64],
        bins: &[Vec<Triangle>],
        settings: &SliceSettings,
    ) -> Self {
        Self::build_internal(mesh, slice_zs, print_zs, layer_heights, Some(bins), settings)
    }

    fn build_internal(
        mesh: &Mesh,
        slice_zs: &[f64],
        print_zs: &[f64],
        layer_heights: &[f64],
        bins: Option<&[Vec<Triangle>]>,
        settings: &SliceSettings,
    ) -> Self {
        let layer_count = slice_zs.len().min(print_zs.len()).min(layer_heights.len());
        if settings.support_type == SupportType::None
            || layer_count == 0
            || mesh.triangle_count() == 0
        {
            return Self {
                per_layer: vec![LayerSupportData::default(); layer_count],
            };
        }

        let bounds = mesh.bounds();
        if !bounds.valid {
            return Self {
                per_layer: vec![LayerSupportData::default(); layer_count],
            };
        }

        let mut all_obstacles: Vec<LayerObstacle> = Vec::with_capacity(layer_count);
        for k in 0..layer_count {
            let segs = match bins {
                Some(b) if k < b.len() => slice_triangles_raw(&b[k], slice_zs[k]),
                _ => Slicer::slice_mesh_at_z(mesh, slice_zs[k]),
            };
            all_obstacles.push(LayerObstacle::from_segments(segs));
        }
        let layer0_segs = &all_obstacles[0].segs;

        let base_stabilize = if settings.min_bed_contact_area > 0.0 {
            let contours0: Vec<Polyline2D> = Slicer::stitch_contours(layer0_segs, 1.0e-4)
                .into_iter()
                .map(|c| Slicer::simplify_contour(&c, 0.025))
                .collect();
            let contact_area = Slicer::contours_net_area(&contours0);
            let shadow_area = crate::slicer::mesh_shadow_hull(mesh, &[])
                .map(|h| h.signed_area().abs())
                .unwrap_or(0.0);
            let target_contact = if shadow_area > 1.0e-6 {
                settings.min_bed_contact_area.min(shadow_area * 0.5)
            } else {
                settings.min_bed_contact_area
            };
            target_contact > 1.0e-6 && contact_area < target_contact
        } else {
            false
        };
        let stabilize_max_z =
            bounds.min.z + ((bounds.max.z - bounds.min.z) * 0.25).clamp(8.0, 16.0);
        let sample_step = (settings.support_max_span * 0.35).clamp(1.0, 2.0);
        let mut overhang_points = detect_overhang_points(
            mesh,
            bounds.min.z,
            settings,
            sample_step,
            base_stabilize,
            stabilize_max_z,
        );
        let edge_points = detect_overhanging_contour_edges(
            &all_obstacles,
            &print_zs[..layer_count],
            &layer_heights[..layer_count],
            bounds.min.z,
            settings,
        );
        overhang_points.extend(edge_points);

        if overhang_points.is_empty() {
            return Self {
                per_layer: vec![LayerSupportData::default(); layer_count],
            };
        }

        let per_layer = match settings.support_type {
            SupportType::None => vec![LayerSupportData::default(); layer_count],
            SupportType::Normal => build_normal_supports(
                mesh,
                bounds.min.z,
                &overhang_points,
                layer0_segs,
                &print_zs[..layer_count],
                settings,
            ),
            SupportType::Tree => build_tree_supports(
                mesh,
                &overhang_points,
                &all_obstacles,
                &print_zs[..layer_count],
                &layer_heights[..layer_count],
                settings,
            ),
        };

        Self { per_layer }
    }

    /// Returns true when raw un-trimmed support geometry was planned for `layer_idx`.
    pub(crate) fn has_raw_supports(&self, layer_idx: usize) -> bool {
        match self.per_layer.get(layer_idx) {
            Some(LayerSupportData::Segments(raw)) => !raw.is_empty(),
            Some(LayerSupportData::TreeRings(rings)) => {
                rings.iter().any(|r| !r.segments.is_empty())
            }
            None => false,
        }
    }

    /// Returns support segments for `layer_idx`, trimmed away from `model_contours` by `xy_clearance`.
    ///
    /// In `Tree` mode, any cylindrical trunk whose center lies inside the model or loses more than
    /// 25% of its segments to clearance checks is dropped as a whole ring to prevent stray partial
    /// arcs near curved hulls, and a base brim is emitted only when both trunk and brim are clear.
    ///
    /// ```
    /// use gslicer_core::{Mesh, Polyline2D, SliceSettings, SupportPlan, SupportType, Triangle, Vec2, Vec3};
    /// let mut mesh = Mesh::new("shelf");
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(0.0, 0.0, 6.0),
    ///     Vec3::new(8.0, 8.0, 6.0),
    ///     Vec3::new(8.0, 0.0, 6.0),
    /// ));
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(0.0, 0.0, 0.0),
    ///     Vec3::new(1.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 1.0, 0.0),
    /// ));
    /// let slice_zs = vec![0.1, 1.0, 2.0, 3.0, 4.0, 5.0];
    /// let print_zs = vec![0.2, 1.2, 2.2, 3.2, 4.2, 5.2];
    /// let heights = vec![0.2; 6];
    /// let mut settings = SliceSettings::default();
    /// settings.support_type = SupportType::Normal;
    /// let plan = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
    /// assert!(!plan.layer_segments(1, &[], 0.55).is_empty());
    ///
    /// // Covering the whole region with a model contour filters out colliding support segments.
    /// let mut wall = Polyline2D::new();
    /// wall.closed = true;
    /// wall.points = vec![
    ///     Vec2::new(-5.0, -5.0),
    ///     Vec2::new(15.0, -5.0),
    ///     Vec2::new(15.0, 15.0),
    ///     Vec2::new(-5.0, 15.0),
    /// ];
    /// assert!(plan.layer_segments(1, &[wall.clone()], 0.55).is_empty());
    ///
    /// // In Tree mode, partially overlapping rings drop cleanly instead of leaving partial arcs.
    /// settings.support_type = SupportType::Tree;
    /// let tree_plan = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
    /// assert!(tree_plan.layer_segments(0, &[wall], 0.55).is_empty());
    /// ```
    pub fn layer_segments(
        &self,
        layer_idx: usize,
        model_contours: &[Polyline2D],
        xy_clearance: f64,
    ) -> Vec<Segment2D> {
        let Some(data) = self.per_layer.get(layer_idx) else {
            return Vec::new();
        };
        let min_dist_sq = xy_clearance.max(0.0) * xy_clearance.max(0.0);
        match data {
            LayerSupportData::Segments(raw) => {
                if model_contours.is_empty() {
                    return raw.clone();
                }
                let mut out = Vec::with_capacity(raw.len());
                for &seg in raw {
                    push_trimmed_segment(&mut out, seg, model_contours, min_dist_sq);
                }
                out
            }
            LayerSupportData::TreeRings(rings) => {
                let mut out = Vec::new();
                let mut last_trunk_kept = false;
                for ring in rings {
                    if model_contours.is_empty() {
                        out.extend_from_slice(&ring.segments);
                        if !ring.is_brim {
                            last_trunk_kept = true;
                        }
                        continue;
                    }
                    if !ring.is_brim {
                        if point_in_contours(ring.center, model_contours) {
                            last_trunk_kept = false;
                            continue;
                        }
                        let kept: Vec<Segment2D> = ring
                            .segments
                            .iter()
                            .copied()
                            .filter(|&seg| segment_clears_contours(seg, model_contours, min_dist_sq))
                            .collect();
                        if !ring.segments.is_empty() && kept.len() * 4 >= ring.segments.len() * 3 {
                            out.extend_from_slice(&kept);
                            last_trunk_kept = true;
                        } else {
                            last_trunk_kept = false;
                        }
                    } else if last_trunk_kept {
                        let kept: Vec<Segment2D> = ring
                            .segments
                            .iter()
                            .copied()
                            .filter(|&seg| segment_clears_contours(seg, model_contours, min_dist_sq))
                            .collect();
                        if !ring.segments.is_empty() && kept.len() == ring.segments.len() {
                            out.extend_from_slice(&kept);
                        }
                    }
                }
                out
            }
        }
    }
}

fn point_clears_contours(pt: Vec2, model_contours: &[Polyline2D], min_dist_sq: f64) -> bool {
    if point_in_contours(pt, model_contours) {
        return false;
    }
    if min_dist_sq <= 0.0 {
        return true;
    }
    for contour in model_contours {
        if min_dist_sq_to_contour(pt, contour) < min_dist_sq {
            return false;
        }
    }
    true
}

fn push_trimmed_segment(
    out: &mut Vec<Segment2D>,
    seg: Segment2D,
    model_contours: &[Polyline2D],
    min_dist_sq: f64,
) {
    if segment_clears_contours(seg, model_contours, min_dist_sq) {
        out.push(seg);
        return;
    }
    let len = seg.length();
    if len <= 0.5 {
        return;
    }
    let steps = (len / 0.5).ceil().clamp(2.0, 200.0) as usize;
    let mut run_start: Option<Vec2> = None;
    let mut run_end = seg.a;
    for i in 0..=steps {
        let t = (i as f64) / (steps as f64);
        let pt = Vec2::new(
            seg.a.x + t * (seg.b.x - seg.a.x),
            seg.a.y + t * (seg.b.y - seg.a.y),
        );
        if point_clears_contours(pt, model_contours, min_dist_sq) {
            if run_start.is_none() {
                run_start = Some(pt);
            }
            run_end = pt;
        } else if let Some(s) = run_start.take() {
            if s.distance_to(run_end) >= 0.4 {
                out.push(Segment2D::new(s, run_end));
            }
        }
    }
    if let Some(s) = run_start {
        if s.distance_to(run_end) >= 0.4 {
            out.push(Segment2D::new(s, run_end));
        }
    }
}

fn segment_clears_contours(
    seg: Segment2D,
    model_contours: &[Polyline2D],
    min_dist_sq: f64,
) -> bool {
    let mid = Vec2::new((seg.a.x + seg.b.x) * 0.5, (seg.a.y + seg.b.y) * 0.5);
    if point_in_contours(mid, model_contours)
        || point_in_contours(seg.a, model_contours)
        || point_in_contours(seg.b, model_contours)
    {
        return false;
    }
    if min_dist_sq <= 0.0 {
        return true;
    }
    for contour in model_contours {
        if min_dist_sq_to_contour(mid, contour) < min_dist_sq
            || min_dist_sq_to_contour(seg.a, contour) < min_dist_sq
            || min_dist_sq_to_contour(seg.b, contour) < min_dist_sq
        {
            return false;
        }
    }
    true
}

fn support_min_overhang_z(z_min: f64, settings: &SliceSettings) -> f64 {
    match settings.support_type {
        SupportType::Tree => {
            z_min
                + settings.first_layer_height
                + settings.support_z_gap
                + 2.0 * settings.layer_height
        }
        SupportType::Normal | SupportType::None => {
            z_min + settings.first_layer_height + settings.support_z_gap + 0.05
        }
    }
}

fn detect_overhang_points(
    mesh: &Mesh,
    z_min: f64,
    settings: &SliceSettings,
    sample_step: f64,
    base_stabilize: bool,
    stabilize_max_z: f64,
) -> Vec<OverhangPoint> {
    let nz_thresh = -(settings.support_overhang_angle.to_radians().sin());
    let stab_nz_thresh = -(20.0_f64.to_radians().sin());
    let stab_min_z = z_min + settings.first_layer_height + settings.support_z_gap + 0.05;
    let min_overhang_z = support_min_overhang_z(z_min, settings);
    let mut points = Vec::new();

    for tri in &mesh.triangles {
        let mut n = tri.compute_normal();
        if n.length() <= 1.0e-9 {
            n = tri.normal.normalized();
        }
        if n.length() <= 1.0e-9 {
            continue;
        }
        let normal_overhang = n.z < nz_thresh;
        let stab_overhang = !normal_overhang && base_stabilize && n.z < stab_nz_thresh;
        if !normal_overhang && !stab_overhang {
            continue;
        }
        if stab_overhang && tri.v0.z.min(tri.v1.z).min(tri.v2.z) > stabilize_max_z {
            continue;
        }
        let tri_area_xy = 0.5
            * ((tri.v1.x - tri.v0.x) * (tri.v2.y - tri.v0.y)
                - (tri.v1.y - tri.v0.y) * (tri.v2.x - tri.v0.x))
                .abs();
        if tri_area_xy <= 1.0e-9 {
            continue;
        }

        let cz = (tri.v0.z + tri.v1.z + tri.v2.z) / 3.0;
        let z_ok = |z: f64| -> bool {
            if normal_overhang {
                z > min_overhang_z
            } else {
                z > stab_min_z && z <= stabilize_max_z
            }
        };

        // Sample along long overhanging triangle edges without double-counting XY area.
        if normal_overhang && tri_area_xy >= 0.05 {
            for (va, vb) in [(tri.v0, tri.v1), (tri.v1, tri.v2), (tri.v2, tri.v0)] {
                let edge_xy = (vb.x - va.x).hypot(vb.y - va.y);
                if edge_xy <= sample_step {
                    continue;
                }
                let steps = (edge_xy / sample_step).ceil().clamp(2.0, 200.0) as usize;
                let seg_step = edge_xy / (steps as f64);
                for s in 0..steps {
                    let t = (s as f64 + 0.5) / (steps as f64);
                    let px = va.x + t * (vb.x - va.x);
                    let py = va.y + t * (vb.y - va.y);
                    let pz = va.z + t * (vb.z - va.z);
                    if z_ok(pz) {
                        points.push(OverhangPoint {
                            x: px,
                            y: py,
                            z: pz,
                            area_xy: 0.0,
                            edge_len: seg_step,
                            is_stabilizer: false,
                        });
                    }
                }
            }
        }

        let min_x = tri.v0.x.min(tri.v1.x).min(tri.v2.x);
        let max_x = tri.v0.x.max(tri.v1.x).max(tri.v2.x);
        let min_y = tri.v0.y.min(tri.v1.y).min(tri.v2.y);
        let max_y = tri.v0.y.max(tri.v1.y).max(tri.v2.y);
        let gx0 = (min_x / sample_step).floor() as i64;
        let gx1 = (max_x / sample_step).ceil() as i64;
        let gy0 = (min_y / sample_step).floor() as i64;
        let gy1 = (max_y / sample_step).ceil() as i64;

        // Cap per-triangle samples in case a single huge degenerate triangle spans the bed.
        if (gx1 - gx0).saturating_mul(gy1 - gy0) > 10_000 {
            if z_ok(cz) {
                points.push(OverhangPoint {
                    x: (tri.v0.x + tri.v1.x + tri.v2.x) / 3.0,
                    y: (tri.v0.y + tri.v1.y + tri.v2.y) / 3.0,
                    z: cz,
                    area_xy: tri_area_xy,
                    edge_len: 0.0,
                    is_stabilizer: !normal_overhang,
                });
            }
            continue;
        }

        let mut hit_count = 0usize;
        let mut samples = Vec::new();
        for gx in gx0..=gx1 {
            let px = (gx as f64 + 0.5) * sample_step;
            for gy in gy0..=gy1 {
                let py = (gy as f64 + 0.5) * sample_step;
                if let Some(pz) = barycentric_z_in_tri_xy(tri, px, py) {
                    hit_count += 1;
                    if z_ok(pz) {
                        samples.push((px, py, pz));
                    }
                }
            }
        }

        if hit_count > 0 {
            let per_sample_area = tri_area_xy / (hit_count as f64);
            for (px, py, pz) in samples {
                points.push(OverhangPoint {
                    x: px,
                    y: py,
                    z: pz,
                    area_xy: per_sample_area,
                    edge_len: 0.0,
                    is_stabilizer: !normal_overhang,
                });
            }
        } else if z_ok(cz) {
            points.push(OverhangPoint {
                x: (tri.v0.x + tri.v1.x + tri.v2.x) / 3.0,
                y: (tri.v0.y + tri.v1.y + tri.v2.y) / 3.0,
                z: cz,
                area_xy: tri_area_xy,
                edge_len: 0.0,
                is_stabilizer: !normal_overhang,
            });
        }
    }

    points
}

/// Detects unsupported closed-contour perimeter edges overhanging past the previous layer.
///
/// Counts quantized endpoint degrees in O(M log M) to skip open non-manifold test sheets while
/// ensuring closed solid cantilevers and long overhanging edges get distance-spaced support points.
fn detect_overhanging_contour_edges(
    obstacles: &[LayerObstacle],
    print_zs: &[f64],
    layer_heights: &[f64],
    z_min: f64,
    settings: &SliceSettings,
) -> Vec<OverhangPoint> {
    let mut points = Vec::new();
    let min_overhang_z = support_min_overhang_z(z_min, settings);
    let tan_angle = settings.support_overhang_angle.to_radians().tan();
    let max_sub_step = (settings.support_max_span * 0.4).clamp(1.0, 2.0);
    let mut seen_grid: BTreeSet<(i64, i64, i64)> = BTreeSet::new();
    let quant_key = |p: Vec2| ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64);

    for k in 1..obstacles.len() {
        // The underside of layer k sits at the top of layer k-1, preventing tips from leaking above z_gap.
        let z_underside = print_zs[k - 1];
        if z_underside <= min_overhang_z || obstacles[k].segs.len() < 3 {
            continue;
        }
        let step_limit = (layer_heights[k] * tan_angle).max(settings.extrusion_width * 0.9);
        let prev = &obstacles[k - 1];

        let mut deg: BTreeMap<(i64, i64), u32> = BTreeMap::new();
        for seg in &obstacles[k].segs {
            *deg.entry(quant_key(seg.a)).or_insert(0) += 1;
            *deg.entry(quant_key(seg.b)).or_insert(0) += 1;
        }

        let gz = (z_underside / 1.0).round() as i64;
        let mut checked_cell: BTreeSet<(i64, i64)> = BTreeSet::new();

        for seg in &obstacles[k].segs {
            if deg.get(&quant_key(seg.a)).copied().unwrap_or(0) < 2
                || deg.get(&quant_key(seg.b)).copied().unwrap_or(0) < 2
            {
                continue;
            }
            let len = seg.a.distance_to(seg.b);
            if len <= 1.0e-4 {
                continue;
            }
            let subs = (len / max_sub_step).ceil().clamp(1.0, 128.0) as usize;
            let sub_len = len / (subs as f64);
            for s in 0..subs {
                let t = (s as f64 + 0.5) / (subs as f64);
                let m = Vec2::new(seg.a.x + t * (seg.b.x - seg.a.x), seg.a.y + t * (seg.b.y - seg.a.y));
                let cx = (m.x / 0.75).round() as i64;
                let cy = (m.y / 0.75).round() as i64;
                if !checked_cell.insert((cx, cy)) {
                    continue;
                }
                let gx = (m.x / 1.5).round() as i64;
                let gy = (m.y / 1.5).round() as i64;
                if seen_grid.contains(&(gx, gy, gz)) {
                    continue;
                }
                if !prev.contains(m) && prev.clearance_dist(m, step_limit + 0.5) > step_limit {
                    seen_grid.insert((gx, gy, gz));
                    points.push(OverhangPoint {
                        x: m.x,
                        y: m.y,
                        z: z_underside,
                        area_xy: 0.0,
                        edge_len: sub_len,
                        is_stabilizer: false,
                    });
                }
            }
        }
    }

    points
}

fn find_lower_surface_z(mesh: &Mesh, x: f64, y: f64, z_overhang: f64) -> Option<f64> {
    let mut highest_below: Option<f64> = None;
    let max_z = z_overhang - 0.1;

    for tri in &mesh.triangles {
        let tri_min_z = tri.v0.z.min(tri.v1.z).min(tri.v2.z);
        if tri_min_z >= max_z {
            continue;
        }
        let min_x = tri.v0.x.min(tri.v1.x).min(tri.v2.x);
        let max_x = tri.v0.x.max(tri.v1.x).max(tri.v2.x);
        if x < min_x || x > max_x {
            continue;
        }
        let min_y = tri.v0.y.min(tri.v1.y).min(tri.v2.y);
        let max_y = tri.v0.y.max(tri.v1.y).max(tri.v2.y);
        if y < min_y || y > max_y {
            continue;
        }
        let mut n = tri.compute_normal();
        if n.length() <= 1.0e-9 {
            n = tri.normal.normalized();
        }
        if n.z <= 0.05 {
            continue;
        }
        if let Some(z_hit) = barycentric_z_in_tri_xy(tri, x, y) {
            if z_hit < max_z {
                highest_below = Some(match highest_below {
                    Some(prev) => prev.max(z_hit),
                    None => z_hit,
                });
            }
        }
    }
    highest_below
}

fn build_normal_supports(
    mesh: &Mesh,
    z_min: f64,
    overhang_points: &[OverhangPoint],
    layer0_segs: &[Segment2D],
    print_zs: &[f64],
    settings: &SliceSettings,
) -> Vec<LayerSupportData> {
    let spacing = settings
        .support_spacing()
        .min(settings.support_max_span * 0.6)
        .clamp(1.2, 8.0);
    let plate_only = settings.support_placement == SupportPlacement::BuildPlateOnly;
    let mut cells: BTreeMap<(i64, i64), (f64, f64, f64, f64)> = BTreeMap::new();

    for pt in overhang_points {
        let cx = (pt.x / spacing).floor() as i64;
        let cy = (pt.y / spacing).floor() as i64;
        let (dn, ds, de) = if pt.is_stabilizer {
            (0.0, pt.area_xy, 0.0)
        } else {
            (pt.area_xy, 0.0, pt.edge_len)
        };
        cells
            .entry((cx, cy))
            .and_modify(|(z, norm_a, stab_a, edge_l)| {
                *z = z.max(pt.z);
                *norm_a += dn;
                *stab_a += ds;
                *edge_l += de;
            })
            .or_insert((pt.z, dn, ds, de));
    }

    let min_cell_area = (settings.extrusion_width * 3.0).max(1.2);
    let min_cell_edge = (spacing * 0.9).max(1.5);
    let mut cell_spans: Vec<((i64, i64), NormalSpan)> = Vec::with_capacity(cells.len());
    let first_z = print_zs[0];
    for ((cx, cy), (z_overhang, normal_area, stab_area, edge_len)) in cells {
        let qualifies_normal = normal_area >= min_cell_area || edge_len >= min_cell_edge;
        let qualifies_stab = stab_area >= 0.8;
        if !qualifies_normal && !qualifies_stab {
            continue;
        }
        let z_top = z_overhang - settings.support_z_gap;
        if z_top < first_z {
            continue;
        }
        let px = (cx as f64 + 0.5) * spacing;
        let py = (cy as f64 + 0.5) * spacing;
        let lower = find_lower_surface_z(mesh, px, py, z_overhang);
        let must_reach_plate = plate_only || !qualifies_normal;
        if must_reach_plate
            && (lower.is_some()
                || (!layer0_segs.is_empty() && point_in_segments(Vec2::new(px, py), layer0_segs)))
        {
            continue;
        }
        let z_bottom = match lower {
            Some(z_lower) => (z_lower + settings.support_z_gap).max(z_min),
            None => z_min,
        };
        if z_bottom <= z_top + 1.0e-5 {
            cell_spans.push(((cx, cy), NormalSpan { z_bottom, z_top }));
        }
    }

    let mut per_layer = vec![LayerSupportData::Segments(Vec::new()); print_zs.len()];
    for (layer_idx, &pz) in print_zs.iter().enumerate() {
        let mut by_row: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for &((cx, cy), span) in &cell_spans {
            if span.z_bottom <= pz + 1.0e-6 && pz <= span.z_top + 1.0e-6 {
                by_row.entry(cy).or_default().push(cx);
            }
        }
        if by_row.is_empty() {
            continue;
        }

        let mut segs = Vec::new();
        let half_tick = 0.3 * spacing;
        // Alternate zig-zag orientation every few layers to keep breakaway columns stable yet sparse.
        let transpose = (layer_idx / 4) % 2 == 1;
        if transpose {
            let mut by_col: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
            for (cy, xs) in by_row {
                for cx in xs {
                    by_col.entry(cx).or_default().push(cy);
                }
            }
            for (cx, mut ys) in by_col {
                ys.sort_unstable();
                ys.dedup();
                let x = (cx as f64 + 0.5) * spacing;
                emit_contiguous_runs(&ys, |y0, y1| {
                    let ya = (y0 as f64 + 0.2) * spacing;
                    let yb = (y1 as f64 + 0.8) * spacing;
                    segs.push(Segment2D::new(Vec2::new(x, ya), Vec2::new(x, yb)));
                    if y0 == y1 {
                        let ym = (y0 as f64 + 0.5) * spacing;
                        segs.push(Segment2D::new(
                            Vec2::new(x - half_tick, ym),
                            Vec2::new(x + half_tick, ym),
                        ));
                    }
                });
            }
        } else {
            for (cy, mut xs) in by_row {
                xs.sort_unstable();
                xs.dedup();
                let y = (cy as f64 + 0.5) * spacing;
                emit_contiguous_runs(&xs, |x0, x1| {
                    let xa = (x0 as f64 + 0.2) * spacing;
                    let xb = (x1 as f64 + 0.8) * spacing;
                    segs.push(Segment2D::new(Vec2::new(xa, y), Vec2::new(xb, y)));
                    if x0 == x1 {
                        let xm = (x0 as f64 + 0.5) * spacing;
                        segs.push(Segment2D::new(
                            Vec2::new(xm, y - half_tick),
                            Vec2::new(xm, y + half_tick),
                        ));
                    }
                });
            }
        }
        per_layer[layer_idx] = LayerSupportData::Segments(segs);
    }
    per_layer
}

fn emit_contiguous_runs<F>(sorted_coords: &[i64], mut emit_run: F)
where
    F: FnMut(i64, i64),
{
    if sorted_coords.is_empty() {
        return;
    }
    let mut start = sorted_coords[0];
    let mut end = start;
    for &c in &sorted_coords[1..] {
        if c == end + 1 {
            end = c;
        } else {
            emit_run(start, end);
            start = c;
            end = c;
        }
    }
    emit_run(start, end);
}

const TREE_NECK_RADIUS: f64 = 0.85;
const TREE_TIP_RADIUS: f64 = 1.65;
const TREE_TIP_FLARE_MM: f64 = 1.4;
const TREE_BASE_FLARE_PLATE_MM: f64 = 3.6;
const TREE_BASE_MAX_PLATE_R: f64 = 7.0;
const TREE_BASE_FLARE_MODEL_MM: f64 = 2.0;
const TREE_BASE_MAX_MODEL_R: f64 = 3.5;
const TREE_TRUNK_MAX_R: f64 = 4.5;
const TREE_WALL_CLEARANCE: f64 = 0.65;
const TREE_AVOID_MARGIN: f64 = 0.90;

fn build_tree_supports(
    mesh: &Mesh,
    overhang_points: &[OverhangPoint],
    obstacles: &[LayerObstacle],
    print_zs: &[f64],
    layer_heights: &[f64],
    settings: &SliceSettings,
) -> Vec<LayerSupportData> {
    let layer_count = print_zs.len();
    let mut per_layer = vec![LayerSupportData::TreeRings(Vec::new()); layer_count];
    let normal_pts: Vec<OverhangPoint> = overhang_points
        .iter()
        .copied()
        .filter(|p| !p.is_stabilizer)
        .collect();
    let stab_pts: Vec<OverhangPoint> = overhang_points
        .iter()
        .copied()
        .filter(|p| p.is_stabilizer)
        .collect();

    let min_tip_area = (settings.extrusion_width * 4.5).max(1.8);
    let min_tip_edge = (settings.support_max_span * 0.55).max(2.0);
    let mut tips = place_tree_tips_by_span(
        &normal_pts,
        settings.support_max_span,
        2.0,
        min_tip_area,
        min_tip_edge,
        false,
    );
    let stab_tips: Vec<OverhangPoint> = place_tree_tips_by_span(
        &stab_pts,
        settings.support_max_span.max(4.5),
        2.0,
        0.8,
        f64::INFINITY,
        true,
    )
    .into_iter()
    .filter(|tip| find_lower_surface_z(mesh, tip.x, tip.y, tip.z).is_none())
    .collect();
    tips.extend(stab_tips);
    if tips.is_empty() {
        return per_layer;
    }

    let global_plate_only = settings.support_placement == SupportPlacement::BuildPlateOnly;
    let mut tips_by_layer: Vec<Vec<TreeBranch>> = vec![Vec::new(); layer_count];
    let mut max_top_layer = 0usize;
    let mut next_branch_id: usize = 0;
    let mut merged_into: Vec<Option<usize>> = Vec::new();

    for tip in tips {
        let z_tip = tip.z - settings.support_z_gap;
        let Some(top_idx) = print_zs.iter().rposition(|&pz| pz <= z_tip + 1.0e-6) else {
            continue;
        };
        let obs = &obstacles[top_idx];
        let Some((spawn_x, spawn_y)) = nudge_tip_clear(tip.x, tip.y, obs, TREE_NECK_RADIUS) else {
            continue;
        };
        max_top_layer = max_top_layer.max(top_idx);
        let id = next_branch_id;
        next_branch_id += 1;
        merged_into.push(None);
        tips_by_layer[top_idx].push(TreeBranch {
            id,
            plate_only: global_plate_only || tip.is_stabilizer,
            x: spawn_x,
            y: spawn_y,
            radius: TREE_NECK_RADIUS,
            tip_layer: top_idx,
        });
    }

    if max_top_layer == 0 && tips_by_layer[0].is_empty() {
        return per_layer;
    }

    let lean_tan = 43.0_f64.to_radians().tan();
    let mut active: Vec<TreeBranch> = Vec::new();
    let mut trace_layers: Vec<Vec<TraceNode>> = vec![Vec::new(); layer_count];
    let mut valid_roots: BTreeSet<usize> = BTreeSet::new();
    let mut branch_base_layer: BTreeMap<usize, usize> = BTreeMap::new();

    // Stage 1: route branches top-down with multi-layer lookahead avoidance and strict collision stop.
    for layer_idx in (0..=max_top_layer).rev() {
        if !tips_by_layer[layer_idx].is_empty() {
            active.extend(tips_by_layer[layer_idx].iter().copied());
        }
        if active.is_empty() {
            continue;
        }

        trace_layers[layer_idx] = active
            .iter()
            .map(|b| TraceNode {
                branch_id: b.id,
                x: b.x,
                y: b.y,
                trunk_radius: b.radius,
                depth_from_tip: (print_zs[b.tip_layer] - print_zs[layer_idx]).max(0.0),
            })
            .collect();

        if layer_idx == 0 {
            let obs0 = &obstacles[0];
            for b in &active {
                let clear = obs0.is_empty()
                    || (!obs0.contains(Vec2::new(b.x, b.y))
                        && obs0.clearance_dist(Vec2::new(b.x, b.y), b.radius + TREE_WALL_CLEARANCE)
                            >= b.radius + TREE_WALL_CLEARANCE);
                if clear {
                    valid_roots.insert(b.id);
                    branch_base_layer.insert(b.id, 0);
                }
            }
            break;
        }

        let next_layer = layer_idx - 1;
        let next_obs = &obstacles[next_layer];
        let max_shift = layer_heights[layer_idx] * lean_tan;
        let snapshot = active.clone();

        let mut survivors = Vec::with_capacity(active.len());
        for (i, mut branch) in active.into_iter().enumerate() {
            let avoid = compute_lookahead_avoidance(
                &branch,
                layer_idx,
                obstacles,
                print_zs,
                layer_heights,
                lean_tan,
            );

            // Attract toward nearest same-mode sibling only when clear of urgent lookahead obstacles.
            if avoid.as_ref().is_none_or(|a| a.urgency < 0.45) {
                if let Some((sx, sy)) =
                    obstacle_safe_sibling_step(&branch, i, &snapshot, next_obs, max_shift)
                {
                    branch.x = sx;
                    branch.y = sy;
                }
            }

            let mut applied_shift = 0.0;
            if let Some(steer) = avoid {
                if steer.urgency >= 0.40 || steer.immediate {
                    let step = steer.need.min(max_shift);
                    branch.x += steer.dir.x * step;
                    branch.y += steer.dir.y * step;
                    applied_shift = step;
                }
            }

            let rem_shift = (max_shift - applied_shift).max(0.0);
            if rem_shift > 1.0e-5 && !next_obs.is_empty() {
                nudge_away_from_obstacle(&mut branch, next_obs, rem_shift);
            }

            let depth_mm = (print_zs[branch.tip_layer] - print_zs[next_layer]).max(0.0);
            let target_r = (TREE_NECK_RADIUS + 0.025 * depth_mm).min(TREE_TRUNK_MAX_R);
            if next_obs.is_empty() {
                branch.radius = branch.radius.max(target_r).min(TREE_TRUNK_MAX_R);
            } else {
                let clear_r =
                    next_obs.clearance_dist(Vec2::new(branch.x, branch.y), target_r + TREE_WALL_CLEARANCE)
                        - TREE_WALL_CLEARANCE;
                branch.radius = branch.radius.max(target_r.min(clear_r)).min(TREE_TRUNK_MAX_R);
            }

            let next_pt = Vec2::new(branch.x, branch.y);
            let collides = !next_obs.is_empty()
                && (next_obs.contains(next_pt)
                    || next_obs.clearance_dist(next_pt, branch.radius + TREE_WALL_CLEARANCE)
                        < branch.radius + TREE_WALL_CLEARANCE);

            if !collides {
                survivors.push(branch);
            } else if !branch.plate_only {
                // Everywhere mode: stop cleanly above upward-facing model surface; never pass through.
                if let Some(hit_z) = find_branch_landing_z(mesh, branch.x, branch.y, branch.radius, print_zs[layer_idx] + 0.05) {
                    let gap = print_zs[layer_idx] - hit_z;
                    if gap >= -0.05 && gap <= settings.support_z_gap + layer_heights[layer_idx] * 2.5 + 0.6 {
                        valid_roots.insert(branch.id);
                        branch_base_layer.insert(branch.id, layer_idx);
                    }
                }
            }
        }

        active = survivors;
        merge_close_branches(&mut active, next_obs, &mut merged_into);
    }

    // Stage 2: emit flared cone tips, tapered trunks, and flared cone bases for valid continuous paths.
    let plate_base_tan = 38.0_f64.to_radians().tan();
    let model_base_tan = 35.0_f64.to_radians().tan();
    let ew = settings.extrusion_width;

    for layer_idx in 0..layer_count {
        if trace_layers[layer_idx].is_empty() {
            continue;
        }
        let obs = &obstacles[layer_idx];
        let mut rings = Vec::with_capacity(trace_layers[layer_idx].len() * 2);
        for node in &trace_layers[layer_idx] {
            let root = resolve_branch_root(node.branch_id, &merged_into);
            if !valid_roots.contains(&root) {
                continue;
            }
            let base_layer = branch_base_layer.get(&root).copied();
            let pt = Vec2::new(node.x, node.y);
            let avail_r = if obs.is_empty() {
                TREE_BASE_MAX_PLATE_R
            } else {
                (obs.clearance_dist(pt, TREE_BASE_MAX_PLATE_R + TREE_WALL_CLEARANCE)
                    - TREE_WALL_CLEARANCE)
                    .max(node.trunk_radius)
            };

            let tip_r = if node.depth_from_tip < TREE_TIP_FLARE_MM {
                let t = 1.0 - (node.depth_from_tip / TREE_TIP_FLARE_MM);
                TREE_NECK_RADIUS + t * (TREE_TIP_RADIUS - TREE_NECK_RADIUS)
            } else {
                0.0
            };

            let base_r = match base_layer {
                Some(0) => {
                    let h = (print_zs[layer_idx] - print_zs[0]).max(0.0);
                    if h < TREE_BASE_FLARE_PLATE_MM {
                        (node.trunk_radius + (TREE_BASE_FLARE_PLATE_MM - h) * plate_base_tan)
                            .min(TREE_BASE_MAX_PLATE_R)
                    } else {
                        0.0
                    }
                }
                Some(bl) if layer_idx >= bl => {
                    let h = (print_zs[layer_idx] - print_zs[bl]).max(0.0);
                    if h < TREE_BASE_FLARE_MODEL_MM {
                        (node.trunk_radius + (TREE_BASE_FLARE_MODEL_MM - h) * model_base_tan)
                            .min(TREE_BASE_MAX_MODEL_R)
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };

            let emit_r = node
                .trunk_radius
                .max(tip_r)
                .max(base_r)
                .min(avail_r)
                .max(node.trunk_radius);

            let mut trunk_segs = Vec::with_capacity(12);
            push_circle_ring(&mut trunk_segs, node.x, node.y, emit_r, 12);
            rings.push(TreeRing {
                center: pt,
                segments: trunk_segs,
                is_brim: false,
            });

            // Multi-ring interface pad at the flared cone tip.
            if node.depth_from_tip <= layer_heights[layer_idx] * 1.5 {
                let mut inner_r = emit_r - ew;
                for _ in 0..2 {
                    if inner_r < 0.40 {
                        break;
                    }
                    let mut pad_segs = Vec::with_capacity(12);
                    push_circle_ring(&mut pad_segs, node.x, node.y, inner_r, 12);
                    rings.push(TreeRing {
                        center: pt,
                        segments: pad_segs,
                        is_brim: true,
                    });
                    inner_r -= ew;
                }
            }

            // Concentric root foot rings + outer brim on the base contact layer.
            if Some(layer_idx) == base_layer {
                let inner_count = if layer_idx == 0 { 2 } else { 1 };
                let mut inner_r = emit_r - ew;
                for _ in 0..inner_count {
                    if inner_r < 0.45 {
                        break;
                    }
                    let mut foot_segs = Vec::with_capacity(12);
                    push_circle_ring(&mut foot_segs, node.x, node.y, inner_r, 12);
                    rings.push(TreeRing {
                        center: pt,
                        segments: foot_segs,
                        is_brim: true,
                    });
                    inner_r -= ew;
                }
                let brim_r = emit_r + ew;
                if brim_r <= avail_r + 1.0e-6 {
                    let mut brim_segs = Vec::with_capacity(12);
                    push_circle_ring(&mut brim_segs, node.x, node.y, brim_r, 12);
                    rings.push(TreeRing {
                        center: pt,
                        segments: brim_segs,
                        is_brim: true,
                    });
                }
            }
        }
        per_layer[layer_idx] = LayerSupportData::TreeRings(rings);
    }

    per_layer
}

struct AvoidSteer {
    urgency: f64,
    need: f64,
    dir: Vec2,
    immediate: bool,
}

fn nudge_tip_clear(x: f64, y: f64, obs: &LayerObstacle, radius: f64) -> Option<(f64, f64)> {
    let req = radius + TREE_WALL_CLEARANCE;
    let mut pt = Vec2::new(x, y);
    if obs.is_empty() || (!obs.contains(pt) && obs.clearance_dist(pt, req) >= req) {
        return Some((pt.x, pt.y));
    }
    let mut moved = 0.0;
    for _ in 0..3 {
        let inside = obs.contains(pt);
        let search = if inside { f64::INFINITY } else { req };
        let Some((q, d)) = obs.closest_point(pt, search) else {
            break;
        };
        let dir = if inside { q.sub(pt) } else { pt.sub(q) };
        let len = dir.length();
        if len <= 1.0e-9 {
            break;
        }
        let step = if inside {
            (d + req).min(1.6 - moved)
        } else {
            (req - d + 0.05).min(1.6 - moved)
        };
        if step <= 1.0e-5 {
            break;
        }
        pt.x += (dir.x / len) * step;
        pt.y += (dir.y / len) * step;
        moved += step;
        if !obs.contains(pt) && obs.clearance_dist(pt, req) >= req {
            return Some((pt.x, pt.y));
        }
        if moved >= 1.6 - 1.0e-5 {
            break;
        }
    }
    if !obs.contains(pt) && obs.clearance_dist(pt, req) >= req {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

fn compute_lookahead_avoidance(
    branch: &TreeBranch,
    layer_idx: usize,
    obstacles: &[LayerObstacle],
    print_zs: &[f64],
    layer_heights: &[f64],
    lean_tan: f64,
) -> Option<AvoidSteer> {
    let pt = Vec2::new(branch.x, branch.y);
    let mut best: Option<AvoidSteer> = None;
    let mut offset = 1usize;

    while offset <= layer_idx {
        let k = layer_idx - offset;
        let dz = (print_zs[layer_idx] - print_zs[k]).max(layer_heights[layer_idx]);
        if dz > 18.0 {
            break;
        }
        let obs = &obstacles[k];
        if !obs.is_empty() {
            let est_r = (branch.radius + 0.025 * dz).min(TREE_TRUNK_MAX_R);
            let req_c = est_r + TREE_AVOID_MARGIN;
            if !obs.aabb_outside(pt, req_c) {
                let inside = obs.contains(pt);
                let boundary = if inside {
                    obs.closest_point(pt, f64::INFINITY)
                } else {
                    obs.closest_point(pt, req_c)
                };
                if let Some((q, d)) = boundary {
                    let need = if inside { d + req_c } else { (req_c - d).max(0.0) };
                    let raw_dir = if inside { q.sub(pt) } else { pt.sub(q) };
                    let raw_len = raw_dir.length();
                    let dir = if raw_len <= 1.0e-9 {
                        Vec2::new(1.0, 0.0)
                    } else {
                        raw_dir.scale(1.0 / raw_len)
                    };
                    let budget = (dz * lean_tan).max(1.0e-6);
                    let urgency = need / budget;
                    let immediate = offset == 1;
                    let consider = immediate
                        || (urgency >= 0.40 && (branch.plate_only || urgency <= 1.15));
                    if consider
                        && best
                            .as_ref()
                            .is_none_or(|prev| urgency > prev.urgency)
                    {
                        best = Some(AvoidSteer {
                            urgency,
                            need,
                            dir,
                            immediate,
                        });
                    }
                }
            }
        }
        let stride = if offset < 6 {
            1
        } else if offset < 30 {
            3
        } else {
            5
        };
        offset += stride;
    }

    best
}

fn obstacle_safe_sibling_step(
    branch: &TreeBranch,
    idx: usize,
    snapshot: &[TreeBranch],
    next_obs: &LayerObstacle,
    max_shift: f64,
) -> Option<(f64, f64)> {
    let mut best_dist = 16.0;
    let mut target: Option<(f64, f64)> = None;
    for (j, other) in snapshot.iter().enumerate() {
        if idx == j || other.plate_only != branch.plate_only {
            continue;
        }
        let d = (other.x - branch.x).hypot(other.y - branch.y);
        if d > 1.0e-6 && d < best_dist {
            best_dist = d;
            target = Some((other.x, other.y));
        }
    }
    let (tx, ty) = target?;
    let dx = tx - branch.x;
    let dy = ty - branch.y;
    let len = dx.hypot(dy);
    if len <= 1.0e-9 {
        return None;
    }
    let step = (0.60 * max_shift).min(len * 0.5);
    let cand = Vec2::new(branch.x + (dx / len) * step, branch.y + (dy / len) * step);
    let req = branch.radius + TREE_AVOID_MARGIN;
    if next_obs.is_empty() || (!next_obs.contains(cand) && next_obs.clearance_dist(cand, req) >= req) {
        Some((cand.x, cand.y))
    } else {
        None
    }
}

fn nudge_away_from_obstacle(branch: &mut TreeBranch, obs: &LayerObstacle, max_shift: f64) {
    let pt = Vec2::new(branch.x, branch.y);
    let inside = obs.contains(pt);
    let req = branch.radius + TREE_AVOID_MARGIN;
    let boundary = if inside {
        obs.closest_point(pt, f64::INFINITY)
    } else {
        obs.closest_point(pt, req)
    };
    let Some((q, d)) = boundary else {
        return;
    };
    let dir = if inside { q.sub(pt) } else { pt.sub(q) };
    let len = dir.length();
    let unit = if len <= 1.0e-9 {
        Vec2::new(1.0, 0.0)
    } else {
        dir.scale(1.0 / len)
    };
    let step = if inside {
        max_shift
    } else {
        (req - d).clamp(0.0, max_shift)
    };
    branch.x += unit.x * step;
    branch.y += unit.y * step;
}

fn find_branch_landing_z(mesh: &Mesh, x: f64, y: f64, radius: f64, z_above: f64) -> Option<f64> {
    let mut best = find_lower_surface_z(mesh, x, y, z_above);
    let probe = (radius * 0.6).max(0.4);
    for (dx, dy) in [(probe, 0.0), (-probe, 0.0), (0.0, probe), (0.0, -probe)] {
        if let Some(hz) = find_lower_surface_z(mesh, x + dx, y + dy, z_above) {
            best = Some(match best {
                Some(prev) => prev.max(hz),
                None => hz,
            });
        }
    }
    best
}

/// Bins overhanging samples into a `max_span` grid so long edges and wide ceilings get regular supports.
fn place_tree_tips_by_span(
    points: &[OverhangPoint],
    max_span: f64,
    z_band: f64,
    min_area: f64,
    min_edge_len: f64,
    is_stabilizer: bool,
) -> Vec<OverhangPoint> {
    let cell = max_span.clamp(2.5, 25.0);
    // (sum_wx, sum_wy, sum_wz, sum_w, sum_area, sum_edge)
    let mut bins: BTreeMap<(i64, i64, i64), (f64, f64, f64, f64, f64, f64)> = BTreeMap::new();

    for &pt in points {
        let w = pt.area_xy + pt.edge_len * 0.4;
        if w <= 0.0 {
            continue;
        }
        let cx = (pt.x / cell).floor() as i64;
        let cy = (pt.y / cell).floor() as i64;
        let cz = (pt.z / z_band).floor() as i64;
        bins.entry((cx, cy, cz))
            .and_modify(|entry| {
                entry.0 += pt.x * w;
                entry.1 += pt.y * w;
                entry.2 += pt.z * w;
                entry.3 += w;
                entry.4 += pt.area_xy;
                entry.5 += pt.edge_len;
            })
            .or_insert((
                pt.x * w,
                pt.y * w,
                pt.z * w,
                w,
                pt.area_xy,
                pt.edge_len,
            ));
    }

    let mut raw_tips: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
    for (_, (sx, sy, sz, sw, sum_area, sum_edge)) in bins {
        if sw <= 1.0e-12 || (sum_area < min_area && sum_edge < min_edge_len) {
            continue;
        }
        raw_tips.push((sx / sw, sy / sw, sz / sw, sw, sum_area));
    }

    // Merge only tips straddling a shared grid line very close together; preserve span spacing elsewhere.
    let min_sep = (cell * 0.50).clamp(2.0, 4.5);
    let min_sep_sq = min_sep * min_sep;
    let mut deduped: Vec<(f64, f64, f64, f64, f64)> = Vec::with_capacity(raw_tips.len());
    for (tx, ty, tz, tw, ta) in raw_tips {
        if let Some(existing) = deduped.iter_mut().find(|c| {
            let dx = tx - c.0;
            let dy = ty - c.1;
            dx * dx + dy * dy < min_sep_sq && (tz - c.2).abs() <= z_band
        }) {
            let nw = existing.3 + tw;
            existing.0 = (existing.0 * existing.3 + tx * tw) / nw;
            existing.1 = (existing.1 * existing.3 + ty * tw) / nw;
            existing.2 = (existing.2 * existing.3 + tz * tw) / nw;
            existing.3 = nw;
            existing.4 += ta;
        } else {
            deduped.push((tx, ty, tz, tw, ta));
        }
    }

    deduped
        .into_iter()
        .map(|(x, y, z, _, area_xy)| OverhangPoint {
            x,
            y,
            z,
            area_xy,
            edge_len: 0.0,
            is_stabilizer,
        })
        .collect()
}

fn merge_close_branches(
    branches: &mut Vec<TreeBranch>,
    next_obs: &LayerObstacle,
    merged_into: &mut [Option<usize>],
) {
    let mut i = 0;
    while i < branches.len() {
        let mut j = i + 1;
        while j < branches.len() {
            if branches[i].plate_only != branches[j].plate_only {
                j += 1;
                continue;
            }
            let dx = branches[j].x - branches[i].x;
            let dy = branches[j].y - branches[i].y;
            let dist = dx.hypot(dy);
            let threshold = (branches[i].radius + branches[j].radius) * 0.85;
            if dist <= threshold {
                let a1 = branches[i].radius * branches[i].radius;
                let a2 = branches[j].radius * branches[j].radius;
                let total_a = (a1 + a2).max(1.0e-6);
                let mx = (branches[i].x * a1 + branches[j].x * a2) / total_a;
                let my = (branches[i].y * a1 + branches[j].y * a2) / total_a;
                let mr = branches[i].radius.hypot(branches[j].radius).min(TREE_TRUNK_MAX_R);
                let mpt = Vec2::new(mx, my);
                let req = mr + TREE_WALL_CLEARANCE;
                let safe = next_obs.is_empty()
                    || (!next_obs.contains(mpt) && next_obs.clearance_dist(mpt, req) >= req);
                if safe {
                    branches[i].x = mx;
                    branches[i].y = my;
                    branches[i].radius = mr;
                    branches[i].tip_layer = branches[i].tip_layer.max(branches[j].tip_layer);
                    if let Some(slot) = merged_into.get_mut(branches[j].id) {
                        *slot = Some(branches[i].id);
                    }
                    branches.swap_remove(j);
                    continue;
                }
            }
            j += 1;
        }
        i += 1;
    }
}

fn resolve_branch_root(mut id: usize, merged_into: &[Option<usize>]) -> usize {
    for _ in 0..merged_into.len() {
        match merged_into.get(id).copied().flatten() {
            Some(parent) if parent != id => id = parent,
            _ => break,
        }
    }
    id
}

fn push_circle_ring(out: &mut Vec<Segment2D>, cx: f64, cy: f64, radius: f64, sides: usize) {
    if radius <= 0.05 || sides < 3 {
        return;
    }
    let mut prev = Vec2::new(cx + radius, cy);
    for i in 1..=sides {
        let angle = (i as f64) * (2.0 * PI / sides as f64);
        let next = Vec2::new(cx + radius * angle.cos(), cy + radius * angle.sin());
        out.push(Segment2D::new(prev, next));
        prev = next;
    }
}

fn slice_triangles_raw(triangles: &[Triangle], z: f64) -> Vec<Segment2D> {
    let mut segs = Vec::new();
    for tri in triangles {
        if let Some(seg) = Slicer::intersect_triangle_z(tri, z) {
            segs.push(seg);
        }
    }
    segs
}

fn barycentric_z_in_tri_xy(tri: &Triangle, x: f64, y: f64) -> Option<f64> {
    let x0 = tri.v0.x;
    let y0 = tri.v0.y;
    let x1 = tri.v1.x;
    let y1 = tri.v1.y;
    let x2 = tri.v2.x;
    let y2 = tri.v2.y;

    let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    if denom.abs() <= 1.0e-12 {
        return None;
    }
    let w0 = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / denom;
    let w1 = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / denom;
    let w2 = 1.0 - w0 - w1;
    let eps = -1.0e-6;
    if w0 >= eps && w1 >= eps && w2 >= eps {
        Some(w0 * tri.v0.z + w1 * tri.v1.z + w2 * tri.v2.z)
    } else {
        None
    }
}

fn point_in_segments(pt: Vec2, segs: &[Segment2D]) -> bool {
    let mut inside = false;
    for seg in segs {
        let p0 = seg.a;
        let p1 = seg.b;
        if (p0.y <= pt.y && p1.y > pt.y) || (p1.y <= pt.y && p0.y > pt.y) {
            let x_cross = p0.x + (pt.y - p0.y) * (p1.x - p0.x) / (p1.y - p0.y);
            if pt.x < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

pub(crate) fn point_in_contour(pt: Vec2, contour: &Polyline2D) -> bool {
    let n = contour.points.len();
    if !contour.closed || n < 3 {
        return false;
    }
    let mut inside = false;
    for i in 0..n {
        let p0 = contour.points[i];
        let p1 = contour.points[(i + 1) % n];
        if (p0.y <= pt.y && p1.y > pt.y) || (p1.y <= pt.y && p0.y > pt.y) {
            let x_cross = p0.x + (pt.y - p0.y) * (p1.x - p0.x) / (p1.y - p0.y);
            if pt.x < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

fn point_in_contours(pt: Vec2, contours: &[Polyline2D]) -> bool {
    let mut parity = false;
    for contour in contours {
        if point_in_contour(pt, contour) {
            parity = !parity;
        }
    }
    parity
}

fn min_dist_sq_to_contour(pt: Vec2, contour: &Polyline2D) -> f64 {
    let n = contour.points.len();
    if n < 2 {
        return f64::INFINITY;
    }
    let edge_count = if contour.closed { n } else { n - 1 };
    let mut best = f64::INFINITY;
    for i in 0..edge_count {
        let a = contour.points[i];
        let b = contour.points[(i + 1) % n];
        let (_, d_sq) = closest_point_on_segment(pt, a, b);
        if d_sq < best {
            best = d_sq;
        }
    }
    best
}

fn closest_point_on_segment(pt: Vec2, a: Vec2, b: Vec2) -> (Vec2, f64) {
    let ab = b.sub(a);
    let len_sq = ab.x * ab.x + ab.y * ab.y;
    if len_sq <= 1.0e-12 {
        let d_sq = (pt.x - a.x).powi(2) + (pt.y - a.y).powi(2);
        return (a, d_sq);
    }
    let t = (pt.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a.add(ab.scale(t));
    let d_sq = (pt.x - proj.x).powi(2) + (pt.y - proj.y).powi(2);
    (proj, d_sq)
}

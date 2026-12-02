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
    branch_id: usize,
    plate_only: bool,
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

        let step = match settings.support_type {
            SupportType::Normal => 2.5,
            SupportType::Tree => 3.0,
            SupportType::None => return Self::default(),
        };
        let layer0_segs = match bins {
            Some(b) if !b.is_empty() => slice_triangles_raw(&b[0], slice_zs[0]),
            _ => Slicer::slice_mesh_at_z(mesh, slice_zs[0]),
        };
        let base_stabilize = if settings.min_bed_contact_area > 0.0 {
            let contours0: Vec<Polyline2D> = Slicer::stitch_contours(&layer0_segs, 1.0e-4)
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
        let overhang_points = detect_overhang_points(
            mesh,
            bounds.min.z,
            settings,
            step,
            base_stabilize,
            stabilize_max_z,
        );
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
                &layer0_segs,
                &print_zs[..layer_count],
                settings,
            ),
            SupportType::Tree => build_tree_supports(
                mesh,
                &overhang_points,
                &layer0_segs,
                &slice_zs[..layer_count],
                &print_zs[..layer_count],
                &layer_heights[..layer_count],
                bins,
                settings,
            ),
        };

        Self { per_layer }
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
    let min_overhang_z = match settings.support_type {
        SupportType::Tree => {
            z_min
                + settings.first_layer_height
                + settings.support_z_gap
                + 2.0 * settings.layer_height
        }
        SupportType::Normal | SupportType::None => {
            z_min + settings.first_layer_height + settings.support_z_gap + 0.05
        }
    };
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
                    is_stabilizer: !normal_overhang,
                });
            }
        } else if z_ok(cz) {
            points.push(OverhangPoint {
                x: (tri.v0.x + tri.v1.x + tri.v2.x) / 3.0,
                y: (tri.v0.y + tri.v1.y + tri.v2.y) / 3.0,
                z: cz,
                area_xy: tri_area_xy,
                is_stabilizer: !normal_overhang,
            });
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
    let spacing = settings.support_spacing();
    let plate_only = settings.support_placement == SupportPlacement::BuildPlateOnly;
    let mut cells: BTreeMap<(i64, i64), (f64, f64, f64)> = BTreeMap::new();

    for pt in overhang_points {
        let cx = (pt.x / spacing).floor() as i64;
        let cy = (pt.y / spacing).floor() as i64;
        let (dn, ds) = if pt.is_stabilizer {
            (0.0, pt.area_xy)
        } else {
            (pt.area_xy, 0.0)
        };
        cells
            .entry((cx, cy))
            .and_modify(|(z, norm_a, stab_a)| {
                *z = z.max(pt.z);
                *norm_a += dn;
                *stab_a += ds;
            })
            .or_insert((pt.z, dn, ds));
    }

    let min_cell_area = (settings.extrusion_width * 3.0).max(1.2);
    let mut cell_spans: Vec<((i64, i64), NormalSpan)> = Vec::with_capacity(cells.len());
    let first_z = print_zs[0];
    for ((cx, cy), (z_overhang, normal_area, stab_area)) in cells {
        let qualifies_normal = normal_area >= min_cell_area;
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

fn build_tree_supports(
    mesh: &Mesh,
    overhang_points: &[OverhangPoint],
    layer0_segs: &[Segment2D],
    slice_zs: &[f64],
    print_zs: &[f64],
    layer_heights: &[f64],
    bins: Option<&[Vec<Triangle>]>,
    settings: &SliceSettings,
) -> Vec<LayerSupportData> {
    let layer_count = slice_zs.len();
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
    let mut tips = cluster_tree_tips(&normal_pts, 4.0, 2.0, min_tip_area, false);
    let stab_tips: Vec<OverhangPoint> = cluster_tree_tips(&stab_pts, 4.5, 2.0, 0.8, true)
        .into_iter()
        .filter(|tip| find_lower_surface_z(mesh, tip.x, tip.y, tip.z).is_none())
        .collect();
    tips.extend(stab_tips);
    if tips.is_empty() {
        return per_layer;
    }

    let global_plate_only = settings.support_placement == SupportPlacement::BuildPlateOnly;
    let mut tips_by_layer: Vec<Vec<TreeBranch>> = vec![Vec::new(); layer_count];
    let mut tip_slices: BTreeMap<usize, Vec<Segment2D>> = BTreeMap::new();
    let mut max_top_layer = 0usize;
    let mut next_branch_id: usize = 0;
    let mut merged_into: Vec<Option<usize>> = Vec::new();

    for tip in tips {
        let z_tip = tip.z - settings.support_z_gap;
        let Some(top_idx) = print_zs.iter().rposition(|&pz| pz <= z_tip + 1.0e-6) else {
            continue;
        };
        let slice_segs = tip_slices.entry(top_idx).or_insert_with(|| match bins {
            Some(b) => slice_triangles_raw(&b[top_idx], slice_zs[top_idx]),
            None => Slicer::slice_mesh_at_z(mesh, slice_zs[top_idx]),
        });
        if !slice_segs.is_empty() && point_in_segments(Vec2::new(tip.x, tip.y), slice_segs) {
            continue;
        }
        max_top_layer = max_top_layer.max(top_idx);
        let id = next_branch_id;
        next_branch_id += 1;
        merged_into.push(None);
        tips_by_layer[top_idx].push(TreeBranch {
            id,
            plate_only: global_plate_only || tip.is_stabilizer,
            x: tip.x,
            y: tip.y,
            radius: 0.65,
            tip_layer: top_idx,
        });
    }

    let lean_tan = 40.0_f64.to_radians().tan();
    let mut active: Vec<TreeBranch> = Vec::new();
    let mut valid_roots: BTreeSet<usize> = BTreeSet::new();

    for layer_idx in (0..=max_top_layer).rev() {
        if !tips_by_layer[layer_idx].is_empty() {
            active.extend(tips_by_layer[layer_idx].iter().copied());
        }
        if active.is_empty() {
            continue;
        }

        // Emit hollow cylindrical rings for all branches present at this layer.
        let mut rings = Vec::with_capacity(active.len() * if layer_idx == 0 { 2 } else { 1 });
        for branch in &active {
            let mut trunk_segs = Vec::with_capacity(12);
            push_circle_ring(&mut trunk_segs, branch.x, branch.y, branch.radius, 12);
            rings.push(TreeRing {
                branch_id: branch.id,
                plate_only: branch.plate_only,
                center: Vec2::new(branch.x, branch.y),
                segments: trunk_segs,
                is_brim: false,
            });
            if layer_idx == 0 {
                // Single-wall base brim touching the trunk wall (dropped in layer_segments if it collides).
                let mut brim_segs = Vec::with_capacity(12);
                push_circle_ring(
                    &mut brim_segs,
                    branch.x,
                    branch.y,
                    branch.radius + settings.extrusion_width,
                    12,
                );
                rings.push(TreeRing {
                    branch_id: branch.id,
                    plate_only: branch.plate_only,
                    center: Vec2::new(branch.x, branch.y),
                    segments: brim_segs,
                    is_brim: true,
                });
            }
        }
        per_layer[layer_idx] = LayerSupportData::TreeRings(rings);

        if layer_idx == 0 {
            for b in &active {
                if !b.plate_only {
                    continue;
                }
                let pt = Vec2::new(b.x, b.y);
                let clear = layer0_segs.is_empty()
                    || (!point_in_segments(pt, layer0_segs)
                        && min_dist_sq_to_segments(pt, layer0_segs) >= 0.55 * 0.55);
                if clear {
                    valid_roots.insert(b.id);
                }
            }
            break;
        }

        let max_shift = layer_heights[layer_idx] * lean_tan;
        let next_layer = layer_idx - 1;
        let next_slice_segs = if next_layer == 0 {
            layer0_segs.to_vec()
        } else {
            match bins {
                Some(b) => slice_triangles_raw(&b[next_layer], slice_zs[next_layer]),
                None => Slicer::slice_mesh_at_z(mesh, slice_zs[next_layer]),
            }
        };

        // Gentle attraction toward nearest sibling within 16mm.
        let snapshot = active.clone();
        for (i, branch) in active.iter_mut().enumerate() {
            let mut best_dist = 16.0;
            let mut target: Option<(f64, f64)> = None;
            for (j, other) in snapshot.iter().enumerate() {
                if i == j {
                    continue;
                }
                let d = ((other.x - branch.x).powi(2) + (other.y - branch.y).powi(2)).sqrt();
                if d > 1.0e-6 && d < best_dist {
                    best_dist = d;
                    target = Some((other.x, other.y));
                }
            }
            if let Some((tx, ty)) = target {
                let dx = tx - branch.x;
                let dy = ty - branch.y;
                let len = (dx * dx + dy * dy).sqrt();
                let step = (0.65 * max_shift).min(len * 0.5);
                if len > 1.0e-9 {
                    branch.x += dx / len * step;
                    branch.y += dy / len * step;
                }
            }

            // Gentle model avoidance at the next lower layer.
            if !next_slice_segs.is_empty() {
                nudge_away_from_segments(branch, &next_slice_segs, max_shift);
            }

            // Smooth downward trunk taper.
            let depth_mm = (print_zs[branch.tip_layer] - print_zs[next_layer]).max(0.0);
            let target_r = (0.65 + 0.03 * depth_mm).min(5.5);
            branch.radius = branch.radius.max(target_r).min(5.5);
        }

        if !next_slice_segs.is_empty() {
            active.retain(|b| {
                !b.plate_only || !point_in_segments(Vec2::new(b.x, b.y), &next_slice_segs)
            });
        }

        // Merge branches whose trunks touch.
        merge_close_branches(&mut active, &mut merged_into);
    }

    for layer_data in &mut per_layer {
        if let LayerSupportData::TreeRings(rings) = layer_data {
            rings.retain(|r| {
                !r.plate_only
                    || valid_roots.contains(&resolve_branch_root(r.branch_id, &merged_into))
            });
        }
    }

    per_layer
}

fn cluster_tree_tips(
    points: &[OverhangPoint],
    xy_radius: f64,
    z_tolerance: f64,
    min_area: f64,
    is_stabilizer: bool,
) -> Vec<OverhangPoint> {
    let mut clusters: Vec<(f64, f64, f64, f64)> = Vec::new();
    let xy_sq = xy_radius * xy_radius;

    for &pt in points {
        if pt.area_xy <= 0.0 {
            continue;
        }
        let mut matched = None;
        for (idx, c) in clusters.iter().enumerate() {
            let dx = pt.x - c.0;
            let dy = pt.y - c.1;
            if dx * dx + dy * dy <= xy_sq && (pt.z - c.2).abs() <= z_tolerance {
                matched = Some(idx);
                break;
            }
        }
        if let Some(idx) = matched {
            let c = &mut clusters[idx];
            let new_area = c.3 + pt.area_xy;
            if new_area > 1.0e-12 {
                c.0 = (c.0 * c.3 + pt.x * pt.area_xy) / new_area;
                c.1 = (c.1 * c.3 + pt.y * pt.area_xy) / new_area;
            }
            c.2 = c.2.max(pt.z);
            c.3 = new_area;
        } else {
            clusters.push((pt.x, pt.y, pt.z, pt.area_xy));
        }
    }

    clusters
        .into_iter()
        .filter(|c| c.3 >= min_area)
        .map(|(x, y, z, area_xy)| OverhangPoint {
            x,
            y,
            z,
            area_xy,
            is_stabilizer,
        })
        .collect()
}

fn merge_close_branches(branches: &mut Vec<TreeBranch>, merged_into: &mut [Option<usize>]) {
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
            let dist = (dx * dx + dy * dy).sqrt();
            let threshold = branches[i].radius + branches[j].radius + 0.3;
            if dist <= threshold {
                let a1 = branches[i].radius * branches[i].radius;
                let a2 = branches[j].radius * branches[j].radius;
                let total_a = (a1 + a2).max(1.0e-6);
                branches[i].x = (branches[i].x * a1 + branches[j].x * a2) / total_a;
                branches[i].y = (branches[i].y * a1 + branches[j].y * a2) / total_a;
                branches[i].radius = branches[i].radius.hypot(branches[j].radius).min(5.5);
                branches[i].tip_layer = branches[i].tip_layer.max(branches[j].tip_layer);
                if let Some(slot) = merged_into.get_mut(branches[j].id) {
                    *slot = Some(branches[i].id);
                }
                branches.swap_remove(j);
            } else {
                j += 1;
            }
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

fn min_dist_sq_to_segments(pt: Vec2, segs: &[Segment2D]) -> f64 {
    let mut best = f64::INFINITY;
    for seg in segs {
        let (_, d_sq) = closest_point_on_segment(pt, seg.a, seg.b);
        if d_sq < best {
            best = d_sq;
        }
    }
    best
}

fn nudge_away_from_segments(branch: &mut TreeBranch, segs: &[Segment2D], max_shift: f64) {
    let pt = Vec2::new(branch.x, branch.y);
    let inside = point_in_segments(pt, segs);
    let clearance = branch.radius + 0.8;

    let mut closest_dist_sq = f64::INFINITY;
    let mut closest_pt = pt;
    for seg in segs {
        let (q, d_sq) = closest_point_on_segment(pt, seg.a, seg.b);
        if d_sq < closest_dist_sq {
            closest_dist_sq = d_sq;
            closest_pt = q;
        }
    }

    if !inside && closest_dist_sq >= clearance * clearance {
        return;
    }

    // When inside the model, move toward the closest boundary edge to escape instead of deeper inside.
    let mut dir = if inside {
        closest_pt.sub(pt)
    } else {
        pt.sub(closest_pt)
    };
    if inside && dir.length() <= 1.0e-6 {
        dir = Vec2::new(1.0, 0.0);
    }
    let len = dir.length();
    if len > 1.0e-9 {
        let step = if inside {
            max_shift
        } else {
            (clearance - closest_dist_sq.sqrt()).min(max_shift).max(0.0)
        };
        branch.x += (dir.x / len) * step;
        branch.y += (dir.y / len) * step;
    }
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

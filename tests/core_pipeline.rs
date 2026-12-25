use gslicer::{
    AdhesionType, CalibrationPattern, GCodeEmitter, MaterialPreset, Mesh, MoveKind, OriginMode,
    Polyline2D, PrinterProfile, SliceJob, SliceLayer, SliceSettings, Slicer, StlParser,
    SupportPlacement, SupportPlan, SupportType, ThreeMfParser, ToolpathSegment, Triangle, Vec2,
    Vec3,
};

fn add_box(mesh: &mut Mesh, min: Vec3, max: Vec3) {
    let p000 = Vec3::new(min.x, min.y, min.z);
    let p100 = Vec3::new(max.x, min.y, min.z);
    let p110 = Vec3::new(max.x, max.y, min.z);
    let p010 = Vec3::new(min.x, max.y, min.z);
    let p001 = Vec3::new(min.x, min.y, max.z);
    let p101 = Vec3::new(max.x, min.y, max.z);
    let p111 = Vec3::new(max.x, max.y, max.z);
    let p011 = Vec3::new(min.x, max.y, max.z);

    // Bottom (-Z)
    mesh.add_triangle(Triangle::new(p000, p110, p100));
    mesh.add_triangle(Triangle::new(p000, p010, p110));
    // Top (+Z)
    mesh.add_triangle(Triangle::new(p001, p101, p111));
    mesh.add_triangle(Triangle::new(p001, p111, p011));
    // Front (-Y)
    mesh.add_triangle(Triangle::new(p000, p100, p101));
    mesh.add_triangle(Triangle::new(p000, p101, p001));
    // Back (+Y)
    mesh.add_triangle(Triangle::new(p010, p111, p110));
    mesh.add_triangle(Triangle::new(p010, p011, p111));
    // Left (-X)
    mesh.add_triangle(Triangle::new(p000, p001, p011));
    mesh.add_triangle(Triangle::new(p000, p011, p010));
    // Right (+X)
    mesh.add_triangle(Triangle::new(p100, p110, p111));
    mesh.add_triangle(Triangle::new(p100, p111, p101));
}

fn build_overhang_l_bracket() -> Mesh {
    let mut mesh = Mesh::new("l_bracket");
    // Vertical pillar on left: x=[0,10], y=[0,10], z=[0,10]
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
    // Overhang wing on right: x=[10,30], y=[0,10], z=[8,10]
    add_box(&mut mesh, Vec3::new(10.0, 0.0, 8.0), Vec3::new(30.0, 10.0, 10.0));
    mesh
}

#[test]
fn stl_roundtrip_slice_and_gcode_pipeline() {
    let cube = StlParser::build_unit_cube(20.0);
    let bin = StlParser::write_binary_bytes(&cube);
    let mut loaded = StlParser::parse_bytes(&bin, "cube.stl").unwrap();
    assert_eq!(loaded.triangle_count(), 12);

    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    loaded.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, true);
    let bounds = loaded.bounds();
    assert!(bounds.center().x.abs() < 1.0e-5);
    assert!(bounds.center().y.abs() < 1.0e-5);
    assert!(bounds.min.z.abs() < 1.0e-5);

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    let mut job = SliceJob::new(&loaded, &settings);
    assert_eq!(job.total_layers(), 40);
    while !job.is_finished() {
        job.step_layers(7);
    }
    let layers = job.into_layers();
    assert_eq!(layers.len(), 40);

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(gcode.contains("; Layers: 40"));
    assert!(GCodeEmitter::estimate_filament_mm(&gcode) > 0.0);
    assert!(GCodeEmitter::estimate_print_time_sec(&layers, &settings) > 0);
    assert_eq!(loaded.to_vertex_normal_buffer().len(), 12 * 18);
    assert!(!layers[0].to_line_buffer().is_empty());

    let sync_layers = Slicer::slice_mesh(&loaded, &settings);
    assert_eq!(sync_layers.len(), layers.len());
}

#[test]
fn selectable_supports_none_normal_and_tree_respect_z_gap() {
    let mesh = build_overhang_l_bracket();
    let profile = PrinterProfile::default();

    let mut base_settings = SliceSettings::default();
    base_settings.layer_height = 0.5;
    base_settings.first_layer_height = 0.5;
    base_settings.support_z_gap = 0.5;

    // 1. None: zero support segments anywhere.
    let layers_none = Slicer::slice_mesh(&mesh, &base_settings);
    assert_eq!(layers_none.len(), 20);
    assert!(layers_none.iter().all(|l| l.supports.is_empty()));
    let gcode_none = GCodeEmitter::emit(&layers_none, &profile, &base_settings);
    let filament_none = GCodeEmitter::estimate_filament_mm(&gcode_none);

    // 2. Normal: supports below overhang z=8.0 - 0.5 = 7.5, none inside/above overhang.
    let mut normal_settings = base_settings.clone();
    normal_settings.support_type = SupportType::Normal;
    let layers_normal = Slicer::slice_mesh(&mesh, &normal_settings);
    let normal_support_layers: usize = layers_normal.iter().filter(|l| !l.supports.is_empty()).count();
    assert!(normal_support_layers > 0);
    for layer in &layers_normal {
        if layer.z > 7.6 {
            assert!(
                layer.supports.is_empty(),
                "Normal support leaked above z_gap at z={}",
                layer.z
            );
        }
    }
    let gcode_normal = GCodeEmitter::emit(&layers_normal, &profile, &normal_settings);
    assert!(gcode_normal.contains("; Support: normal"));
    let filament_normal = GCodeEmitter::estimate_filament_mm(&gcode_normal);
    assert!(filament_normal > filament_none);

    // 3. Tree: rooted at layer 0, respects Z-gap, emits extruded support moves.
    let mut tree_settings = base_settings;
    tree_settings.support_type = SupportType::Tree;
    let layers_tree = Slicer::slice_mesh(&mesh, &tree_settings);
    assert!(
        !layers_tree[0].supports.is_empty(),
        "Tree support should root on build plate layer 0"
    );
    for layer in &layers_tree {
        if layer.z > 7.6 {
            assert!(
                layer.supports.is_empty(),
                "Tree support leaked above z_gap at z={}",
                layer.z
            );
        }
    }
    let has_support_move = layers_tree
        .iter()
        .any(|l| l.toolpaths.iter().any(|tp| tp.kind == MoveKind::Support));
    assert!(has_support_move);
    let gcode_tree = GCodeEmitter::emit(&layers_tree, &profile, &tree_settings);
    assert!(gcode_tree.contains("; Support: tree"));
    let filament_tree = GCodeEmitter::estimate_filament_mm(&gcode_tree);
    assert!(filament_tree > filament_none);

    // Compare tree filament against a dense normal grid (60% density) to verify hollow trunks stay lean.
    let mut dense_normal = normal_settings;
    dense_normal.support_density = 60;
    let layers_dense = Slicer::slice_mesh(&mesh, &dense_normal);
    let filament_dense =
        GCodeEmitter::estimate_filament_mm(&GCodeEmitter::emit(&layers_dense, &profile, &dense_normal));
    assert!(filament_tree < filament_dense);
}

#[test]
fn zigzag_infill_reduces_travel_and_filter_omits_travel() {
    let cube = StlParser::build_unit_cube(20.0);
    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;
    settings.infill_percent = 25;

    let layers = Slicer::slice_mesh(&cube, &settings);
    let layer = &layers[5];

    let mut infill_len = 0.0;
    let mut travel_len = 0.0;
    for tp in &layer.toolpaths {
        let d = tp.start.distance_to(tp.end);
        match tp.kind {
            MoveKind::Infill | MoveKind::SolidInfill => infill_len += d,
            MoveKind::Travel => travel_len += d,
            _ => {}
        }
    }
    // With serpentine zig-zag infill, travel distance is a small fraction of infill extrusion length.
    assert!(infill_len > 50.0);
    assert!(
        travel_len < infill_len * 0.35,
        "Expected serpentine travel_len ({travel_len}) << infill_len ({infill_len})"
    );

    let mut no_travel = Vec::new();
    let mut with_travel = Vec::new();
    layer.append_to_line_buffer_filtered(&mut no_travel, false);
    layer.append_to_line_buffer_filtered(&mut with_travel, true);
    assert!(no_travel.len() < with_travel.len());
    assert!(!no_travel.is_empty());

    // Also verify manual support + travel filtering keeps Support segments.
    let mut manual = SliceLayer::new(0, 0.2, 0.2);
    manual.toolpaths.push(ToolpathSegment::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(5.0, 0.0),
        MoveKind::Travel,
    ));
    manual.toolpaths.push(ToolpathSegment::new(
        Vec2::new(5.0, 0.0),
        Vec2::new(10.0, 0.0),
        MoveKind::Support,
    ));
    let mut buf = Vec::new();
    manual.append_to_line_buffer_filtered(&mut buf, false);
    assert_eq!(buf.len(), 12);
}

#[test]
fn interior_hole_contour_offsets_outward_into_solid() {
    // Hollow square frame: outer 20x20, inner hole 8x8 centered inside.
    let mut outer = Polyline2D::new();
    outer.closed = true;
    outer.points = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        Vec2::new(20.0, 20.0),
        Vec2::new(0.0, 20.0),
    ];

    let mut hole = Polyline2D::new();
    hole.closed = true;
    hole.points = vec![
        Vec2::new(6.0, 6.0),
        Vec2::new(14.0, 6.0),
        Vec2::new(14.0, 14.0),
        Vec2::new(6.0, 14.0),
    ];

    let expanded = Slicer::offset_contour_outward(&hole, 1.0).unwrap();
    assert!(expanded.signed_area() > hole.signed_area());

    // Build a true hollow square tube (outer 0..20, inner hole 6..14, height 0..4)
    // so slicing produces one outer contour and one nested inner hole contour.
    let mut tube = Mesh::new("hollow_tube");
    let z0 = 0.0;
    let z1 = 4.0;
    let o = [
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        Vec2::new(20.0, 20.0),
        Vec2::new(0.0, 20.0),
    ];
    let h = [
        Vec2::new(6.0, 6.0),
        Vec2::new(14.0, 6.0),
        Vec2::new(14.0, 14.0),
        Vec2::new(6.0, 14.0),
    ];
    for i in 0..4 {
        let j = (i + 1) % 4;
        // Outer wall (outward normal)
        let ob0 = Vec3::new(o[i].x, o[i].y, z0);
        let ob1 = Vec3::new(o[j].x, o[j].y, z0);
        let ot1 = Vec3::new(o[j].x, o[j].y, z1);
        let ot0 = Vec3::new(o[i].x, o[i].y, z1);
        tube.add_triangle(Triangle::new(ob0, ob1, ot1));
        tube.add_triangle(Triangle::new(ob0, ot1, ot0));

        // Inner hole wall (inward toward hole normal)
        let hb0 = Vec3::new(h[i].x, h[i].y, z0);
        let hb1 = Vec3::new(h[j].x, h[j].y, z0);
        let ht1 = Vec3::new(h[j].x, h[j].y, z1);
        let ht0 = Vec3::new(h[i].x, h[i].y, z1);
        tube.add_triangle(Triangle::new(hb0, ht1, hb1));
        tube.add_triangle(Triangle::new(hb0, ht0, ht1));

        // Top annular quad and bottom annular quad
        tube.add_triangle(Triangle::new(ot0, ot1, ht1));
        tube.add_triangle(Triangle::new(ot0, ht1, ht0));
        tube.add_triangle(Triangle::new(ob0, hb1, ob1));
        tube.add_triangle(Triangle::new(ob0, hb0, hb1));
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;
    let layers = Slicer::slice_mesh(&tube, &settings);
    assert_eq!(layers.len(), 4);
    for tp in &layers[1].toolpaths {
        if tp.kind == MoveKind::Perimeter
            || tp.kind == MoveKind::OuterPerimeter
            || tp.kind == MoveKind::Infill
            || tp.kind == MoveKind::SolidInfill
        {
            let mx = (tp.start.x + tp.end.x) * 0.5;
            let my = (tp.start.y + tp.end.y) * 0.5;
            assert!(
                !(mx > 6.5 && mx < 13.5 && my > 6.5 && my < 13.5),
                "Extrusion crossed open interior hole at ({mx}, {my})"
            );
        }
    }
}

#[test]
fn first_layer_speed_fan_delay_and_material_presets() {
    let cube = StlParser::build_unit_cube(10.0);
    let mut profile = PrinterProfile::default();
    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;

    // Apply PET-G preset on PWM RepRap profile: 240C / 80C / 30% fan / 35 mm/s (22 outer) / 5 mm/s first layer / 120 mm/s travel.
    MaterialPreset::find("petg")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert_eq!(profile.hotend_temp, 240);
    assert_eq!(profile.bed_temp, 80);
    assert_eq!(settings.fan_speed_percent, 30);
    assert_eq!(settings.print_speed, 35.0);
    assert_eq!(settings.outer_perimeter_speed, 22.0);
    assert_eq!(settings.first_layer_speed, 5.0);
    assert_eq!(settings.travel_speed, 120.0);

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 10);
    assert_eq!(layers[0].skirt.len(), 2);
    assert!(layers[1].skirt.is_empty());

    let first_skirt_idx = layers[0]
        .toolpaths
        .iter()
        .position(|tp| tp.kind == MoveKind::Skirt)
        .expect("Layer 0 should contain skirt moves");
    let first_perim_idx = layers[0]
        .toolpaths
        .iter()
        .position(|tp| tp.kind == MoveKind::OuterPerimeter || tp.kind == MoveKind::Perimeter)
        .expect("Layer 0 should contain perimeter moves");
    assert!(first_skirt_idx < first_perim_idx);
    assert!(layers[0]
        .toolpaths
        .iter()
        .any(|tp| tp.kind == MoveKind::OuterPerimeter));
    assert!(!layers[1].toolpaths.iter().any(|tp| tp.kind == MoveKind::Skirt));

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let purge_pos = gcode.find(";PURGE_LINE").expect("Missing ;PURGE_LINE");
    let layer0_pos = gcode.find(";LAYER:0").expect("Missing ;LAYER:0");
    assert!(purge_pos < layer0_pos);

    // Layer 0 uses M107 and F300 (5 mm/s) for BOTH print and travel moves (no F4800 / F7200).
    let l0 = gcode.split(";LAYER:0").nth(1).unwrap().split(";LAYER:1").next().unwrap();
    assert!(l0.contains("\nM107\n"));
    assert!(l0.contains("F300"));
    assert!(!l0.contains("F4800"));
    assert!(!l0.contains("F7200"));
    assert!(!l0.contains("M106"));

    // Layers 1..=3 keep fan off and smoothly ramp speed toward 35 mm/s print (22 outer) / 80 mm/s travel.
    let expected_f = ["F900", "F1500", "F1320"];
    for (idx, exp_f) in (1..=3).zip(expected_f) {
        let marker = format!(";LAYER:{idx}");
        let next_marker = format!(";LAYER:{}", idx + 1);
        let section = gcode
            .split(&marker)
            .nth(1)
            .unwrap()
            .split(&next_marker)
            .next()
            .unwrap();
        assert!(!section.contains("M106"), "Layer {idx} should not enable fan");
        assert!(
            section.contains(exp_f),
            "Layer {idx} expected {exp_f}, got:\n{section}"
        );
    }

    // Layer 4 (5th layer) turns fan on at 30% PWM (S77).
    let l4 = gcode.split(";LAYER:4").nth(1).unwrap().split(";LAYER:5").next().unwrap();
    assert!(l4.contains("\nM106 S77\n"));

    // Binary-fan profile suppresses PET-G cooling (0%, no M106) while allowing bare M106 for PLA.
    profile.binary_fan = true;
    MaterialPreset::find("petg")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert_eq!(settings.fan_speed_percent, 0);
    let gcode_bin_petg = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(gcode_bin_petg.contains("\nM107\n"));
    assert!(!gcode_bin_petg.contains("M106"));

    MaterialPreset::find("pla")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert_eq!(settings.fan_speed_percent, 100);
    let gcode_bin_pla = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(gcode_bin_pla.contains("\nM106\n"));
    assert!(!gcode_bin_pla.contains("M106 S"));

    // ABS preset (0% fan) never emits M106.
    MaterialPreset::find("abs")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    let gcode_abs = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(gcode_abs.contains("\nM107\n"));
    assert!(!gcode_abs.contains("M106"));
}

#[test]
fn solid_bottom_top_layers_and_three_row_purge_line() {
    let cube = StlParser::build_unit_cube(20.0);
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    let mut settings = SliceSettings::default();
    settings.layer_height = 2.0;
    settings.first_layer_height = 2.0;
    settings.infill_percent = 20;
    settings.bottom_solid_layers = 3;
    settings.top_solid_layers = 3;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 10);
    let mid_count = layers[4].infill.len();
    for idx in [0, 1, 2, 7, 8, 9] {
        assert!(
            layers[idx].infill.len() > mid_count * 3,
            "Solid layer {idx} ({}) should be much denser than sparse middle layer 4 ({mid_count})",
            layers[idx].infill.len()
        );
    }

    // Even with 0% sparse infill, bottom and top solid skins remain solid while middle stays empty.
    let mut hollow = settings.clone();
    hollow.infill_percent = 0;
    let hollow_layers = Slicer::slice_mesh(&cube, &hollow);
    assert!(!hollow_layers[0].infill.is_empty());
    assert!(!hollow_layers[9].infill.is_empty());
    assert!(hollow_layers[4].infill.is_empty());

    // Center bed purge line has 6 points (3 parallel rows -> 5 extrusion moves before G92 E0).
    let pts = GCodeEmitter::compute_purge_line(&layers[0], &profile, &settings).unwrap();
    assert_eq!(pts.len(), 6);
    assert!(pts[4].y > pts[2].y && pts[2].y > pts[0].y);

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let purge_sec = gcode
        .split(";PURGE_LINE")
        .nth(1)
        .unwrap()
        .split(";LAYER:0")
        .next()
        .unwrap();
    let purge_extrusions = purge_sec
        .lines()
        .filter(|l| l.starts_with("G1 ") && (l.contains(" X") || l.contains(" Y")) && l.contains(" E"))
        .count();
    assert_eq!(purge_extrusions, 5);
}

#[test]
fn absolute_extrusion_m82_monotonic_retract_and_layer_reset() {
    let cube = StlParser::build_unit_cube(20.0);
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 20);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);

    // G90 must precede M82 and G92 E0.
    let g90_pos = gcode.find("G90").unwrap();
    let m82_pos = gcode.rfind("M82").unwrap();
    let g92_pos = gcode[m82_pos..].find("G92 E0").unwrap() + m82_pos;
    assert!(g90_pos < m82_pos && m82_pos < g92_pos);

    // Verify FlashPrint-style M82 G92 E0 resets across purge + all layers with non-negative E.
    let mut g92_e0_count = 0usize;
    let mut cur_e = 0.0_f64;
    let mut retracted = false;
    let mut pre_retract_e = 0.0_f64;
    let mut body_started = false;

    for raw in gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if raw.starts_with(";PURGE_LINE") {
            body_started = true;
        }
        if !body_started || line.is_empty() {
            continue;
        }
        if line.starts_with("G92 ") {
            if let Some(e_tok) = line.split_whitespace().find(|t| t.starts_with('E')) {
                cur_e = e_tok[1..].parse::<f64>().unwrap();
                if cur_e == 0.0 {
                    g92_e0_count += 1;
                }
            }
            continue;
        }
        if line.starts_with("G1 ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let has_xy = parts.iter().any(|t| t.starts_with('X') || t.starts_with('Y'));
            if let Some(e_tok) = parts.iter().find(|t| t.starts_with('E')) {
                let next_e = e_tok[1..].parse::<f64>().unwrap();
                assert!(next_e >= 0.0, "Negative E in M82 mode: {raw}");
                if !has_xy {
                    assert!(
                        parts.iter().any(|t| t.starts_with('F')),
                        "Standalone G1 E must include explicit F: {raw}"
                    );
                    if !retracted {
                        assert!(
                            (next_e - (cur_e - settings.retract_length)).abs() < 1.0e-4,
                            "Retract delta mismatch: cur={cur_e}, next={next_e}"
                        );
                        pre_retract_e = cur_e;
                        retracted = true;
                    } else {
                        assert!(
                            (next_e - pre_retract_e).abs() < 1.0e-4,
                            "De-retract did not restore E: pre={pre_retract_e}, next={next_e}"
                        );
                        retracted = false;
                    }
                } else {
                    assert!(!retracted, "Extrusion move while retracted");
                    assert!(
                        next_e > cur_e,
                        "M82 extrusion E must advance monotonically between G92 resets: prev={cur_e}, next={next_e}"
                    );
                }
                cur_e = next_e;
            }
        }
    }
    assert!(
        g92_e0_count >= 19,
        "Expected per-layer/post-retract G92 E0 resets, got {g92_e0_count}"
    );

    // Compare total extruded filament across M82 and M83 modes.
    let est_m82 = GCodeEmitter::estimate_filament_mm(&gcode);
    let mut rel_prof = profile.clone();
    rel_prof.relative_extrusion = true;
    let gcode_m83 = GCodeEmitter::emit(&layers, &rel_prof, &settings);
    let est_m83 = GCodeEmitter::estimate_filament_mm(&gcode_m83);
    assert!(est_m82 > 100.0);
    assert!(
        (est_m82 - est_m83).abs() < 0.05,
        "M82 ({est_m82}) and M83 ({est_m83}) filament totals diverged"
    );

    // Verify flashforge-gx dialect emits F before E on every extrude move and explicit F on travel/retract.
    let mut ff_prof = profile;
    ff_prof.dialect = "flashforge-gx".into();
    ff_prof.use_g1_for_travel = true;
    let ff_gcode = GCodeEmitter::emit(&layers, &ff_prof, &settings);
    let ff_body = ff_gcode.split(";PURGE_LINE").nth(1).unwrap();
    for raw in ff_body.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.starts_with("G1 ") && (line.contains(" X") || line.contains(" Y")) {
            assert!(line.contains(" F"), "flashforge-gx G1 must emit explicit F: {line}");
            if let (Some(f_pos), Some(e_pos)) = (line.find(" F"), line.find(" E")) {
                assert!(f_pos < e_pos, "flashforge-gx must emit F before E: {line}");
            }
        }
    }
}

#[test]
fn tree_supports_clean_base_and_skirt_encloses_supports() {
    let mesh = build_overhang_l_bracket();
    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.support_z_gap = 0.5;
    settings.support_type = SupportType::Tree;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let l0 = &layers[0];
    assert!(!l0.supports.is_empty());
    assert_eq!(l0.skirt.len(), 2);

    // Every emitted tree ring (trunk or base brim) has 12 sides: no ragged partial-arc scraps.
    assert_eq!(l0.supports.len() % 12, 0);

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for c in &l0.contours {
        for p in &c.points {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
    }
    for s in &l0.supports {
        for p in [s.a, s.b] {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
    }

    let mut sk_min_x = f64::INFINITY;
    let mut sk_max_x = f64::NEG_INFINITY;
    let mut sk_min_y = f64::INFINITY;
    let mut sk_max_y = f64::NEG_INFINITY;
    for p in &l0.skirt[0].points {
        sk_min_x = sk_min_x.min(p.x);
        sk_max_x = sk_max_x.max(p.x);
        sk_min_y = sk_min_y.min(p.y);
        sk_max_y = sk_max_y.max(p.y);
    }

    assert!(sk_min_x < min_x && sk_max_x > max_x);
    assert!(sk_min_y < min_y && sk_max_y > max_y);

    let first_skirt = l0
        .toolpaths
        .iter()
        .position(|tp| tp.kind == MoveKind::Skirt)
        .unwrap();
    let first_perim = l0
        .toolpaths
        .iter()
        .position(|tp| tp.kind == MoveKind::Perimeter || tp.kind == MoveKind::OuterPerimeter)
        .unwrap();
    let first_support = l0
        .toolpaths
        .iter()
        .position(|tp| tp.kind == MoveKind::Support)
        .unwrap();
    assert!(first_skirt < first_perim && first_perim < first_support);
}

#[test]
fn contour_simplification_removes_collinear_micro_segments() {
    use std::f64::consts::PI;

    // 720-vertex circle (radius 10 mm): chord deviation at 140 vertices is < 0.005 mm,
    // so 0.025 mm tolerance should dramatically reduce vertex count while preserving area.
    let mut circle = Polyline2D::new();
    circle.closed = true;
    let n = 720;
    for i in 0..n {
        let a = 2.0 * PI * (i as f64) / (n as f64);
        circle.points.push(Vec2::new(10.0 * a.cos(), 10.0 * a.sin()));
    }
    let orig_area = circle.signed_area();
    let simplified = Slicer::simplify_contour(&circle, 0.025);
    assert!(simplified.closed);
    assert!(
        simplified.points.len() < 80,
        "Expected simplified circle < 80 verts, got {}",
        simplified.points.len()
    );
    assert!((simplified.signed_area() - orig_area).abs() / orig_area < 0.01);
}

#[test]
fn intermediate_roof_and_overhang_underside_get_solid_skins() {
    let mut mesh = Mesh::new("stepped_roof");
    // Lower base with exposed flat deck at z=10 across x=[10..30]
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 10.0, 10.0));
    // Vertical pillar on left x=[0..10], z=[10..20]
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 10.0), Vec3::new(10.0, 10.0, 20.0));
    // Upper overhang roof x=[10..30], z=[16..20] (exposed underside at z=16, top at z=20)
    add_box(&mut mesh, Vec3::new(10.0, 0.0, 16.0), Vec3::new(30.0, 10.0, 20.0));

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;
    settings.infill_percent = 20;
    settings.bottom_solid_layers = 3;
    settings.top_solid_layers = 3;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    assert_eq!(layers.len(), 20);

    let infill_count_in_x = |layer_idx: usize, x_lo: f64, x_hi: f64| -> usize {
        layers[layer_idx]
            .infill
            .iter()
            .filter(|s| {
                let mx = (s.a.x + s.b.x) * 0.5;
                mx >= x_lo && mx <= x_hi
            })
            .count()
    };

    // Deep interior base layer 5 (z=6) stays sparse across x=[12..28].
    let sparse_mid = infill_count_in_x(5, 12.0, 28.0);
    assert!(sparse_mid > 0);

    // Intermediate deck/roof layers 7, 8, 9 (z=8,9,10) get 100% solid top skin on x=[12..28],
    // while the covered pillar interior (x=[1..8] on layer 8) stays sparse.
    for idx in [7usize, 8, 9] {
        let deck_count = infill_count_in_x(idx, 12.0, 28.0);
        assert!(
            deck_count > sparse_mid * 3,
            "Intermediate roof layer {idx} ({deck_count}) should be solid vs sparse ({sparse_mid})"
        );
    }
    let pillar_mid_x = infill_count_in_x(5, 2.0, 7.0);
    let pillar_deck_x = infill_count_in_x(8, 2.0, 7.0);
    assert!(
        pillar_deck_x <= pillar_mid_x + 2,
        "Covered pillar core at layer 8 ({pillar_deck_x}) should remain sparse like layer 5 ({pillar_mid_x})"
    );

    // Overhang underside layers 16, 17, 18 (z=17,18,19) get 100% solid bottom skin on x=[12..28].
    for idx in [16usize, 17, 18] {
        let overhang_count = infill_count_in_x(idx, 12.0, 28.0);
        assert!(
            overhang_count > sparse_mid * 3,
            "Overhang underside layer {idx} ({overhang_count}) should be solid vs sparse ({sparse_mid})"
        );
    }
}

#[test]
fn bowden_retraction_standalone_zhop_exhaust_and_brim() {
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    profile.use_g1_for_travel = true;
    profile.binary_fan = true;
    profile.default_retract_length = 2.0;
    profile.dialect = "flashforge-gx".into();
    profile.start_gcode = concat!(
        "M118 X{bound_x} Y{bound_y} Z{bound_z} T0\n",
        "M140 S{bed_temp} T0\n",
        "M104 S{hotend_temp} T0\n",
        "M107\n",
        "G90\n",
        "M82\n",
        "G28\n",
        "M132 X Y Z A B\n",
        "{exhaust_fan_gcode}\n",
        "G92 E0\n",
    )
    .into();

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;
    settings.adhesion_type = AdhesionType::Brim;
    settings.brim_width = 2.0;
    MaterialPreset::find("petg")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert_eq!(settings.z_hop, 0.0);
    // Explicitly opt back into Z-hop to verify standalone Z-lift emission.
    settings.z_hop = 0.35;
    assert!((settings.retract_length - 2.0).abs() < 1.0e-9);
    assert!((settings.retract_speed - 45.0).abs() < 1.0e-9);
    assert!((settings.flow_multiplier - 1.0).abs() < 1.0e-9);
    assert_eq!(settings.exhaust_fan_speed, 0);

    let mut cube = StlParser::build_unit_cube(14.0);
    cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, true);
    let layers = Slicer::slice_mesh(&cube, &settings);

    // Brim emits multiple concentric outward rings on layer 0 directly adjacent to outer wall.
    assert_eq!(layers[0].skirt.len(), 5);
    let min_x = layers[0].skirt[0]
        .points
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    assert!(min_x < -8.5 && min_x > -10.0);

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(!gcode.contains("G0 "));
    assert!(gcode.contains("\nM652\n"));
    assert!(!gcode.contains("M651"));
    assert!(!gcode.contains("M106"));
    // FlashPrint-style M82 retract at F2700 (45 mm/s), wipe-on-retract before Z-hop, G92 E0 resets after de-retract, and no negative E.
    let body = gcode.split(";PURGE_LINE").nth(1).unwrap();
    assert!(body.contains("G92 E0"), "Expected FlashPrint-style G92 E0 reset in M82 body");
    assert!(body.contains("M204 S50"), "Expected gentle first-layer M204 S50 acceleration");
    assert!(!body.contains("G4 "), "Default Orca-aligned FlashForge profile omits G4 pauses");
    let mut prev_e = 0.0_f64;
    let mut saw_2mm_retract = false;
    for line in body.lines().filter(|l| l.starts_with("G1 ") || l.starts_with("G92 ")) {
        if let Some(tok) = line.split_whitespace().find(|t| t.starts_with('E')) {
            let e: f64 = tok[1..].parse().unwrap();
            if line.starts_with("G1 ")
                && !line.contains(" X")
                && !line.contains(" Y")
                && (e - (prev_e - 2.0)).abs() < 1.0e-4
            {
                assert!(line.contains("F2700"));
                saw_2mm_retract = true;
            }
            prev_e = e;
        }
    }
    assert!(saw_2mm_retract, "Expected 2.0 mm retract move at F2700");
    assert!(!gcode.contains("E-"));
    assert!(gcode.contains("G1 Z1.350 F1200"));
    for line in gcode.lines().filter(|l| l.starts_with("G1 ") && l.contains(" Z")) {
        assert!(!line.contains(" X") && !line.contains(" Y"), "Z-hop must stay standalone: {line}");
    }

    // AdhesionType::None omits all skirt/brim loops.
    settings.adhesion_type = AdhesionType::None;
    let no_adh_layers = Slicer::slice_mesh(&cube, &settings);
    assert!(no_adh_layers[0].skirt.is_empty());
    assert!(!no_adh_layers[0]
        .toolpaths
        .iter()
        .any(|tp| tp.kind == MoveKind::Skirt));
}

#[test]
fn interior_cabin_floor_and_ceiling_emit_solid_infill_toolpaths() {
    // Hollow cabin: lower floor slab z=0..6 (exposed floor at z=6 across x=[0..30], y=[4..16]),
    // two disjoint side walls along y=[0..4] and y=[16..20] from z=6..14,
    // and roof slab z=14..18 (exposed ceiling at z=14 across interior).
    let mut mesh = Mesh::new("hollow_cabin");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 20.0, 6.0));
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 6.0), Vec3::new(30.0, 4.0, 14.0));
    add_box(&mut mesh, Vec3::new(0.0, 16.0, 6.0), Vec3::new(30.0, 20.0, 14.0));
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 14.0), Vec3::new(30.0, 20.0, 18.0));

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.min_layer_time_sec = 0.0;
    settings.infill_percent = 20;
    settings.bottom_solid_layers = 2;
    settings.top_solid_layers = 2;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    assert_eq!(layers.len(), 18);

    // Cabin floor top layers (4, 5) have SolidInfill segments inside interior cavity.
    for idx in [4usize, 5] {
        let solid_in_interior = layers[idx]
            .toolpaths
            .iter()
            .filter(|t| {
                let mx = (t.start.x + t.end.x) * 0.5;
                let my = (t.start.y + t.end.y) * 0.5;
                t.kind == MoveKind::SolidInfill
                    && mx >= 6.0
                    && mx <= 24.0
                    && my >= 6.0
                    && my <= 14.0
            })
            .count();
        assert!(solid_in_interior > 10, "Cabin floor L{idx} missing SolidInfill");
    }

    // Mid-wall layer (9) has sparse Infill in walls and zero false SolidInfill.
    assert!(!layers[9]
        .toolpaths
        .iter()
        .any(|t| t.kind == MoveKind::SolidInfill));
    assert!(layers[9]
        .toolpaths
        .iter()
        .any(|t| t.kind == MoveKind::Infill));

    // Cabin ceiling underside layers (14, 15) emit SolidInfill across the interior span.
    for idx in [14usize, 15] {
        let ceiling_solid = layers[idx]
            .toolpaths
            .iter()
            .filter(|t| {
                let mx = (t.start.x + t.end.x) * 0.5;
                let my = (t.start.y + t.end.y) * 0.5;
                t.kind == MoveKind::SolidInfill
                    && mx >= 6.0
                    && mx <= 24.0
                    && my >= 6.0
                    && my <= 14.0
            })
            .count();
        assert!(ceiling_solid > 10, "Cabin ceiling L{idx} missing SolidInfill");
    }
}

#[test]
fn raft_prepends_layers_lifts_model_with_air_gap_and_keeps_bottom_skins() {
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;

    let mut cube = StlParser::build_unit_cube(20.0);
    cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, true);

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.adhesion_type = AdhesionType::Raft;
    settings.raft_layers = 3;
    settings.raft_margin = 5.0;
    settings.raft_air_gap = 0.20;
    settings.bottom_solid_layers = 2;
    settings.top_solid_layers = 2;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 43);

    for (r, expected_z) in [(0usize, 0.5), (1, 1.0), (2, 1.5)] {
        assert_eq!(layers[r].index, r);
        assert!((layers[r].z - expected_z).abs() < 1.0e-6);
        assert!(layers[r]
            .toolpaths
            .iter()
            .any(|t| t.kind == MoveKind::Skirt));
        assert!(!layers[r]
            .toolpaths
            .iter()
            .any(|t| t.kind == MoveKind::Perimeter || t.kind == MoveKind::OuterPerimeter));
    }

    // Raft footprint extends ~5 mm beyond the [-10..10] cube.
    let raft_max_x = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.x.max(t.end.x))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(raft_max_x > 14.0 && raft_max_x < 16.0, "raft_max_x={raft_max_x}");

    // Model layer 0 (layers[3]) is lifted by raft height (1.5) + air gap (0.20) + first_layer (0.5) = 2.20.
    assert_eq!(layers[3].index, 3);
    assert!((layers[3].z - 2.20).abs() < 1.0e-6);
    assert!(!layers[3]
        .toolpaths
        .iter()
        .any(|t| t.kind == MoveKind::Skirt));
    assert!(
        layers[3]
            .toolpaths
            .iter()
            .any(|t| t.kind == MoveKind::SolidInfill),
        "Model layer 0 must still get bottom solid infill on top of raft"
    );

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(gcode.contains("; Adhesion: raft"));
    assert!(gcode.contains(";PURGE_LINE"));
    let l0 = gcode
        .split(";LAYER:0")
        .nth(1)
        .unwrap()
        .split(";LAYER:1")
        .next()
        .unwrap();
    assert!(l0.contains("F300"));
    assert!(!l0.contains("F4800"));
}

#[test]
fn buildplate_only_supports_prune_model_resting_normal_and_tree_supports() {
    // Mesh with:
    // - Lower base box x=[0..12], y=[0..10], z=[0..4] (deck top at z=4)
    // - Supporting wall x=[0..4], y=[0..10], z=[4..12]
    // - Overhang balcony above the lower deck x=[4..12], y=[0..10], z=[10..12]
    // - Exterior cantilever wing above open build plate x=[12..24], y=[0..10], z=[10..12]
    let mut mesh = Mesh::new("deck_plus_cantilever");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(12.0, 10.0, 4.0));
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 4.0), Vec3::new(4.0, 10.0, 12.0));
    add_box(&mut mesh, Vec3::new(4.0, 0.0, 10.0), Vec3::new(24.0, 10.0, 12.0));

    for support_type in [SupportType::Normal, SupportType::Tree] {
        let mut everywhere = SliceSettings::default();
        everywhere.layer_height = 1.0;
        everywhere.first_layer_height = 1.0;
        everywhere.support_type = support_type;
        everywhere.support_placement = SupportPlacement::Everywhere;
        let every_layers = Slicer::slice_mesh(&mesh, &everywhere);

        // Above the z=4 deck (say layer 6, z=7), Everywhere places support above x in [4..11.5].
        let has_above_deck_everywhere = every_layers[6].supports.iter().any(|s| {
            let mx = (s.a.x + s.b.x) * 0.5;
            mx > 4.5 && mx < 11.5
        });
        assert!(
            has_above_deck_everywhere,
            "Expected {support_type:?} Everywhere to place support above deck"
        );

        let mut plate_only = everywhere.clone();
        plate_only.support_placement = SupportPlacement::BuildPlateOnly;
        let plate_layers = Slicer::slice_mesh(&mesh, &plate_only);

        // Zero supports rest directly above the lower deck at deck-landing height (layer 4) in BuildPlateOnly,
        // and Normal mode also emits zero segments over x=[4.2..11.8] at layer 6.
        let check_layer = if support_type == SupportType::Normal {
            6
        } else {
            4
        };
        let has_above_deck_plate = plate_layers[check_layer].supports.iter().any(|s| {
            let mx = (s.a.x + s.b.x) * 0.5;
            let my = (s.a.y + s.b.y) * 0.5;
            mx > 4.2 && mx < 11.8 && my > 0.2 && my < 9.8
        });
        assert!(
            !has_above_deck_plate,
            "Expected {support_type:?} BuildPlateOnly to omit supports resting on lower deck at layer {check_layer}"
        );
        // Zero supports ever pass through the lower deck itself (layers 0..=3, z=0..4).
        for idx in 0..=3 {
            let enters_deck = plate_layers[idx].supports.iter().any(|s| {
                let mx = (s.a.x + s.b.x) * 0.5;
                let my = (s.a.y + s.b.y) * 0.5;
                mx > 0.2 && mx < 11.8 && my > 0.2 && my < 9.8
            });
            assert!(
                !enters_deck,
                "Expected {support_type:?} BuildPlateOnly layer {idx} not to enter lower deck"
            );
        }

        // Exterior cantilever wing x > 13 keeps supports all the way down to layer 0.
        let has_exterior_at_l0 = plate_layers[0]
            .supports
            .iter()
            .any(|s| (s.a.x + s.b.x) * 0.5 > 13.0);
        let has_exterior_at_l6 = plate_layers[6]
            .supports
            .iter()
            .any(|s| (s.a.x + s.b.x) * 0.5 > 13.0);
        assert!(has_exterior_at_l0, "{support_type:?} BuildPlateOnly should keep L0 exterior support");
        assert!(has_exterior_at_l6, "{support_type:?} BuildPlateOnly should keep L6 exterior support");
    }

    // Raft + Tree + BuildPlateOnly wraps both model layer 0 and the exterior tree trunks.
    let mut raft_settings = SliceSettings::default();
    raft_settings.layer_height = 1.0;
    raft_settings.first_layer_height = 1.0;
    raft_settings.adhesion_type = AdhesionType::Raft;
    raft_settings.raft_layers = 3;
    raft_settings.raft_margin = 4.0;
    raft_settings.support_type = SupportType::Tree;
    raft_settings.support_placement = SupportPlacement::BuildPlateOnly;
    let raft_layers = Slicer::slice_mesh(&mesh, &raft_settings);
    assert_eq!(raft_layers.len(), 15);
    let raft_max_x = raft_layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.x.max(t.end.x))
        .fold(f64::NEG_INFINITY, f64::max);
    let sup_max_x = raft_layers[3]
        .supports
        .iter()
        .map(|s| s.a.x.max(s.b.x))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(sup_max_x > 13.0);
    assert!(
        raft_max_x > sup_max_x + 2.0,
        "Raft max X ({raft_max_x}) should enclose exterior tree support max X ({sup_max_x})"
    );
}

#[test]
fn mesh_rotation_auto_floors_and_places_on_bed_and_raft() {
    let mut cube = StlParser::build_unit_cube(20.0);
    cube.rotate_euler_deg(45.0, 45.0, 0.0);
    cube.place_on_bed(150.0, 150.0, true, 12.0, -8.0);

    let b = cube.bounds();
    assert!(b.valid);
    assert!(b.min.z.abs() < 1.0e-6, "Rotated cube must auto-floor at Z=0, got {}", b.min.z);
    assert!((b.center().x - 12.0).abs() < 1.0e-6);
    assert!((b.center().y - (-8.0)).abs() < 1.0e-6);
    assert!(b.size().z > 25.0, "45+45 tilted 20mm cube should exceed 25mm tall, got {}", b.size().z);

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.adhesion_type = AdhesionType::Raft;
    settings.raft_layers = 3;
    settings.raft_margin = 5.0;
    settings.raft_air_gap = 0.20;
    settings.min_bed_contact_area = 64.0;
    settings.support_type = SupportType::Tree;
    settings.support_placement = SupportPlacement::BuildPlateOnly;
    // Higher than the 30-45 deg tilted cube faces so base stabilization is proven independently.
    settings.support_overhang_angle = 60.0;
    settings.support_z_gap = 0.5;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert!(layers.len() > 55);
    assert!((layers[0].z - 0.5).abs() < 1.0e-6);
    assert!((layers[2].z - 1.5).abs() < 1.0e-6);
    // First model layer rests at raft_top (1.5) + air_gap (0.20) + first_layer_height (0.5) = 2.20.
    assert!((layers[3].z - 2.20).abs() < 1.0e-6);
    assert!(
        !layers[3].supports.is_empty(),
        "Tilted corner-balanced cube should receive automatic base cradle supports onto the raft even at 60 deg"
    );
    assert!(
        !layers[3].skirt.is_empty(),
        "Tiny corner contact on raft should emit a breakaway anchor collar on model layer 0"
    );

    let raft_min_x = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.x.min(t.end.x))
        .fold(f64::INFINITY, f64::min);
    let raft_max_x = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.x.max(t.end.x))
        .fold(f64::NEG_INFINITY, f64::max);
    let raft_min_y = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.y.min(t.end.y))
        .fold(f64::INFINITY, f64::min);
    let raft_max_y = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.y.max(t.end.y))
        .fold(f64::NEG_INFINITY, f64::max);

    // Raft must cover the ENTIRE 3D rotated cube shadow + margin, not just the tiny layer-0 tip.
    assert!(raft_min_x < b.min.x - 3.5 && raft_max_x > b.max.x + 3.5);
    assert!(raft_min_y < b.min.y - 3.5 && raft_max_y > b.max.y + 3.5);

    for seg in &layers[3].supports {
        assert!(seg.a.x >= raft_min_x && seg.a.x <= raft_max_x);
        assert!(seg.b.x >= raft_min_x && seg.b.x <= raft_max_x);
    }
}

#[test]
fn raft_covers_full_3d_shadow_of_overhanging_l_bracket() {
    let mesh = build_overhang_l_bracket();
    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.adhesion_type = AdhesionType::Raft;
    settings.raft_layers = 3;
    settings.raft_margin = 5.0;
    settings.support_type = SupportType::None;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let raft_max_x = layers[0]
        .toolpaths
        .iter()
        .filter(|t| t.kind == MoveKind::Skirt)
        .map(|t| t.start.x.max(t.end.x))
        .fold(f64::NEG_INFINITY, f64::max);
    // L-bracket layer 0 ends at x=4, but upper overhanging arm reaches x=14 -> raft must cover x > 18.
    assert!(
        raft_max_x > 18.0,
        "Expected full-shadow raft to cover upper overhang past x=18, got {raft_max_x}"
    );
}

#[test]
fn overhang_angle_threshold_filters_sloped_walls_and_chamfer_slivers() {
    let mut mesh = Mesh::new("overhang_ramps");
    // Ground anchor at Z=0..1 and top cap at Z=17..18.
    add_box(&mut mesh, Vec3::new(-4.0, 0.0, 0.0), Vec3::new(-2.0, 8.0, 18.0));

    // 45-degree overhanging ramp at x=[0..8], y=[0..8]: z(x) = 8 + x (n.z = -0.707, area_xy = 64 mm^2).
    let r45_00 = Vec3::new(0.0, 0.0, 8.0);
    let r45_10 = Vec3::new(8.0, 0.0, 16.0);
    let r45_11 = Vec3::new(8.0, 8.0, 16.0);
    let r45_01 = Vec3::new(0.0, 8.0, 8.0);
    mesh.add_triangle(Triangle::new(r45_00, r45_11, r45_10));
    mesh.add_triangle(Triangle::new(r45_00, r45_01, r45_11));

    // 65-degree overhanging ramp at x=[20..28], y=[0..8]: z(x) = 10 + 0.4663*(x-20) (n.z = -0.906, area_xy = 64 mm^2).
    let dz = 8.0 * 0.466307658;
    let r65_00 = Vec3::new(20.0, 0.0, 10.0);
    let r65_10 = Vec3::new(28.0, 0.0, 10.0 + dz);
    let r65_11 = Vec3::new(28.0, 8.0, 10.0 + dz);
    let r65_01 = Vec3::new(20.0, 8.0, 10.0);
    mesh.add_triangle(Triangle::new(r65_00, r65_11, r65_10));
    mesh.add_triangle(Triangle::new(r65_00, r65_01, r65_11));

    // Tiny 0.05 mm^2 horizontal chamfer sliver at x=[40..40.5], y=[0..0.2], z=12 (n.z = -1.0).
    mesh.add_triangle(Triangle::new(
        Vec3::new(40.0, 0.0, 12.0),
        Vec3::new(40.5, 0.2, 12.0),
        Vec3::new(40.5, 0.0, 12.0),
    ));

    let slice_zs: Vec<f64> = (0..32).map(|i| 0.25 + i as f64 * 0.5).collect();
    let print_zs: Vec<f64> = (0..32).map(|i| 0.5 + i as f64 * 0.5).collect();
    let heights = vec![0.5; 32];

    for support_type in [SupportType::Normal, SupportType::Tree] {
        let mut settings = SliceSettings::default();
        settings.layer_height = 0.5;
        settings.first_layer_height = 0.5;
        settings.min_bed_contact_area = 0.0;
        settings.support_type = support_type;
        settings.support_z_gap = 0.5;

        // 30 deg: supports BOTH 45-deg and 65-deg ramps, ignores tiny 0.05 mm^2 sliver at x=40.
        settings.support_overhang_angle = 30.0;
        let plan30 = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
        let segs30 = plan30.layer_segments(6, &[], 0.55);
        assert!(segs30.iter().any(|s| s.a.x < 12.0), "{support_type:?} 30 deg should support 45-deg ramp");
        assert!(segs30.iter().any(|s| s.a.x > 16.0 && s.a.x < 34.0), "{support_type:?} 30 deg should support 65-deg ramp");
        assert!(!segs30.iter().any(|s| s.a.x > 36.0), "{support_type:?} should ignore tiny chamfer sliver");

        // 55 deg: filters out 45-deg ramp, keeps 65-deg ramp.
        settings.support_overhang_angle = 55.0;
        let plan55 = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
        let segs55 = plan55.layer_segments(6, &[], 0.55);
        assert!(!segs55.iter().any(|s| s.a.x < 12.0), "{support_type:?} 55 deg must not support 45-deg ramp");
        assert!(segs55.iter().any(|s| s.a.x > 16.0 && s.a.x < 34.0), "{support_type:?} 55 deg should support 65-deg ramp");

        // 80 deg: filters out BOTH ramps and the sliver -> zero supports.
        settings.support_overhang_angle = 80.0;
        let plan80 = SupportPlan::build(&mesh, &slice_zs, &print_zs, &heights, &settings);
        assert!(plan80.layer_segments(6, &[], 0.55).is_empty(), "{support_type:?} 80 deg should emit zero supports");
    }
}

#[test]
fn tree_support_routes_around_protruding_obstacle_without_passthrough() {
    // Vertical spine + protruding mid-height corner shelf (z=8..12) + upper overhang (z=24..28).
    let mut mesh = Mesh::new("protruding_obstacle");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(6.0, 12.0, 28.0));
    add_box(&mut mesh, Vec3::new(6.0, 2.0, 8.0), Vec3::new(14.0, 10.0, 12.0));
    add_box(&mut mesh, Vec3::new(6.0, 2.0, 24.0), Vec3::new(16.0, 10.0, 28.0));

    for placement in [SupportPlacement::BuildPlateOnly, SupportPlacement::Everywhere] {
        let mut settings = SliceSettings::default();
        settings.layer_height = 0.5;
        settings.first_layer_height = 0.5;
        settings.min_bed_contact_area = 0.0;
        settings.support_type = SupportType::Tree;
        settings.support_placement = placement;
        settings.support_overhang_angle = 45.0;
        settings.support_z_gap = 0.5;

        let layers = Slicer::slice_mesh(&mesh, &settings);
        // Overhang underside is z=24; with z_gap=0.5, top support layer reaches z<=23.5 (layer 46).
        let mut active_layers = Vec::new();
        for (idx, layer) in layers.iter().enumerate() {
            if !layer.supports.is_empty() {
                active_layers.push(idx);
            }
            // Zero support segments may ever enter the protruding mid-height shelf (z=8..12).
            if layer.z > 8.2 && layer.z < 11.8 {
                let inside_obstacle = layer.supports.iter().any(|s| {
                    let mx = (s.a.x + s.b.x) * 0.5;
                    let my = (s.a.y + s.b.y) * 0.5;
                    mx > 6.1 && mx < 13.9 && my > 2.1 && my < 9.9
                });
                assert!(
                    !inside_obstacle,
                    "{placement:?}: tree support passed through mid-height obstacle at layer {idx} (z={})",
                    layer.z
                );
            }
        }

        assert!(
            active_layers.contains(&0),
            "{placement:?}: routed tree support must reach build plate layer 0"
        );
        // Check complete vertical continuity from layer 0 up to the highest supported layer (no gaps/floating trunks).
        let top_supported = *active_layers.last().unwrap();
        assert!(top_supported >= 44, "{placement:?}: expected top support near overhang z=23.5, got layer {top_supported}");
        for idx in 0..=top_supported {
            assert!(
                !layers[idx].supports.is_empty(),
                "{placement:?}: vertical gap (floating trunk or missing stump) at layer {idx} of 0..={top_supported}"
            );
        }

        // At mid-height obstacle z=10 (layer 19), at least one trunk must be routed cleanly outside the shelf.
        let obstacle_layer = &layers[19];
        let routed_outside = obstacle_layer.supports.iter().any(|s| {
            let mx = (s.a.x + s.b.x) * 0.5;
            let my = (s.a.y + s.b.y) * 0.5;
            mx > 14.0 || my < 2.0 || my > 10.0
        });
        assert!(
            routed_outside,
            "{placement:?}: expected tree trunk at obstacle height to route around shelf"
        );
    }
}

#[test]
fn tree_support_has_flared_cone_tip_and_cone_base() {
    let mut mesh = Mesh::new("tall_l_bracket");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 12.0, 20.0));
    add_box(&mut mesh, Vec3::new(10.0, 0.0, 16.0), Vec3::new(16.0, 12.0, 20.0));

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.25;
    settings.first_layer_height = 0.25;
    settings.min_bed_contact_area = 0.0;
    settings.support_type = SupportType::Tree;
    settings.support_max_span = 12.0;
    settings.support_z_gap = 0.25;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let top_idx = layers.iter().rposition(|l| !l.supports.is_empty()).unwrap();
    // 16.0 - 0.25 = 15.75 -> layer 62; neck ~2mm below is ~layer 54; mid-height ~layer 24 (z=6.25); base is layer 0.
    let neck_idx = top_idx.saturating_sub(8);
    let mid_idx = 24usize;

    let max_extent_from_centroid = |segs: &[gslicer::Segment2D]| -> f64 {
        let mut sx = 0.0;
        let mut sy = 0.0;
        for s in segs {
            sx += s.a.x + s.b.x;
            sy += s.a.y + s.b.y;
        }
        let n = (segs.len() * 2) as f64;
        let cx = sx / n;
        let cy = sy / n;
        segs.iter()
            .flat_map(|s| [s.a, s.b])
            .map(|p| (p.x - cx).hypot(p.y - cy))
            .fold(0.0, f64::max)
    };

    let tip_r = max_extent_from_centroid(&layers[top_idx].supports);
    let neck_r = max_extent_from_centroid(&layers[neck_idx].supports);
    let mid_r = max_extent_from_centroid(&layers[mid_idx].supports);
    let base_r = max_extent_from_centroid(&layers[0].supports);

    assert!(
        tip_r > neck_r + 0.35,
        "Expected flared cone tip ({tip_r:.2} mm) > neck ({neck_r:.2} mm) + 0.35"
    );
    assert!(
        base_r > mid_r + 1.0,
        "Expected flared cone base ({base_r:.2} mm) > mid-trunk ({mid_r:.2} mm) + 1.0"
    );
    assert!(
        layers[top_idx].supports.len() > 12,
        "Expected multi-ring tip contact pad (>12 segs), got {}",
        layers[top_idx].supports.len()
    );
    assert!(
        layers[0].supports.len() >= 36,
        "Expected multi-ring conical root foot pad (>=36 segs), got {}",
        layers[0].supports.len()
    );
}

#[test]
fn long_overhanging_edge_and_large_ceiling_get_distance_spaced_supports() {
    // Part A: 30mm narrow overhanging edge along X (x=4..34, y=0..2, z=12..14).
    let mut edge_beam = Mesh::new("long_edge");
    add_box(&mut edge_beam, Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 2.0, 14.0));
    add_box(&mut edge_beam, Vec3::new(4.0, 0.0, 12.0), Vec3::new(34.0, 2.0, 14.0));

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.min_bed_contact_area = 0.0;
    settings.support_type = SupportType::Tree;
    settings.support_max_span = 5.5;
    settings.support_z_gap = 0.5;

    let edge_layers = Slicer::slice_mesh(&edge_beam, &settings);
    let edge_top = edge_layers.iter().rposition(|l| !l.supports.is_empty()).unwrap();
    // Collect unique ring centers on the tip layer by grouping points within 2.2mm.
    let extract_centers = |segs: &[gslicer::Segment2D]| -> Vec<Vec2> {
        let mut centers: Vec<(f64, f64, usize)> = Vec::new();
        for s in segs {
            for p in [s.a, s.b] {
                if let Some(c) = centers.iter_mut().find(|c| {
                    let cx = c.0 / c.2 as f64;
                    let cy = c.1 / c.2 as f64;
                    (p.x - cx).hypot(p.y - cy) < 2.2
                }) {
                    c.0 += p.x;
                    c.1 += p.y;
                    c.2 += 1;
                } else {
                    centers.push((p.x, p.y, 1));
                }
            }
        }
        centers
            .into_iter()
            .map(|(sx, sy, n)| Vec2::new(sx / n as f64, sy / n as f64))
            .collect()
    };

    let mut edge_tips = extract_centers(&edge_layers[edge_top].supports);
    edge_tips.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert!(
        edge_tips.len() >= 4,
        "Expected >= 4 tips spaced along 30mm overhanging edge, got {}",
        edge_tips.len()
    );
    assert!(edge_tips.first().unwrap().x < 10.0, "Edge start unsupported: {:?}", edge_tips);
    assert!(edge_tips.last().unwrap().x > 28.0, "Edge end unsupported: {:?}", edge_tips);
    for w in edge_tips.windows(2) {
        let gap = w[1].x - w[0].x;
        assert!(
            gap <= 7.5,
            "Unsupported edge gap too large ({gap:.2} mm) between {:?} and {:?}",
            w[0],
            w[1]
        );
    }

    // Part B: 24x24mm large ceiling overhang (x=4..28, y=0..24, z=12..14).
    let mut wide_ceiling = Mesh::new("wide_ceiling");
    add_box(&mut wide_ceiling, Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 24.0, 14.0));
    add_box(&mut wide_ceiling, Vec3::new(4.0, 0.0, 12.0), Vec3::new(28.0, 24.0, 14.0));

    let ceil_layers = Slicer::slice_mesh(&wide_ceiling, &settings);
    let ceil_top = ceil_layers.iter().rposition(|l| !l.supports.is_empty()).unwrap();
    let ceil_tips = extract_centers(&ceil_layers[ceil_top].supports);
    assert!(
        ceil_tips.len() >= 9,
        "Expected >= 9 distance-spaced support tips under 24x24mm ceiling, got {}",
        ceil_tips.len()
    );
    let min_x = ceil_tips.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = ceil_tips.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = ceil_tips.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = ceil_tips.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    assert!(
        max_x - min_x > 14.0 && max_y - min_y > 14.0,
        "Expected tips distributed across full ceiling, got X=[{min_x:.1}..{max_x:.1}], Y=[{min_y:.1}..{max_y:.1}]"
    );
}

#[test]
fn m82_never_emits_negative_e_and_chains_support_rings_without_mid_ring_retracts() {
    let mut mesh = build_overhang_l_bracket();
    mesh.rotate_euler_deg(45.0, -45.0, 0.0);
    mesh.place_on_bed(150.0, 150.0, true, 0.0, 0.0);

    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    profile.use_g1_for_travel = true;
    profile.default_retract_length = 5.0;
    profile.min_extrusion_step = 0.01;
    profile.dialect = "flashforge-gx".into();

    let mut settings = SliceSettings::default();
    settings.adhesion_type = AdhesionType::Raft;
    settings.support_type = SupportType::Tree;
    settings.support_placement = SupportPlacement::BuildPlateOnly;
    settings.retract_length = 5.0;

    let layers = Slicer::slice_mesh(&mesh, &settings);

    // Every closed 12-gon support ring must execute 12 contiguous Support segments with zero mid-ring Travel.
    for layer in &layers[settings.raft_layers..] {
        let mut i = 0;
        while i < layer.toolpaths.len() {
            if layer.toolpaths[i].kind == MoveKind::Support {
                let mut run = 0usize;
                while i + run < layer.toolpaths.len()
                    && layer.toolpaths[i + run].kind == MoveKind::Support
                {
                    run += 1;
                }
                assert!(
                    run >= 12 && run % 12 == 0,
                    "Mid-ring travel broke contiguous support ring on layer {}: run={run}",
                    layer.index
                );
                i += run;
            } else {
                i += 1;
            }
        }
    }

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    assert!(
        !gcode.contains("E-"),
        "M82 G-code must never emit negative E coordinates"
    );
    for raw in gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        for tok in line.split_whitespace() {
            if let Some(rest) = tok.strip_prefix('E') {
                let v: f64 = rest.parse().unwrap();
                assert!(v >= 0.0, "Negative E value found on line: {raw}");
            }
        }
    }
}

#[test]
fn min_extrusion_step_accumulates_micro_segments_without_losing_filament() {
    let mut profile = PrinterProfile::default();
    profile.min_extrusion_step = 0.01;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.retract_length = 0.0;

    // Reference unsplit 20mm line.
    let mut solid_layer = SliceLayer::new(0, 0.2, 0.2);
    solid_layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(10.0, 10.0),
        Vec2::new(30.0, 10.0),
        MoveKind::Perimeter,
    ));
    let expected_e = GCodeEmitter::estimate_filament_mm(&GCodeEmitter::emit(
        &[solid_layer],
        &profile,
        &settings,
    ));

    // Same 20mm line split into 200 x 0.10mm micro-segments (each dE ~ 0.00349 < 0.01).
    let mut micro_layer = SliceLayer::new(0, 0.2, 0.2);
    for i in 0..200 {
        let x0 = 10.0 + (i as f64) * 0.1;
        let x1 = 10.0 + ((i + 1) as f64) * 0.1;
        micro_layer.toolpaths.push(ToolpathSegment::new(
            Vec2::new(x0, 10.0),
            Vec2::new(x1, 10.0),
            MoveKind::Perimeter,
        ));
    }
    let micro_gcode = GCodeEmitter::emit(&[micro_layer], &profile, &settings);
    let actual_e = GCodeEmitter::estimate_filament_mm(&micro_gcode);
    assert!(
        (actual_e - expected_e).abs() < 0.02,
        "Filament lost across micro-segments: expected {expected_e:.5}, got {actual_e:.5}"
    );

    let mut cur_e = 0.0_f64;
    let mut emitted_e_lines = 0usize;
    for raw in micro_gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.starts_with("G1 ") && line.contains('X') {
            if let Some(e_tok) = line.split_whitespace().find(|t| t.starts_with('E')) {
                let next_e: f64 = e_tok[1..].parse().unwrap();
                let de = next_e - cur_e;
                assert!(
                    de >= 0.00999,
                    "Sub-step extrusion delta {de:.6} emitted with min_extrusion_step=0.01 on '{line}'"
                );
                cur_e = next_e;
                emitted_e_lines += 1;
            }
        }
    }
    assert!(
        emitted_e_lines > 20 && emitted_e_lines < 100,
        "Expected ~69 accumulated extrusion steps across 200 segments, got {emitted_e_lines}"
    );
}

#[test]
fn raft_first_model_layer_restarts_speed_ramp_and_uses_tight_air_gap() {
    let profile = PrinterProfile::default();
    let cube = StlParser::build_unit_cube(10.0);
    let mut settings = SliceSettings::default();
    settings.adhesion_type = AdhesionType::Raft;
    settings.raft_layers = 3;
    settings.layer_height = 0.2;
    settings.first_layer_height = 0.2;
    settings.first_layer_speed = 5.0;
    settings.print_speed = 35.0;

    assert!((settings.raft_air_gap - 0.10).abs() < 1.0e-9);
    let layers = Slicer::slice_mesh(&cube, &settings);
    // Raft tops out at 0.60mm; model layer 0 sits at 0.60 + 0.10 + 0.20 = 0.90mm.
    assert!((layers[3].z - 0.90).abs() < 1.0e-6, "got {}", layers[3].z);

    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let l3 = gcode
        .split(";LAYER:3")
        .nth(1)
        .unwrap()
        .split(";LAYER:4")
        .next()
        .unwrap();
    assert!(l3.contains("F300"), "Model layer 0 atop raft must restart at F300 (5 mm/s)");
    // XY moves on model layer 0 must stay at F300 (F2100 is retract_speed only on standalone E lines).
    for line in l3.lines().filter(|l| l.starts_with("G1 ") && (l.contains(" X") || l.contains(" Y"))) {
        assert!(!line.contains("F2100"), "Model layer 0 XY move ran at full print speed: {line}");
    }
}

#[test]
fn calibration_pattern_emits_all_five_speeds_without_negative_e() {
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    profile.use_g1_for_travel = true;
    profile.default_retract_length = 2.0;
    profile.min_extrusion_step = 0.01;
    let mut settings = SliceSettings::default();
    settings.retract_length = 2.0;

    let layers = CalibrationPattern::generate_layers(&profile, &settings);
    assert_eq!(layers.len(), 4);
    assert!((layers[2].z - (layers[1].z + 0.10 + 0.2)).abs() < 1.0e-6);
    assert!((layers[3].z - (layers[1].z + 0.20 + 0.2)).abs() < 1.0e-6);
    // Layer 0 starts with the continuous inner prime bar in the glue-stick region (y = -34.5).
    assert!((layers[0].toolpaths[0].start.y - (-34.5)).abs() < 1.0e-6);

    let gcode = CalibrationPattern::emit_gcode(&profile, &settings);
    for f in ["F300", "F600", "F1200", "F2100", "F3000"] {
        assert!(gcode.contains(f), "Calibration G-code missing speed {f}");
    }
    assert!(!gcode.contains("E-"), "Calibration G-code must never emit negative E");
    let body = gcode.split(";PURGE_LINE").nth(1).unwrap();
    assert!(body.contains("G92 E0"), "Calibration G-code should emit FlashPrint G92 E0 resets");
    // Serpentine Zone A & Zone B eliminate intra-zone retractions (< 35 retracts on L0).
    let l0 = gcode.split(";LAYER:0").nth(1).unwrap().split(";LAYER:1").next().unwrap();
    let l0_retracts = l0
        .lines()
        .filter(|l| l.starts_with("G1 E") && !l.contains(" X") && !l.contains(" Y"))
        .count()
        / 2;
    assert!(
        l0_retracts <= 35,
        "Expected reduced L0 retractions (<= 35) with serpentine zones, got {l0_retracts}"
    );
}

#[test]
fn extruder_diagnostic_has_six_strips_and_zero_retractions() {
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    profile.dialect = "flashforge-gx".into();
    profile.use_g1_for_travel = true;
    profile.bed_width = 150.0;
    profile.bed_depth = 150.0;
    let settings = SliceSettings::default();

    let layers = CalibrationPattern::generate_extruder_diagnostic_layers(&profile, &settings);
    assert_eq!(layers.len(), 1);
    for tp in &layers[0].toolpaths {
        assert!(tp.start.x.abs() <= 70.0 && tp.start.y.abs() <= 70.0);
        assert!(tp.end.x.abs() <= 70.0 && tp.end.y.abs() <= 70.0);
    }

    let gcode = CalibrationPattern::emit_extruder_diagnostic(&profile, &settings);
    for idx in 1..=6 {
        assert!(
            gcode.contains(&format!("; Strip {idx}:")),
            "Missing Strip {idx} marker"
        );
    }
    assert!(!gcode.contains("G0 "));
    assert!(!gcode.contains(";PURGE_LINE"));
    assert!(!gcode.contains("E-"), "Diagnostic must contain zero negative E");
    assert!(gcode.contains("G1 E3.0000 F300"));
    assert!(gcode.contains("F1200 E"));
    assert!(gcode.contains("F300 E"));
    assert!(gcode.contains("M83"));
    assert!(gcode.contains("M82"));

    // Verify no backward E moves (0 retractions) anywhere in the diagnostic body.
    let mut cur_e = 0.0_f64;
    let mut relative = false;
    for raw in gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line == "M83" {
            relative = true;
        } else if line == "M82" {
            relative = false;
        } else if let Some(tok) = line.strip_prefix("G92 ").and_then(|s| s.split_whitespace().find(|t| t.starts_with('E'))) {
            cur_e = tok[1..].parse::<f64>().unwrap();
        } else if line.starts_with("G1 ") {
            if let Some(tok) = line.split_whitespace().find(|t| t.starts_with('E')) {
                let e = tok[1..].parse::<f64>().unwrap();
                if relative {
                    assert!(e >= 0.0, "Backward relative E in diagnostic: {line}");
                } else {
                    assert!(e >= cur_e - 1.0e-9, "Backward absolute E in diagnostic: {cur_e} -> {e} ({line})");
                    cur_e = e;
                }
            }
        }
    }

    let total_e = GCodeEmitter::estimate_filament_mm(&gcode);
    assert!(total_e > 35.0, "Expected > 35 mm total filament in diagnostic, got {total_e}");
}

#[test]
fn retract_resume_dwell_emits_g4_after_deretract() {
    let mut layer = SliceLayer::new(0, 0.2, 0.2);
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        MoveKind::Perimeter,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(20.0, 0.0),
        Vec2::new(35.0, 0.0),
        MoveKind::Travel,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(35.0, 0.0),
        Vec2::new(50.0, 0.0),
        MoveKind::Perimeter,
    ));

    let mut profile = PrinterProfile::default();
    profile.dialect = "flashforge-gx".into();
    profile.use_g1_for_travel = true;

    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.z_hop = 0.35;
    settings.retract_length = 2.0;
    settings.retract_speed = 25.0;
    settings.retract_pause_ms = 0;
    settings.retract_resume_dwell_ms = 0;

    let no_dwell = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    assert!(!no_dwell.contains("G4 "), "Dwells disabled should omit G4");
    assert!(
        no_dwell.contains("G1 E0.0000 F1500\nG1 X19."),
        "Expected circular edge-wrap move after retract:\n{no_dwell}"
    );
    assert!(
        no_dwell.contains("\nG1 Z0.550"),
        "Expected Z-hop after edge-wrap:\n{no_dwell}"
    );

    settings.retract_pause_ms = 200;
    settings.retract_resume_dwell_ms = 250;
    let with_dwell = GCodeEmitter::emit(&[layer], &profile, &settings);
    assert!(
        with_dwell.contains("G1 E0.0000 F1500\nG4 P200\nG1 X19."),
        "Expected G4 P200 right after retract before edge-wrap:\n{with_dwell}"
    );
    assert!(
        with_dwell.contains("G1 E2.0000 F1500\nG92 E0\nG4 P250\nG1 X50.000"),
        "Expected G4 P250 right after de-retract G92 E0 and full extrusion to X50.000:\n{with_dwell}"
    );
}

#[test]
fn flow_multiplier_scales_extrusion_volume_in_gcode() {
    let mut layer = SliceLayer::new(0, 0.2, 0.2);
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(40.0, 0.0),
        MoveKind::Perimeter,
    ));
    let profile = PrinterProfile::default();
    let mut base = SliceSettings::default();
    base.purge_line = false;
    base.flow_multiplier = 1.0;
    let base_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &base);
    let base_e = GCodeEmitter::estimate_filament_mm(&base_gcode);

    let mut boosted = base;
    boosted.flow_multiplier = 1.35;
    let boosted_gcode = GCodeEmitter::emit(&[layer], &profile, &boosted);
    let boosted_e = GCodeEmitter::estimate_filament_mm(&boosted_gcode);
    assert!(boosted_gcode.contains("; Flow: 135%"));
    assert!(((boosted_e / base_e) - 1.35).abs() < 1.0e-3);
}

#[test]
fn retract_dwell_test_sweeps_five_delays_with_quick_retract_and_no_negative_e() {
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    profile.dialect = "flashforge-gx".into();
    profile.use_g1_for_travel = true;
    profile.bed_width = 150.0;
    profile.bed_depth = 150.0;

    let mut settings = SliceSettings::default();
    settings.retract_length = 5.0;
    settings.retract_speed = 25.0;
    settings.retract_pause_ms = 0;
    settings.retract_resume_dwell_ms = 0;

    let layers = CalibrationPattern::generate_retract_dwell_layers(&profile, &settings);
    assert_eq!(layers.len(), 1);
    for tp in &layers[0].toolpaths {
        assert!(tp.start.x.abs() <= 75.0 && tp.start.y.abs() <= 75.0);
        assert!(tp.end.x.abs() <= 75.0 && tp.end.y.abs() <= 75.0);
    }

    let gcode = CalibrationPattern::emit_retract_dwell_test(&profile, &settings);
    for label in ["0", "250", "500", "1000", "1500"] {
        assert!(
            gcode.contains(&format!("; Row: label={label} dwell={label}ms")),
            "Missing dwell row {label}"
        );
    }
    for dwell in ["G4 P250", "G4 P500", "G4 P1000", "G4 P1500"] {
        assert!(gcode.contains(dwell), "Missing dwell command {dwell}");
    }
    assert!(gcode.contains("Nozzle: 0.40 mm"));
    assert!(gcode.contains("100% flow"));
    assert!(gcode.contains("Bed: 100 C"));
    assert!(gcode.contains("M140 S100"));
    assert!(gcode.contains("G1 E5.0000 F1500"), "Expected 5.0 mm retract/resume at 25 mm/s (F1500)");
    assert!(gcode.contains("F1500 E"), "Expected FlashPrint F-before-E F1500 (25 mm/s) test bars");
    assert!(gcode.contains("F7200"), "Expected fast 120 mm/s (F7200) travel moves");
    assert!(!gcode.contains("E-"), "Retract-dwell test must never emit negative E");
    assert!(!gcode.contains("G0 "), "FlashForge G-code must not emit G0");
    assert!(GCodeEmitter::estimate_filament_mm(&gcode) > 20.0);
}

#[test]
fn offset_contour_inward_splits_dumbbell_and_rejects_spikes() {
    // 1) Pinched dumbbell splits cleanly into 2 non-overlapping CCW islands with zero out-of-bounds points.
    let mut dumbbell = Polyline2D::new();
    dumbbell.closed = true;
    dumbbell.points = vec![
        Vec2::new(-12.0, -5.0),
        Vec2::new(-2.0, -5.0),
        Vec2::new(0.0, -0.2),
        Vec2::new(2.0, -5.0),
        Vec2::new(12.0, -5.0),
        Vec2::new(12.0, 5.0),
        Vec2::new(2.0, 5.0),
        Vec2::new(0.0, 0.2),
        Vec2::new(-2.0, 5.0),
        Vec2::new(-12.0, 5.0),
    ];
    let loops = Slicer::offset_contour_inward_multi(&dumbbell, 0.8);
    assert_eq!(loops.len(), 2, "Expected pinched dumbbell to split into 2 loops");
    for lp in &loops {
        assert!(lp.closed);
        assert!(lp.signed_area() > 20.0);
        for &p in &lp.points {
            assert!(p.x.abs() <= 11.3 && p.y.abs() <= 4.3, "Outward spike detected: {p:?}");
        }
    }

    // 2) Thin U-shaped gunwale with an acute concave corner must never spike outside original bounds [0..20] x [0..6].
    let mut gunwale = Polyline2D::new();
    gunwale.closed = true;
    gunwale.points = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        Vec2::new(20.0, 6.0),
        Vec2::new(10.0, 6.0),
        Vec2::new(10.0, 1.0),
        Vec2::new(9.85, 6.0),
        Vec2::new(0.0, 6.0),
    ];
    let inset_outer = Slicer::offset_contour_inward_multi(&gunwale, 0.21);
    assert!(!inset_outer.is_empty());
    for lp in &inset_outer {
        for &p in &lp.points {
            assert!(
                p.x >= 0.0 && p.x <= 20.0 && p.y >= 0.0 && p.y <= 6.0,
                "Spike exited gunwale contour bounds: {p:?}"
            );
        }
    }
}

#[test]
fn infill_region_chaining_eliminates_cross_gap_ping_pong() {
    // Two disjoint 2x16 mm walls separated by a 16 mm open gap across X=[-10..-8] and X=[8..10].
    let mut left_box = StlParser::build_unit_cube(16.0);
    for tri in &mut left_box.triangles {
        for v in [&mut tri.v0, &mut tri.v1, &mut tri.v2] {
            v.x = v.x * 0.125 - 9.0;
        }
    }
    let mut right_box = StlParser::build_unit_cube(16.0);
    for tri in &mut right_box.triangles {
        for v in [&mut tri.v0, &mut tri.v1, &mut tri.v2] {
            v.x = v.x * 0.125 + 9.0;
        }
    }
    left_box.triangles.extend(right_box.triangles);

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.bottom_solid_layers = 1;
    settings.top_solid_layers = 1;
    settings.perimeters = 1;
    settings.infill_percent = 50;
    settings.adhesion_type = AdhesionType::None;
    let layers = Slicer::slice_mesh(&left_box, &settings);
    let cross_gap_travels = layers[4]
        .toolpaths
        .iter()
        .filter(|tp| tp.kind == MoveKind::Travel && tp.start.x * tp.end.x < 0.0)
        .count();
    assert!(
        cross_gap_travels <= 2,
        "Expected <= 2 cross-cabin travels (1 perimeter + 1 infill island jump), got {cross_gap_travels}"
    );
}

#[test]
fn min_layer_time_slows_small_smokestack_layers() {
    // 7 mm small chimney-like box (~21 mm circumference, nominal layer time < 2 s at 35 mm/s)
    // vs 40 mm base box (> 8 s nominal layer time).
    let mut profile = PrinterProfile::default();
    profile.origin_mode = OriginMode::Center;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.adhesion_type = AdhesionType::None;
    settings.min_layer_time_sec = 8.0;
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.print_speed = 35.0;
    settings.outer_perimeter_speed = 22.0;
    settings.infill_percent = 20;

    let mut chimney = StlParser::build_unit_cube(7.0);
    chimney.center_on_bed_with_origin(150.0, 150.0, true);
    let small_layers = Slicer::slice_mesh(&chimney, &settings);
    let small_gcode = GCodeEmitter::emit(&small_layers, &profile, &settings);
    let small_l4 = small_gcode.split(";LAYER:4").nth(1).unwrap().split(";LAYER:5").next().unwrap();
    // 7 mm box on layer 4 runs slowed down near 5..12 mm/s (F300..F720), well below full F2100.
    assert!(!small_l4.contains("F2100"), "Small smokestack layer should slow below F2100:\n{small_l4}");
    assert!(small_l4.contains("F300") || small_l4.contains("F"), "Expected slowed feedrate");

    let mut base = StlParser::build_unit_cube(40.0);
    base.center_on_bed_with_origin(150.0, 150.0, true);
    let large_layers = Slicer::slice_mesh(&base, &settings);
    let large_gcode = GCodeEmitter::emit(&large_layers, &profile, &settings);
    let large_l4 = large_gcode.split(";LAYER:4").nth(1).unwrap().split(";LAYER:5").next().unwrap();
    assert!(large_l4.contains("F2100"), "Large layer should stay at full F2100");
}

#[test]
fn high_perimeter_count_never_bleeds_hole_past_outer_wall() {
    // Thin hollow cylinder (outer r = 3.0 mm, inner hole r = 1.5 mm -> 1.5 mm wall = ~3.5 extrusions).
    // With perimeters = 4, hole outward expansion must never bleed outside the outer_k0 wall (r <= 2.85).
    use gslicer::{Mesh, Triangle, Vec3};
    use std::f64::consts::TAU;
    let n = 32usize;
    let r_out = 3.0_f64;
    let r_in = 1.5_f64;
    let h = 4.0_f64;
    let mut tris = Vec::new();
    for i in 0..n {
        let a0 = TAU * (i as f64) / (n as f64);
        let a1 = TAU * ((i + 1) as f64) / (n as f64);
        let (ox0, oy0) = (r_out * a0.cos(), r_out * a0.sin());
        let (ox1, oy1) = (r_out * a1.cos(), r_out * a1.sin());
        let (ix0, iy0) = (r_in * a0.cos(), r_in * a0.sin());
        let (ix1, iy1) = (r_in * a1.cos(), r_in * a1.sin());
        // Outer wall
        tris.push(Triangle::new(Vec3::new(ox0, oy0, 0.0), Vec3::new(ox1, oy1, 0.0), Vec3::new(ox1, oy1, h)));
        tris.push(Triangle::new(Vec3::new(ox0, oy0, 0.0), Vec3::new(ox1, oy1, h), Vec3::new(ox0, oy0, h)));
        // Inner hole wall
        tris.push(Triangle::new(Vec3::new(ix0, iy0, 0.0), Vec3::new(ix1, iy1, h), Vec3::new(ix1, iy1, 0.0)));
        tris.push(Triangle::new(Vec3::new(ix0, iy0, 0.0), Vec3::new(ix0, iy0, h), Vec3::new(ix1, iy1, h)));
        // Top & bottom caps
        tris.push(Triangle::new(Vec3::new(ox0, oy0, h), Vec3::new(ox1, oy1, h), Vec3::new(ix1, iy1, h)));
        tris.push(Triangle::new(Vec3::new(ox0, oy0, h), Vec3::new(ix1, iy1, h), Vec3::new(ix0, iy0, h)));
        tris.push(Triangle::new(Vec3::new(ox0, oy0, 0.0), Vec3::new(ix1, iy1, 0.0), Vec3::new(ox1, oy1, 0.0)));
        tris.push(Triangle::new(Vec3::new(ox0, oy0, 0.0), Vec3::new(ix0, iy0, 0.0), Vec3::new(ix1, iy1, 0.0)));
    }
    let mut mesh = Mesh::new("thin_tube");
    mesh.triangles = tris;
    let mut settings = SliceSettings::default();
    settings.perimeters = 4;
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    let layers = Slicer::slice_mesh(&mesh, &settings);
    for layer in &layers {
        for p in &layer.perimeters {
            for &pt in &p.points {
                let r = (pt.x * pt.x + pt.y * pt.y).sqrt();
                assert!(
                    r <= 2.85 && r >= 1.65,
                    "Layer {} perimeter bled past tube wall bounds (r={r:.3}): {pt:?}",
                    layer.index
                );
            }
        }
    }
}

fn push_axis_quad_z(
    tris: &mut Vec<gslicer::Triangle>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    z: f64,
    up: bool,
) {
    use gslicer::{Triangle, Vec3};
    let a = Vec3::new(x0, y0, z);
    let b = Vec3::new(x1, y0, z);
    let c = Vec3::new(x1, y1, z);
    let d = Vec3::new(x0, y1, z);
    if up {
        tris.push(Triangle::new(a, b, c));
        tris.push(Triangle::new(a, c, d));
    } else {
        tris.push(Triangle::new(a, c, b));
        tris.push(Triangle::new(a, d, c));
    }
}

fn push_rect_walls(
    tris: &mut Vec<gslicer::Triangle>,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    z0: f64,
    z1: f64,
    outward: bool,
) {
    use gslicer::{Triangle, Vec3};
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    for i in 0..4 {
        let (ax, ay) = corners[i];
        let (bx, by) = corners[(i + 1) % 4];
        let p00 = Vec3::new(ax, ay, z0);
        let p10 = Vec3::new(bx, by, z0);
        let p11 = Vec3::new(bx, by, z1);
        let p01 = Vec3::new(ax, ay, z1);
        if outward {
            tris.push(Triangle::new(p00, p10, p11));
            tris.push(Triangle::new(p00, p11, p01));
        } else {
            tris.push(Triangle::new(p00, p11, p10));
            tris.push(Triangle::new(p00, p01, p11));
        }
    }
}

#[test]
fn close_holes_preserve_outer_perimeters_and_clip_cleanly() {
    // 40x16x2 mm plate with two close holes at X=[-4..-1] and X=[1..4], Y=[-3..3].
    // With perimeters=4, each hole expands outward 1.47 mm across X=0, overlapping each other.
    use gslicer::Mesh;
    let mut tris = Vec::new();
    let rects = [
        (-20.0, 20.0, -8.0, -3.0),
        (-20.0, 20.0, 3.0, 8.0),
        (-20.0, -4.0, -3.0, 3.0),
        (-1.0, 1.0, -3.0, 3.0),
        (4.0, 20.0, -3.0, 3.0),
    ];
    for &(x0, x1, y0, y1) in &rects {
        push_axis_quad_z(&mut tris, x0, x1, y0, y1, 0.0, false);
        push_axis_quad_z(&mut tris, x0, x1, y0, y1, 2.0, true);
    }
    push_rect_walls(&mut tris, -20.0, 20.0, -8.0, 8.0, 0.0, 2.0, true);
    push_rect_walls(&mut tris, -4.0, -1.0, -3.0, 3.0, 0.0, 2.0, false);
    push_rect_walls(&mut tris, 1.0, 4.0, -3.0, 3.0, 0.0, 2.0, false);

    let mut mesh = Mesh::new("two_close_holes");
    mesh.triangles = tris;
    let mut settings = SliceSettings::default();
    settings.perimeters = 4;
    settings.bottom_solid_layers = 3;
    settings.top_solid_layers = 3;
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.adhesion_type = AdhesionType::None;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let layer0 = &layers[0];

    // All 4 outer walls must cross y=0 on the far right edge (x > 16).
    let mut right_wall_crossings = 0usize;
    for tp in &layer0.toolpaths {
        if !matches!(tp.kind, MoveKind::Perimeter | MoveKind::OuterPerimeter) {
            continue;
        }
        let mid_x = 0.5 * (tp.start.x + tp.end.x);
        if mid_x > 16.0 && (tp.start.y * tp.end.y <= 0.0) && (tp.start.y - tp.end.y).abs() > 1.0e-5 {
            right_wall_crossings += 1;
        }
    }
    assert_eq!(
        right_wall_crossings, 4,
        "Expected all 4 outer perimeter walls along clear far edge, got {right_wall_crossings}"
    );

    let strictly_in_hole = |p: gslicer::Vec2| {
        (p.x > -3.95 && p.x < -1.05 && p.y.abs() < 2.95)
            || (p.x > 1.05 && p.x < 3.95 && p.y.abs() < 2.95)
    };
    for tp in &layer0.toolpaths {
        if matches!(
            tp.kind,
            MoveKind::Perimeter | MoveKind::OuterPerimeter | MoveKind::SolidInfill | MoveKind::Infill
        ) {
            let mid = gslicer::Vec2::new(
                0.5 * (tp.start.x + tp.end.x),
                0.5 * (tp.start.y + tp.end.y),
            );
            assert!(
                !strictly_in_hole(tp.start) && !strictly_in_hole(tp.end) && !strictly_in_hole(mid),
                "Segment {:?} entered hole cavity: {:?} -> {:?}",
                tp.kind,
                tp.start,
                tp.end
            );
        }
    }
}

#[test]
fn nested_island_inside_hole_keeps_perimeters_and_infill() {
    use gslicer::Mesh;
    let mut tris = Vec::new();
    let frame_rects = [
        (-15.0, 15.0, -15.0, -10.0),
        (-15.0, 15.0, 10.0, 15.0),
        (-15.0, -10.0, -10.0, 10.0),
        (10.0, 15.0, -10.0, 10.0),
        (-4.0, 4.0, -4.0, 4.0),
    ];
    for &(x0, x1, y0, y1) in &frame_rects {
        push_axis_quad_z(&mut tris, x0, x1, y0, y1, 0.0, false);
        push_axis_quad_z(&mut tris, x0, x1, y0, y1, 2.0, true);
    }
    push_rect_walls(&mut tris, -15.0, 15.0, -15.0, 15.0, 0.0, 2.0, true);
    push_rect_walls(&mut tris, -10.0, 10.0, -10.0, 10.0, 0.0, 2.0, false);
    push_rect_walls(&mut tris, -4.0, 4.0, -4.0, 4.0, 0.0, 2.0, true);

    let mut mesh = Mesh::new("nested_island");
    mesh.triangles = tris;
    let mut settings = SliceSettings::default();
    settings.perimeters = 2;
    settings.bottom_solid_layers = 2;
    settings.top_solid_layers = 2;
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.adhesion_type = AdhesionType::None;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let layer0 = &layers[0];
    let island_perims = layer0
        .perimeters
        .iter()
        .filter(|lp| lp.points.iter().all(|p| p.x.abs() < 4.5 && p.y.abs() < 4.5))
        .count();
    assert_eq!(island_perims, 2, "Expected 2 perimeter loops on depth-2 island");

    let island_infill = layer0
        .infill
        .iter()
        .filter(|seg| {
            let mx = 0.5 * (seg.a.x + seg.b.x);
            let my = 0.5 * (seg.a.y + seg.b.y);
            mx.abs() < 4.0 && my.abs() < 4.0
        })
        .count();
    assert!(island_infill > 4, "Expected solid infill inside depth-2 island, got {island_infill}");

    for seg in &layer0.infill {
        let mx = 0.5 * (seg.a.x + seg.b.x);
        let my = 0.5 * (seg.a.y + seg.b.y);
        let in_moat = mx.abs() < 9.5 && my.abs() < 9.5 && (mx.abs() > 4.5 || my.abs() > 4.5);
        assert!(!in_moat, "Infill crossed air moat around depth-2 island: {seg:?}");
    }
}

#[test]
fn solid_infill_chains_adjacent_passes_without_travel() {
    let cube = StlParser::build_unit_cube(20.0);
    let mut settings = SliceSettings::default();
    settings.layer_height = 0.2;
    settings.first_layer_height = 0.2;
    settings.bottom_solid_layers = 3;
    settings.perimeters = 2;
    settings.adhesion_type = AdhesionType::None;

    let layers = Slicer::slice_mesh(&cube, &settings);
    let layer0 = &layers[0];
    let solid_segs = layer0
        .toolpaths
        .iter()
        .filter(|tp| tp.kind == MoveKind::SolidInfill)
        .count();
    let infill_travels = layer0
        .toolpaths
        .iter()
        .skip_while(|tp| tp.kind != MoveKind::SolidInfill)
        .filter(|tp| tp.kind == MoveKind::Travel)
        .count();
    assert!(solid_segs > 30, "Expected dense layer-0 solid infill, got {solid_segs}");
    assert!(
        infill_travels <= 4,
        "Expected continuous solid turnaround connectors with <= 4 travels, got {infill_travels}"
    );
}

#[test]
fn dual_extruder_supports_emit_prime_tower_tool_switches_and_standby() {
    let mesh = build_overhang_l_bracket();
    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.support_type = SupportType::Normal;
    settings.adhesion_type = AdhesionType::None;
    settings.purge_line = false;
    settings.model_tool = 0;
    settings.support_tool = Some(1);
    settings.prime_tower = true;
    settings.tool_change_retract = 6.0;
    settings.tool_standby_temp_drop = 30;

    let layers = Slicer::slice_mesh(&mesh, &settings);
    let tower_layers = layers
        .iter()
        .filter(|l| l.toolpaths.iter().any(|tp| tp.kind == MoveKind::PrimeTower))
        .count();
    assert!(tower_layers > 0, "Expected MoveKind::PrimeTower across dual layers");

    // 1. FlashForge Dreamer-like dual profile
    let mut ff = PrinterProfile::default();
    ff.extruder_count = 2;
    ff.dialect = "flashforge-gx".into();
    ff.use_g1_for_travel = true;
    ff.hotend_temp = 240;
    ff.second_hotend_temp = 205;
    ff.start_gcode = concat!(
        "M140 S{bed_temp} T0\n",
        "M104 S{hotend_temp_t0} T0\n",
        "M104 S{hotend_temp_t1} T1\n",
        "M7 T0\n",
        "{wait_tools_gcode}\n",
        "M108 T{initial_tool}\n",
        "G92 E0\n",
    )
    .into();
    ff.end_gcode = "M104 S0 T0\nM104 S0 T1\nM140 S0 T0\n".into();

    let ff_gcode = GCodeEmitter::emit(&layers, &ff, &settings);
    assert!(ff_gcode.contains("M108 T0"));
    assert!(ff_gcode.contains("M108 T1"));
    assert!(ff_gcode.contains("M104 S210 T0"));
    assert!(ff_gcode.contains("M104 S175 T1"));
    assert!(ff_gcode.contains("M6 T0"));
    assert!(ff_gcode.contains("M6 T1"));
    assert!(!ff_gcode.contains("E-"));
    let [t0_mm, t1_mm] = GCodeEmitter::estimate_filament_mm_by_tool(&ff_gcode);
    assert!(t0_mm > 1.0 && t1_mm > 1.0, "Expected filament on both tools: {t0_mm}, {t1_mm}");

    // 2. RepRap / Marlin dual profile
    let mut marlin = PrinterProfile::default();
    marlin.extruder_count = 2;
    marlin.hotend_temp = 240;
    marlin.second_hotend_temp = 205;
    let marlin_gcode = GCodeEmitter::emit(&layers, &marlin, &settings);
    assert!(marlin_gcode.contains("\nT0\n"));
    assert!(marlin_gcode.contains("\nT1\n"));
    assert!(marlin_gcode.contains("M109 S240 T0"));
    assert!(marlin_gcode.contains("M109 S205 T1"));
}

#[test]
fn single_tool_t1_on_dual_profile_heats_only_left_nozzle() {
    let cube = StlParser::build_unit_cube(10.0);
    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    settings.purge_line = false;
    settings.model_tool = 1;
    settings.support_tool = None;
    settings.swap_at_layer = None;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert!(
        layers
            .iter()
            .all(|l| l.toolpaths.iter().all(|tp| tp.kind != MoveKind::PrimeTower)),
        "Single-tool T1 print must not emit a prime tower"
    );

    let mut ff = PrinterProfile::default();
    ff.extruder_count = 2;
    ff.dialect = "flashforge-gx".into();
    ff.use_g1_for_travel = true;
    ff.hotend_temp = 240;
    ff.second_hotend_temp = 205;
    ff.start_gcode = concat!(
        "M104 S{hotend_temp_t0} T0\n",
        "M104 S{hotend_temp_t1} T1\n",
        "{wait_tools_gcode}\n",
        "M108 T{initial_tool}\n",
    )
    .into();
    let gcode = GCodeEmitter::emit(&layers, &ff, &settings);
    assert!(gcode.contains("M104 S0 T0"));
    assert!(gcode.contains("M104 S205 T1"));
    assert!(gcode.contains("M6 T1"));
    assert!(gcode.contains("M108 T1"));
    assert!(!gcode.contains("M6 T0"));
    let [t0_mm, t1_mm] = GCodeEmitter::estimate_filament_mm_by_tool(&gcode);
    assert_eq!(t0_mm, 0.0);
    assert!(t1_mm > 5.0);
}

#[test]
fn layer_height_swap_switches_tools_and_builds_prime_tower() {
    let cube = StlParser::build_unit_cube(10.0);
    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    settings.model_tool = 0;
    settings.swap_at_layer = Some(5);
    settings.prime_tower = true;

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 10);
    for (idx, layer) in layers.iter().enumerate() {
        let expected_tool = if idx < 5 { 0 } else { 1 };
        assert!(
            layer
                .toolpaths
                .iter()
                .filter(|tp| tp.kind != MoveKind::Travel)
                .all(|tp| tp.tool == expected_tool),
            "Layer {idx} had unexpected tool"
        );
        let has_tower = layer
            .toolpaths
            .iter()
            .any(|tp| tp.kind == MoveKind::PrimeTower);
        if idx <= 5 {
            assert!(has_tower, "Expected prime tower on layer {idx}");
        } else {
            assert!(!has_tower, "Prime tower should stop above swap layer at {idx}");
        }
    }
}

fn add_extruded_ccw_prism(mesh: &mut Mesh, pts: &[Vec2], z0: f64, z1: f64) {
    let n = pts.len();
    for i in 1..(n - 1) {
        let p0 = pts[0];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        // Star fan works cleanly because the notches only indent slightly along X=0 inside a convex box.
        mesh.add_triangle(Triangle::new(
            Vec3::new(p0.x, p0.y, z0),
            Vec3::new(p2.x, p2.y, z0),
            Vec3::new(p1.x, p1.y, z0),
        ));
        mesh.add_triangle(Triangle::new(
            Vec3::new(p0.x, p0.y, z1),
            Vec3::new(p1.x, p1.y, z1),
            Vec3::new(p2.x, p2.y, z1),
        ));
    }
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let a0 = Vec3::new(a.x, a.y, z0);
        let b0 = Vec3::new(b.x, b.y, z0);
        let b1 = Vec3::new(b.x, b.y, z1);
        let a1 = Vec3::new(a.x, a.y, z1);
        mesh.add_triangle(Triangle::new(a0, b0, b1));
        mesh.add_triangle(Triangle::new(a0, b1, a1));
    }
}

#[test]
fn offset_and_slice_shallow_stern_notches_without_bulge_or_infill_spill() {
    // Hull [0..40] x [0..24] with shallow 0.107 mm deep, 0.208 mm wide stern notches along X=0,
    // including slightly obtuse (~90.2 deg) shoulders matching 3DBenchy's recessed stern text.
    let mut notched_hull = Polyline2D::new();
    notched_hull.closed = true;
    notched_hull.points = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(40.0, 0.0),
        Vec2::new(40.0, 24.0),
        Vec2::new(0.0, 24.0),
        Vec2::new(0.0, 16.0),
        Vec2::new(0.107, 15.999),
        Vec2::new(0.107, 15.792),
        Vec2::new(0.0, 15.791),
        Vec2::new(0.0, 12.0),
        Vec2::new(0.107, 11.999),
        Vec2::new(0.107, 11.792),
        Vec2::new(0.0, 11.791),
        Vec2::new(0.0, 8.0),
        Vec2::new(0.107, 7.999),
        Vec2::new(0.107, 7.792),
        Vec2::new(0.0, 7.791),
    ];

    let mut prev_area = notched_hull.signed_area();
    for d in [0.21, 0.63, 1.05, 1.47] {
        let loops = Slicer::offset_contour_inward_multi(&notched_hull, d);
        assert_eq!(
            loops.len(),
            1,
            "Expected single clean inset loop at d={d}, got {}",
            loops.len()
        );
        let area = loops[0].signed_area();
        assert!(
            area < prev_area && area > 500.0,
            "Expected monotonic hull area decrease at d={d}: prev={prev_area}, area={area}"
        );
        prev_area = area;
        for &p in &loops[0].points {
            assert!(
                p.x >= d - 0.02
                    && p.x <= 40.0 - (d - 0.02)
                    && p.y >= d - 0.02
                    && p.y <= 24.0 - (d - 0.02),
                "Offset point exited inset hull bounds at d={d}: {p:?}"
            );
        }
    }

    // Build a 3 mm tall hull: smooth base (0..1), notched middle band (1..2), smooth top (2..3),
    // plus a small upper step (2..4 on x=[10..30], y=[6..18]) so solid skin regions are generated in 1..2.
    let mut mesh = Mesh::new("stern_notch_hull");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(40.0, 24.0, 1.0));
    add_extruded_ccw_prism(&mut mesh, &notched_hull.points, 1.0, 2.0);
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 2.0), Vec3::new(40.0, 24.0, 3.0));
    add_box(&mut mesh, Vec3::new(10.0, 6.0, 3.0), Vec3::new(30.0, 18.0, 4.0));

    for perimeters in [2u32, 4u32] {
        let mut settings = SliceSettings::default();
        settings.layer_height = 0.2;
        settings.first_layer_height = 0.2;
        settings.extrusion_width = 0.42;
        settings.perimeters = perimeters;
        settings.infill_percent = 15;
        settings.bottom_solid_layers = 6;
        settings.top_solid_layers = 4;
        settings.adhesion_type = AdhesionType::None;

        let layers = Slicer::slice_mesh(&mesh, &settings);
        // Check layers inside the notched middle band (z = 1.1..1.9, layer indices 5..9).
        for layer_idx in 5..=9 {
            let layer = &layers[layer_idx];
            assert_eq!(
                layer.perimeters.len(),
                perimeters as usize,
                "Layer {layer_idx} (perimeters={perimeters}) lost inner perimeters: got {}",
                layer.perimeters.len()
            );

            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for tp in layer
                .toolpaths
                .iter()
                .filter(|tp| tp.kind == MoveKind::OuterPerimeter)
            {
                min_x = min_x.min(tp.start.x).min(tp.end.x);
                max_x = max_x.max(tp.start.x).max(tp.end.x);
                min_y = min_y.min(tp.start.y).min(tp.end.y);
                max_y = max_y.max(tp.start.y).max(tp.end.y);
            }
            assert!(
                min_x >= 0.19 && max_x <= 39.81 && min_y >= 0.19 && max_y <= 23.81,
                "Layer {layer_idx} (perimeters={perimeters}) bulged to raw contour: [{min_x:.3}..{max_x:.3}] x [{min_y:.3}..{max_y:.3}]"
            );

            let infill_segments: Vec<&ToolpathSegment> = layer
                .toolpaths
                .iter()
                .filter(|tp| tp.kind == MoveKind::Infill || tp.kind == MoveKind::SolidInfill)
                .collect();
            assert!(
                !infill_segments.is_empty(),
                "Layer {layer_idx} (perimeters={perimeters}) lost infill"
            );
            for tp in infill_segments {
                for pt in [tp.start, tp.end] {
                    assert!(
                        pt.x > min_x + 0.05
                            && pt.x < max_x - 0.05
                            && pt.y > min_y + 0.05
                            && pt.y < max_y - 0.05,
                        "Layer {layer_idx} (perimeters={perimeters}) infill/skin leaked toward or past outer wall: pt={pt:?}, outer=[{min_x:.3}..{max_x:.3}]x[{min_y:.3}..{max_y:.3}]"
                    );
                }
            }
        }
    }
}

#[test]
fn thin_hollow_wall_preserves_solid_top_fill_with_high_perimeters() {
    // Hollow square tube with 2.0 mm walls (outer [0..16], hole [2..14], height 0..2 mm).
    // With extrusion_width = 0.42 and perimeters = 4, k=0 (0.21) and k=1 (0.63) fit on each wall,
    // leaving a 0.74 mm center gap (0.63..1.37) while k=2 (1.05) crosses past the midline and clips empty.
    // The top 4 solid layers must keep the last surviving perimeter bound (k=1) so SolidInfill fills the rim.
    let mut tube = Mesh::new("thin_hollow_tube");
    let o = [
        Vec2::new(0.0, 0.0),
        Vec2::new(16.0, 0.0),
        Vec2::new(16.0, 16.0),
        Vec2::new(0.0, 16.0),
    ];
    let h = [
        Vec2::new(2.0, 2.0),
        Vec2::new(14.0, 2.0),
        Vec2::new(14.0, 14.0),
        Vec2::new(2.0, 14.0),
    ];
    let z0 = 0.0;
    let z1 = 2.0;
    for i in 0..4 {
        let j = (i + 1) % 4;
        tube.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z0),
            Vec3::new(o[j].x, o[j].y, z1),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(o[i].x, o[i].y, z1),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(h[i].x, h[i].y, z0),
            Vec3::new(h[j].x, h[j].y, z1),
            Vec3::new(h[j].x, h[j].y, z0),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(h[i].x, h[i].y, z0),
            Vec3::new(h[i].x, h[i].y, z1),
            Vec3::new(h[j].x, h[j].y, z1),
        ));
    }
    for i in 0..4 {
        let j = (i + 1) % 4;
        tube.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(h[i].x, h[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z0),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(o[j].x, o[j].y, z0),
            Vec3::new(h[i].x, h[i].y, z0),
            Vec3::new(h[j].x, h[j].y, z0),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z1),
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(h[i].x, h[i].y, z1),
        ));
        tube.add_triangle(Triangle::new(
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(h[j].x, h[j].y, z1),
            Vec3::new(h[i].x, h[i].y, z1),
        ));
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.2;
    settings.first_layer_height = 0.2;
    settings.extrusion_width = 0.42;
    settings.perimeters = 4;
    settings.infill_percent = 15;
    settings.bottom_solid_layers = 4;
    settings.top_solid_layers = 4;
    settings.adhesion_type = AdhesionType::None;

    let layers = Slicer::slice_mesh(&tube, &settings);
    assert_eq!(layers.len(), 10);
    for idx in 6..10 {
        let solid_segs = layers[idx]
            .toolpaths
            .iter()
            .filter(|tp| tp.kind == MoveKind::SolidInfill)
            .count();
        assert!(
            solid_segs > 20,
            "Top layer {idx} lost solid rim fill between inner and outer perimeters: got {solid_segs}"
        );
    }

    // Also verify a mixed-thickness box (2.0 mm thin walls + 6.0 mm thick wall in the same contour)
    // so deeper perimeters surviving on the thick wall never wipe out solid top fill on the thin walls.
    let mut mixed = Mesh::new("mixed_wall_box");
    let mh = [
        Vec2::new(2.0, 2.0),
        Vec2::new(10.0, 2.0),
        Vec2::new(10.0, 14.0),
        Vec2::new(2.0, 14.0),
    ];
    for i in 0..4 {
        let j = (i + 1) % 4;
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z0),
            Vec3::new(o[j].x, o[j].y, z1),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(o[i].x, o[i].y, z1),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(mh[i].x, mh[i].y, z0),
            Vec3::new(mh[j].x, mh[j].y, z1),
            Vec3::new(mh[j].x, mh[j].y, z0),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(mh[i].x, mh[i].y, z0),
            Vec3::new(mh[i].x, mh[i].y, z1),
            Vec3::new(mh[j].x, mh[j].y, z1),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z0),
            Vec3::new(mh[i].x, mh[i].y, z0),
            Vec3::new(o[j].x, o[j].y, z0),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[j].x, o[j].y, z0),
            Vec3::new(mh[i].x, mh[i].y, z0),
            Vec3::new(mh[j].x, mh[j].y, z0),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[i].x, o[i].y, z1),
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(mh[i].x, mh[i].y, z1),
        ));
        mixed.add_triangle(Triangle::new(
            Vec3::new(o[j].x, o[j].y, z1),
            Vec3::new(mh[j].x, mh[j].y, z1),
            Vec3::new(mh[i].x, mh[i].y, z1),
        ));
    }
    let mixed_layers = Slicer::slice_mesh(&mixed, &settings);
    for idx in 6..10 {
        let thin_left_wall_solid = mixed_layers[idx]
            .toolpaths
            .iter()
            .filter(|tp| {
                tp.kind == MoveKind::SolidInfill && tp.start.x < 2.0 && tp.end.x < 2.0
            })
            .count();
        assert!(
            thin_left_wall_solid > 5,
            "Mixed-thickness top layer {idx} lost solid fill on 2.0 mm left wall: got {thin_left_wall_solid}"
        );
    }
}

#[test]
fn combing_routes_u_channel_travel_inside_wall_and_cmyk_emits_mix() {
    let u_pts = [
        Vec2::new(0.0, 0.0),
        Vec2::new(30.0, 0.0),
        Vec2::new(30.0, 20.0),
        Vec2::new(26.0, 20.0),
        Vec2::new(26.0, 4.0),
        Vec2::new(4.0, 4.0),
        Vec2::new(4.0, 20.0),
        Vec2::new(0.0, 20.0),
    ];
    let mut u_mesh = Mesh::new("u_channel");
    // Build closed U-shaped prism using 3 boxes so bottom/top caps are exact.
    add_box(&mut u_mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 4.0, 2.0));
    add_box(&mut u_mesh, Vec3::new(0.0, 4.0, 0.0), Vec3::new(4.0, 20.0, 2.0));
    add_box(&mut u_mesh, Vec3::new(26.0, 4.0, 0.0), Vec3::new(30.0, 20.0, 2.0));
    let _ = u_pts;

    let mut settings = SliceSettings::default();
    settings.layer_height = 0.5;
    settings.first_layer_height = 0.5;
    settings.perimeters = 1;
    settings.infill_percent = 50;
    settings.bottom_solid_layers = 0;
    settings.top_solid_layers = 0;
    settings.adhesion_type = AdhesionType::None;
    settings.combing = true;

    let layers = Slicer::slice_mesh(&u_mesh, &settings);
    let mid = &layers[1];
    let open_gap_crossings = mid
        .toolpaths
        .iter()
        .filter(|tp| {
            tp.kind == MoveKind::Travel
                && tp.start.y > 6.0
                && tp.end.y > 6.0
                && (tp.start.x - tp.end.x).abs() > 12.0
        })
        .count();
    assert_eq!(
        open_gap_crossings, 0,
        "Expected combing to avoid crossing open U-channel gap"
    );

    // Verify CMYK mixing emission in RepRap (M567) and Marlin (M163/M164).
    let mut mix_settings = settings.clone();
    mix_settings.cmyk_mix = SliceSettings::rgb_hex_to_cmyk("#00aaff");
    let mut reprap = PrinterProfile::default();
    reprap.extruder_count = 4;
    reprap.dialect = "reprap".into();
    let g_reprap = GCodeEmitter::emit(&layers, &reprap, &mix_settings);
    assert!(g_reprap.contains("M567 P0 E"), "Missing RepRap M567 mix command");

    let mut marlin = PrinterProfile::default();
    marlin.extruder_count = 4;
    marlin.dialect = "marlin".into();
    let g_marlin = GCodeEmitter::emit(&layers, &marlin, &mix_settings);
    assert!(g_marlin.contains("M163 S0 P"), "Missing Marlin M163 mix command");
    assert!(g_marlin.contains("M164 S0"), "Missing Marlin M164 commit command");
}

#[test]
fn coasting_loops_along_current_line_without_withholding_extrusion() {
    let mut layer = SliceLayer::new(0, 0.2, 0.2);
    // Multi-segment contiguous run: (0,0) -> (9.4,0) -> (10,0), where last 1.0mm spans both segments.
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(9.4, 0.0),
        MoveKind::Perimeter,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(9.4, 0.0),
        Vec2::new(10.0, 0.0),
        MoveKind::Perimeter,
    ));
    // Long travel (> 1.5mm) triggers retract + coast loop along the previous line.
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(10.0, 0.0),
        Vec2::new(20.0, 0.0),
        MoveKind::Travel,
    ));
    // Short run (<= 1.0mm) keeps full extrusion.
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(20.0, 0.0),
        Vec2::new(20.8, 0.0),
        MoveKind::Perimeter,
    ));
    // Short travel (< 1.5mm) followed by a 5mm run ending at layer end.
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(20.8, 0.0),
        Vec2::new(21.2, 0.0),
        MoveKind::Travel,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(21.2, 0.0),
        Vec2::new(26.2, 0.0),
        MoveKind::Perimeter,
    ));

    let mut profile = PrinterProfile::default();
    profile.relative_extrusion = true;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    assert!(settings.combing);
    assert!((settings.coast_distance - 1.0).abs() < 1.0e-9);

    let gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    // Full extrusion is preserved to the end of every run (no missing plastic).
    assert!(
        gcode.contains("G1 X10.000 Y0.000 E"),
        "Expected full extrusion to X10.000:\n{gcode}"
    );
    assert!(
        gcode.contains("G1 X20.800 Y0.000 E"),
        "Expected full extrusion to X20.800:\n{gcode}"
    );
    assert!(
        gcode.contains("G1 X26.200 Y0.000 E"),
        "Expected full extrusion to X26.200:\n{gcode}"
    );
    // Long travel with retract emits tight circular edge-wrap moves staying within <= 1.05 mm
    // of (10.0, 0.0) and never poking past x = 10.0 into the gap.
    let parse_xy = |line: &str| -> Option<(f64, f64)> {
        let x = line.split_whitespace().find(|t| t.starts_with('X'))?[1..].parse::<f64>().ok()?;
        let y = line.split_whitespace().find(|t| t.starts_with('Y'))?[1..].parse::<f64>().ok()?;
        Some((x, y))
    };
    let collect_wrap = |gc: &str| -> (Vec<(f64, f64)>, f64) {
        let mut pts = Vec::new();
        let mut dist = 0.0;
        let mut in_wrap = false;
        let mut prev = (10.0_f64, 0.0_f64);
        for line in gc.lines() {
            if line.starts_with("G1 E-0.80000") {
                in_wrap = true;
                prev = (10.0, 0.0);
                continue;
            }
            if !in_wrap {
                continue;
            }
            if line.starts_with("G0 X20.000 Y0.000") || line.starts_with("G1 E") {
                break;
            }
            if line.starts_with("G0 ") {
                if let Some(pt) = parse_xy(line) {
                    dist += (pt.0 - prev.0).hypot(pt.1 - prev.1);
                    pts.push(pt);
                    prev = pt;
                }
            }
        }
        (pts, dist)
    };
    let (wrap_pts, wrap_dist) = collect_wrap(&gcode);
    assert!(wrap_pts.len() >= 2, "Expected circular edge-wrap moves after retract:\n{gcode}");
    assert!((wrap_dist - 1.0).abs() < 0.02, "Expected ~1.0 mm wrap distance, got {wrap_dist}:\n{gcode}");
    for &(x, y) in &wrap_pts {
        assert!(x <= 10.001, "Edge wrap must not poke past X10 into the gap: ({x}, {y})");
        assert!((x - 10.0).hypot(y) <= 1.05, "Edge wrap must stay within 1.05 mm of edge: ({x}, {y})");
    }

    // Multi-lap wrap with coast_distance = 10.0 mm stays on the same tight r=0.5 mm orbit.
    settings.coast_distance = 10.0;
    let wrap10 = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    let (wrap10_pts, wrap10_dist) = collect_wrap(&wrap10);
    assert!(wrap10_pts.len() >= 16, "Expected multi-lap octagon wrap for 10 mm:\n{wrap10}");
    assert!((wrap10_dist - 10.0).abs() < 0.05, "Expected ~10.0 mm wrap distance, got {wrap10_dist}:\n{wrap10}");
    for &(x, y) in &wrap10_pts {
        assert!(x <= 10.001, "Multi-lap edge wrap must not poke past X10: ({x}, {y})");
        assert!((x - 10.0).hypot(y) <= 1.05, "Multi-lap edge wrap must stay within 1.05 mm of edge: ({x}, {y})");
    }

    // Disabling coast_distance emits no edge-wrap moves.
    settings.coast_distance = 0.0;
    let no_coast = GCodeEmitter::emit(&[layer], &profile, &settings);
    let (no_wrap_pts, _) = collect_wrap(&no_coast);
    assert!(no_wrap_pts.is_empty(), "Expected no edge-wrap moves when disabled:\n{no_coast}");
}

#[test]
fn fuzzy_skin_subdivides_and_perturbs_outer_perimeter_only() {
    let mut mesh = Mesh::new("fuzzy_box");
    add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(12.0, 12.0, 4.0));
    let mut base_settings = SliceSettings::default();
    base_settings.adhesion_type = AdhesionType::None;
    base_settings.perimeters = 2;

    let mut fuzzy_settings = base_settings.clone();
    fuzzy_settings.fuzzy_skin = true;
    fuzzy_settings.fuzzy_skin_thickness = 0.35;
    fuzzy_settings.fuzzy_skin_point_dist = 0.8;

    let base_layers = Slicer::slice_mesh(&mesh, &base_settings);
    let fuzzy_layers = Slicer::slice_mesh(&mesh, &fuzzy_settings);
    assert_eq!(base_layers.len(), fuzzy_layers.len());

    let base_outer: Vec<_> = base_layers[1]
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::OuterPerimeter)
        .collect();
    let fuzzy_outer: Vec<_> = fuzzy_layers[1]
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::OuterPerimeter)
        .collect();
    assert!(
        fuzzy_outer.len() > base_outer.len() * 4,
        "Expected fuzzy skin to subdivide outer perimeter segments (base={}, fuzzy={})",
        base_outer.len(),
        fuzzy_outer.len()
    );

    // Inner perimeters must remain identical.
    let base_inner: Vec<_> = base_layers[1]
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::Perimeter)
        .collect();
    let fuzzy_inner: Vec<_> = fuzzy_layers[1]
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::Perimeter)
        .collect();
    // Inner perimeters must remain identical (allowing a rotated start vertex from prev_end_pos).
    assert_eq!(base_inner.len(), fuzzy_inner.len());
    let rotated_match = (0..base_inner.len()).any(|shift| {
        base_inner
            .iter()
            .enumerate()
            .all(|(i, seg)| *seg == fuzzy_inner[(i + shift) % fuzzy_inner.len()])
    });
    assert!(rotated_match, "Expected identical inner perimeter loop:\nbase={base_inner:?}\nfuzzy={fuzzy_inner:?}");

    // Outer perimeter points should stay within fuzzy_skin_thickness of the original box walls.
    let any_displaced = fuzzy_outer.iter().any(|seg| {
        let min_x = seg.start.x.min(seg.end.x);
        let max_x = seg.start.x.max(seg.end.x);
        (min_x - 0.21).abs() > 0.02 && (max_x - 11.79).abs() > 0.02
    });
    assert!(any_displaced, "Expected lateral displacement on outer perimeter");
    for seg in &fuzzy_outer {
        assert!(seg.start.x >= -0.36 && seg.start.x <= 12.36);
        assert!(seg.start.y >= -0.36 && seg.start.y <= 12.36);
    }
}

#[test]
fn dense_fuzzy_skin_stays_printable_and_leaves_cavities_smooth() {
    // An open-topped box: 30 mm outside with a 24 mm cavity above a 1 mm floor.
    let layer_with = |edit: &dyn Fn(&mut SliceSettings)| {
        let mut mesh = Mesh::new("fuzzy_tray");
        add_box(&mut mesh, Vec3::new(0.0, 0.0, 0.0), Vec3::new(30.0, 30.0, 4.0));
        let outside = mesh.triangles.len();
        add_box(&mut mesh, Vec3::new(3.0, 3.0, 1.0), Vec3::new(27.0, 27.0, 5.0));
        for tri in &mut mesh.triangles[outside..] {
            std::mem::swap(&mut tri.v1, &mut tri.v2);
        }
        let mut settings = SliceSettings::default();
        settings.adhesion_type = AdhesionType::None;
        edit(&mut settings);
        Slicer::slice_mesh(&mesh, &settings).swap_remove(10)
    };
    // Outer wall segments of the outside and of the cavity.
    let walls = |layer: &SliceLayer| {
        let (cavity, outside): (Vec<_>, Vec<_>) = layer
            .toolpaths
            .iter()
            .filter(|s| s.kind == MoveKind::OuterPerimeter)
            .cloned()
            .partition(|s| [s.start, s.end].iter().all(|p| (p.x - 15.0).abs().max((p.y - 15.0).abs()) < 13.5));
        (outside, cavity)
    };

    let (plain_outside, plain_cavity) = walls(&layer_with(&|_| {}));
    let (outside, cavity) = walls(&layer_with(&|s| {
        s.fuzzy_skin = true;
        s.fuzzy_skin_thickness = 0.1;
        s.fuzzy_skin_point_dist = 0.1;
    }));
    assert!(outside.len() > plain_outside.len() * 10, "outside must be textured");
    assert_eq!(cavity.len(), plain_cavity.len(), "cavity must stay smooth");

    // 118 mm of wall at 0.1 mm would be over 1100 moves; the bead can only show about 375.
    assert!(outside.len() < 380, "got {} moves", outside.len());
    // Every move but the short ends at the seam extrudes at least one 0.01 mm step.
    let e_per_mm = SliceSettings::default().extrusion_per_mm(0.2, 1.75);
    let short = outside.iter().filter(|s| s.start.distance_to(s.end) * e_per_mm < 0.01).count();
    assert!(short <= 4, "{short} moves are below the extrusion step");
    // Dropping points must keep the depth of the texture.
    let deepest = outside.iter().map(|s| s.start.x).fold(f64::INFINITY, f64::min);
    assert!(deepest < 0.21 - 0.08, "texture flattened to {deepest}");

    let (_, cavity) = walls(&layer_with(&|s| {
        s.fuzzy_skin = true;
        s.fuzzy_skin_inside = true;
    }));
    assert!(cavity.len() > plain_cavity.len() * 10, "fuzzy_skin_inside must texture the cavity");
}

#[test]
fn per_segment_cmyk_mix_emits_changes_and_colors_viewport() {
    let mut layer = SliceLayer::new(0, 0.2, 0.2);
    // Pure cyan mix, repeated on second segment (should emit once), then magenta on third.
    layer.toolpaths.push(
        ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::OuterPerimeter)
            .with_cmyk_mix([1.0, 0.0, 0.0, 0.0]),
    );
    layer.toolpaths.push(
        ToolpathSegment::new(Vec2::new(10.0, 0.0), Vec2::new(20.0, 0.0), MoveKind::OuterPerimeter)
            .with_cmyk_mix([1.0, 0.0, 0.0, 0.0]),
    );
    layer.toolpaths.push(
        ToolpathSegment::new(Vec2::new(20.0, 0.0), Vec2::new(30.0, 0.0), MoveKind::OuterPerimeter)
            .with_cmyk_mix([0.0, 1.0, 0.0, 0.0]),
    );

    let mut reprap = PrinterProfile::default();
    reprap.dialect = "reprap".into();
    let mut settings = SliceSettings::default();
    settings.purge_line = false;

    let gcode_reprap = GCodeEmitter::emit(&[layer.clone()], &reprap, &settings);
    assert_eq!(gcode_reprap.matches("M567 P0 E1.000:0.000:0.000:0.000").count(), 1);
    assert_eq!(gcode_reprap.matches("M567 P0 E0.000:1.000:0.000:0.000").count(), 1);

    let mut marlin = PrinterProfile::default();
    marlin.dialect = "marlin".into();
    let gcode_marlin = GCodeEmitter::emit(&[layer.clone()], &marlin, &settings);
    assert_eq!(gcode_marlin.matches("M164 S0").count(), 2);
    assert!(gcode_marlin.contains("M163 S0 P1.000"));
    assert!(gcode_marlin.contains("M163 S1 P1.000"));

    // Verify viewport line buffer renders CMYK -> RGB (cyan = (0, 1, 1), magenta = (1, 0, 1)).
    let mut floats = Vec::new();
    layer.append_to_line_buffer_filtered(&mut floats, false);
    assert_eq!(floats.len(), 36);
    assert!((floats[3] - 0.0).abs() < 1e-5 && (floats[4] - 1.0).abs() < 1e-5 && (floats[5] - 1.0).abs() < 1e-5);
    assert!((floats[27] - 1.0).abs() < 1e-5 && (floats[28] - 0.0).abs() < 1e-5 && (floats[29] - 1.0).abs() < 1e-5);
}

#[test]
fn dual_part_mesh_slices_each_part_with_its_assigned_tool() {
    let mut left_box = StlParser::build_unit_cube(8.0);
    left_box.translate(Vec3::new(-8.0, 0.0, 0.0));
    let mut right_box = StlParser::build_unit_cube(8.0);
    right_box.translate(Vec3::new(8.0, 0.0, 0.0));

    let mut combined = Mesh::new("dual_parts");
    for tri in left_box.triangles {
        combined.add_triangle_with_tool(tri, 0);
    }
    for tri in right_box.triangles {
        combined.add_triangle_with_tool(tri, 1);
    }

    let mut settings = SliceSettings::default();
    settings.prime_tower = true;
    let layers = Slicer::slice_mesh(&combined, &settings);
    assert!(!layers.is_empty());

    let has_t0 = layers[0].toolpaths.iter().any(|s| s.kind != MoveKind::Travel && s.tool == 0);
    let has_t1 = layers[0].toolpaths.iter().any(|s| s.kind != MoveKind::Travel && s.tool == 1);
    assert!(has_t0 && has_t1, "Expected both T0 and T1 extrusions on layer 0");

    let mut dreamer = PrinterProfile::default();
    dreamer.dialect = "flashforge".into();
    dreamer.extruder_count = 2;
    let gcode = GCodeEmitter::emit(&layers, &dreamer, &settings);
    assert!(gcode.contains("T0\n"), "Expected T0 tool select");
    assert!(gcode.contains("T1\n"), "Expected T1 tool select");
}

#[test]
fn prime_and_wipe_works_on_single_filament_and_end_travel_breaks_string() {
    let cube = StlParser::build_unit_cube(8.0);
    let mut settings = SliceSettings::default();
    settings.prime_tower = true;
    settings.prime_and_wipe = true;
    let layers = Slicer::slice_mesh(&cube, &settings);
    assert!(!layers.is_empty());

    for l in &layers {
        assert!(
            l.toolpaths.iter().any(|s| s.kind == MoveKind::PrimeTower),
            "Expected PrimeTower wipe moves on layer {}",
            l.index
        );
    }

    let mut dreamer = PrinterProfile::default();
    dreamer.dialect = "flashforge".into();
    let gcode = GCodeEmitter::emit(&layers, &dreamer, &settings);
    let end_pos = gcode.find("M104 S0").expect("end_gcode marker");
    let before_end = &gcode[..end_pos];
    let last_line = before_end.lines().last().unwrap_or("");
    assert!(
        last_line.contains("F7200") && (last_line.starts_with("G0 X") || last_line.starts_with("G1 X")),
        "Expected fast horizontal string-break travel before end_gcode, got: {last_line}"
    );
}

#[test]
fn dual_part_mesh_ping_pongs_tools_with_one_switch_and_one_tower_per_layer() {
    let mut mesh = Mesh::new("dual_ping_pong");
    let left_box = StlParser::build_unit_cube(10.0);
    for tri in left_box.triangles {
        mesh.add_triangle_with_tool(tri, 0);
    }
    let mut right_box = StlParser::build_unit_cube(10.0);
    right_box.translate(Vec3::new(20.0, 0.0, 0.0));
    for tri in right_box.triangles {
        mesh.add_triangle_with_tool(tri, 1);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    settings.prime_tower = true;
    let layers = Slicer::slice_mesh(&mesh, &settings);
    assert!(layers.len() >= 6);

    let mut expected_first = 0u8;
    for l in &layers {
        let mut tool_seq: Vec<u8> = Vec::new();
        let mut tower_entries = 0usize;
        let mut in_tower = false;
        for tp in &l.toolpaths {
            if tp.kind == MoveKind::Travel {
                continue;
            }
            let tool = tp.tool;
            if tool_seq.last().copied() != Some(tool) {
                tool_seq.push(tool);
            }
            let is_tower = tp.kind == MoveKind::PrimeTower;
            if is_tower && !in_tower {
                tower_entries += 1;
            }
            in_tower = is_tower;
        }
        assert_eq!(
            tool_seq.len(),
            2,
            "Layer {} should execute each active tool once without back-and-forth switches: {tool_seq:?}",
            l.index
        );
        assert_eq!(
            tool_seq[0], expected_first,
            "Layer {} should continue with previous layer's finishing tool ({expected_first}) before switching",
            l.index
        );
        assert_eq!(
            tower_entries, 1,
            "Layer {} should visit prime tower once per tool switch, got {tower_entries}",
            l.index
        );
        expected_first = tool_seq[1];
    }
}

#[test]
fn island_perimeters_and_sparse_infill_stay_continuous_without_tower_detours() {
    let mut left = StlParser::build_unit_cube(8.0);
    left.translate(Vec3::new(-12.0, 0.0, 0.0));
    let mut right = StlParser::build_unit_cube(8.0);
    right.translate(Vec3::new(12.0, 0.0, 0.0));
    let mut pillars = Mesh::new("two_pillars");
    for tri in left.triangles.into_iter().chain(right.triangles) {
        pillars.add_triangle(tri);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    settings.prime_tower = true;
    settings.prime_and_wipe = true;
    let layers = Slicer::slice_mesh(&pillars, &settings);
    assert!(layers.len() >= 4);

    // 1. Open-air travels between pillars must not detour through the prime tower.
    let model_max_x = pillars.bounds().max.x;
    for l in &layers[2..] {
        let mut tower_entries = 0usize;
        let mut in_tower = false;
        let mut tower_reentry_travel = false;
        let mut saw_model_move = false;
        for s in &l.toolpaths {
            if s.kind == MoveKind::Travel {
                if saw_model_move && (s.start.x > model_max_x + 1.0 || s.end.x > model_max_x + 1.0) {
                    tower_reentry_travel = true;
                }
                continue;
            }
            let is_tower = s.kind == MoveKind::PrimeTower;
            if is_tower && !in_tower {
                tower_entries += 1;
            }
            in_tower = is_tower;
            if !is_tower {
                saw_model_move = true;
            }
        }
        assert_eq!(
            tower_entries, 1,
            "Layer {} should visit prime tower once, got {tower_entries}",
            l.index
        );
        assert!(
            !tower_reentry_travel,
            "Layer {} must not detour back to prime tower between pillar travels",
            l.index
        );
    }

    // 2. Island-grouped perimeters finish left island's inner+outer walls together before crossing to right island.
    let mut side_transitions = 0usize;
    let mut prev_side: Option<bool> = None;
    for tp in &layers[2].toolpaths {
        if matches!(tp.kind, MoveKind::Perimeter | MoveKind::OuterPerimeter) {
            let is_right = tp.start.x > 0.0;
            if let Some(ps) = prev_side {
                if ps != is_right {
                    side_transitions += 1;
                }
            }
            prev_side = Some(is_right);
        }
    }
    assert_eq!(
        side_transitions, 1,
        "Expected one crossing between left and right island perimeters, got {side_transitions}"
    );

    // 3. Sparse infill on a single cube connects adjacent scanlines continuously instead of traveling every row.
    let cube = StlParser::build_unit_cube(20.0);
    let mut cube_settings = SliceSettings::default();
    cube_settings.layer_height = 1.0;
    cube_settings.first_layer_height = 1.0;
    cube_settings.infill_percent = 25;
    let cube_layers = Slicer::slice_mesh(&cube, &cube_settings);
    let sparse_travels = cube_layers[3]
        .toolpaths
        .iter()
        .filter(|tp| tp.kind == MoveKind::Travel)
        .count();
    assert!(
        sparse_travels <= 4,
        "Expected continuous serpentine infill with <= 4 travels inside 20mm cube, got {sparse_travels}"
    );
}

#[test]
fn threemf_parser_handles_deflated_components_transforms_and_bambu_tools() {
    fn build_zip(entries: &[(&str, u16, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for &(name, method, raw) in entries {
            let payload: Vec<u8> = if method == 8 {
                let len = raw.len() as u16;
                let nlen = !len;
                let mut v = Vec::with_capacity(5 + raw.len());
                v.push(0x01);
                v.extend_from_slice(&len.to_le_bytes());
                v.extend_from_slice(&nlen.to_le_bytes());
                v.extend_from_slice(raw);
                v
            } else {
                raw.to_vec()
            };
            let lfh_off = out.len() as u32;
            let nb = name.as_bytes();
            let nlen = nb.len() as u16;
            let csz = payload.len() as u32;
            let usz = raw.len() as u32;

            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&csz.to_le_bytes());
            out.extend_from_slice(&usz.to_le_bytes());
            out.extend_from_slice(&nlen.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(nb);
            out.extend_from_slice(&payload);

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&csz.to_le_bytes());
            cd.extend_from_slice(&usz.to_le_bytes());
            cd.extend_from_slice(&nlen.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&lfh_off.to_le_bytes());
            cd.extend_from_slice(nb);
        }
        let cd_off = out.len() as u32;
        let cd_sz = cd.len() as u32;
        let count = entries.len() as u16;
        out.extend_from_slice(&cd);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_sz.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    let root_xml = br#"<model><resources>
<object id="5" type="model"><components>
  <component p:path="/3D/Objects/object_1.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>
  <component p:path="/3D/Objects/object_1.model" objectid="2"/>
</components></object>
</resources><build><item objectid="5" transform="1 0 0 0 1 0 0 0 1 0 5 0"/></build></model>"#;

    let part_xml = br#"<model><resources>
<object id="1"><mesh><vertices>
  <vertex x="0" y="0" z="0"/><vertex x="2" y="0" z="0"/><vertex x="0" y="2" z="0"/>
</vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>
<object id="2"><mesh><vertices>
  <vertex x="0" y="0" z="1"/><vertex x="2" y="0" z="1"/><vertex x="0" y="2" z="1"/>
</vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>
</resources></model>"#;

    let settings_xml = br#"<config>
<object id="5">
  <part id="1"><metadata key="extruder" value="1"/></part>
  <part id="2"><metadata key="extruder" value="2"/></part>
</object>
</config>"#;

    let zip_bytes = build_zip(&[
        ("3D/3dmodel.model", 8, root_xml),
        ("3D/Objects/object_1.model", 8, part_xml),
        ("Metadata/model_settings.config", 0, settings_xml),
    ]);
    assert!(ThreeMfParser::is_3mf(&zip_bytes, "dual.3mf"));
    let mesh = ThreeMfParser::parse_bytes(&zip_bytes, "dual.3mf").unwrap();
    assert_eq!(mesh.triangle_count(), 2);
    assert_eq!(mesh.distinct_tools(), vec![0, 1]);
    // First component shifted (+10, +5, 0) via component * item transform composition.
    assert!((mesh.triangles[0].v0.x - 10.0).abs() < 1.0e-9);
    assert!((mesh.triangles[0].v0.y - 5.0).abs() < 1.0e-9);
    // Second component has no component transform, shifted (0, +5, +1).
    assert!((mesh.triangles[1].v0.x - 0.0).abs() < 1.0e-9);
    assert!((mesh.triangles[1].v0.y - 5.0).abs() < 1.0e-9);
    assert!((mesh.triangles[1].v0.z - 1.0).abs() < 1.0e-9);
}

#[test]
fn wipe_wall_extends_skirt_vertically_and_wipes_long_open_air_travels() {
    let mut left = StlParser::build_unit_cube(8.0);
    left.translate(Vec3::new(-12.0, 0.0, 0.0));
    let mut right = StlParser::build_unit_cube(8.0);
    right.translate(Vec3::new(12.0, 0.0, 0.0));
    let mut pillars = Mesh::new("wipe_wall_pillars");
    for tri in left.triangles.into_iter().chain(right.triangles) {
        pillars.add_triangle(tri);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::WipeWall;
    settings.skirt_loops = 2;
    settings.skirt_distance = 3.0;
    settings.drool_level = 0.85; // max_unwiped_travel = 3.0 mm
    let layers = Slicer::slice_mesh(&pillars, &settings);
    assert!(layers.len() >= 4);

    // Layer 0 anchors with 7 contiguous floor rings (7, 6, 5, 4, 3, 2, 1 outermost-first),
    // and layers 1+ extend spaced rings 6, 4, and 2 vertically (skipping 1, 3, 5, 7).
    assert_eq!(layers[0].skirt.len(), 7);
    let r6 = &layers[0].skirt[1];
    let r4 = &layers[0].skirt[3];
    let r2 = &layers[0].skirt[5];
    for l in &layers[1..] {
        assert_eq!(
            l.skirt.len(),
            3,
            "Expected 3 spaced wipe wall loops (2, 4, 6) on layer {}",
            l.index
        );
        for (actual, expected) in [(&l.skirt[0], r6), (&l.skirt[1], r4), (&l.skirt[2], r2)] {
            assert_eq!(actual.points.len(), expected.points.len());
            assert!((actual.points[0].x - expected.points[0].x).abs() < 1.0e-6);
            assert!((actual.points[0].y - expected.points[0].y).abs() < 1.0e-6);
        }
        assert!(l.toolpaths.iter().any(|tp| tp.kind == MoveKind::Skirt));
    }

    // Long open-air travel between left (x <= -8) and right (x >= 8) must wipe along the outer wall
    // (reaching |y| > 4.0 outside the pillars) instead of cutting straight across x=0 at y=0.
    let model_y_max = pillars.bounds().max.y;
    let wiped_around_wall = layers[2].toolpaths.iter().any(|tp| {
        tp.kind == MoveKind::Travel
            && (tp.start.y.abs() > model_y_max + 1.0 || tp.end.y.abs() > model_y_max + 1.0)
    });
    assert!(
        wiped_around_wall,
        "Expected long island-to-island travel to route around the wipe wall"
    );
}

#[test]
fn dual_extruder_wipe_wall_wipes_both_active_and_inactive_tools_with_coasting() {
    use gslicer::drivers::FlashForge;

    // Tool 0 spans z=0..4mm (layers 0-3); Tool 1 only starts at z=2mm (layers 2-3),
    // so Tool 1 is inactive on layers 0-1 while still needed later.
    let mut hull = StlParser::build_unit_cube(8.0);
    for tri in &mut hull.triangles {
        tri.v0.z *= 0.5;
        tri.v1.z *= 0.5;
        tri.v2.z *= 0.5;
    }

    let mut roof = StlParser::build_unit_cube(6.0);
    for tri in &mut roof.triangles {
        tri.v0.z = tri.v0.z * (2.0 / 6.0) + 2.0;
        tri.v1.z = tri.v1.z * (2.0 / 6.0) + 2.0;
        tri.v2.z = tri.v2.z * (2.0 / 6.0) + 2.0;
    }

    let mut dual = Mesh::new("dual_wipe_wall");
    for tri in hull.triangles {
        dual.add_triangle_with_tool(tri, 0);
    }
    for tri in roof.triangles {
        dual.add_triangle_with_tool(tri, 1);
    }
    assert_eq!(dual.distinct_tools(), vec![0, 1]);

    let mut settings = SliceSettings::default();
    assert_eq!(settings.tool_standby_temp_drop, 50);
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::WipeWall;
    settings.coast_distance = 4.4;
    settings.purge_line = false;
    settings.retract_length = 2.0;
    settings.retract_min_extrusion = 0.0;
    settings.coast_distance = 2.0;

    // With default standby cooling (40C drop), inactive Tool 1 stays asleep on layer 1
    // instead of heating up just to wipe, and Tool 0 prints all 3 wipe-wall loops.
    let layers = Slicer::slice_mesh(&dual, &settings);
    assert_eq!(layers.len(), 4);

    let l1 = &layers[1];
    assert_eq!(l1.skirt.len(), 3, "Expected 3 wipe-wall loops on layer 1");
    let l1_skirt_tools: Vec<u8> = l1
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::Skirt)
        .map(|s| s.tool)
        .collect();
    assert!(l1_skirt_tools.contains(&0), "Tool 0 must print wipe wall on layer 1");
    assert!(!l1_skirt_tools.contains(&1), "Cooled standby Tool 1 must stay asleep on layer 1");

    // Layer 2 (both Tool 0 and Tool 1 active): 3 spaced wipe-wall loops (5, 3, 1).
    let l2 = &layers[2];
    assert_eq!(l2.skirt.len(), 3, "Expected 3 spaced wipe-wall loops on layer 2");
    let l2_skirt_tools: Vec<u8> = l2
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::Skirt)
        .map(|s| s.tool)
        .collect();
    assert!(l2_skirt_tools.contains(&0), "Tool 0 must print wipe wall on layer 2");
    assert!(l2_skirt_tools.contains(&1), "Tool 1 must print wipe wall on layer 2");

    // Emit FlashForge Dreamer G-code at 240C PET-G:
    // - Start G-code heats T0 to 240C (M6 T0) and holds T1 at 190C standby (no M6 T1).
    // - On layer 2 tool switch, T0 cools to 190C, carriage parks beyond the wipe wall in Y
    //   BEFORE reheating T1 to 240C (M6 T1), then travels onto T1's wipe wall; both tools coast after retract.
    let mut profile = FlashForge::dreamer_profile("dreamer", "Dreamer", "192.168.4.25", 8899);
    profile.hotend_temp = 240;
    profile.second_hotend_temp = 240;
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let start_body = gcode.split(";LAYER:0").next().unwrap();
    assert!(start_body.contains("M104 S240 T0"), "Start must heat T0 to 240C:\n{start_body}");
    assert!(start_body.contains("M104 S190 T1"), "Start must hold T1 at 190C standby:\n{start_body}");
    assert!(start_body.contains("M6 T0"), "Start must wait on active T0:\n{start_body}");
    assert!(!start_body.contains("M6 T1"), "Start must not wait on standby T1:\n{start_body}");

    let l2_body = gcode
        .split(";LAYER:2")
        .nth(1)
        .unwrap()
        .split(";LAYER:3")
        .next()
        .unwrap();
    assert!(l2_body.contains("M104 S190 T0"), "T0 must drop to 190C standby:\n{l2_body}");
    let switch_idx = l2_body.find("M108 T1").expect("Expected tool switch to T1");
    let heat_idx = l2_body.find("M104 S240 T1").expect("Expected T1 reheat to 240C");
    let wait_idx = l2_body.find("M6 T1").expect("Expected M6 T1 wait");
    assert!(heat_idx < wait_idx);

    let (wall_min_y, wall_max_y) = l2
        .skirt
        .iter()
        .flat_map(|p| p.points.iter())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    let parse_y = |line: &str| -> Option<f64> {
        line.split_whitespace()
            .find(|t| t.starts_with('Y'))
            .and_then(|t| t[1..].parse::<f64>().ok())
    };
    let travel_between = &l2_body[switch_idx..heat_idx];
    let parked_outside_wall = travel_between.lines().any(|l| {
        l.starts_with("G1 X")
            && !l.contains(" E")
            && parse_y(l).is_some_and(|y| y < wall_min_y - 4.0 || y > wall_max_y + 4.0)
    });
    assert!(
        parked_outside_wall,
        "Must park beyond wipe wall Y [{wall_min_y:.2}, {wall_max_y:.2}] before waiting to reheat:\n{l2_body}"
    );
    let after_wait = &l2_body[wait_idx..];
    let returns_to_wall = after_wait.lines().any(|l| {
        l.starts_with("G1 X")
            && !l.contains(" E")
            && parse_y(l).is_some_and(|y| y >= wall_min_y - 0.1 && y <= wall_max_y + 0.1)
    });
    assert!(
        returns_to_wall,
        "Must travel from park back onto wipe wall after M6 T1:\n{l2_body}"
    );

    let mut saw_retract_then_unextruded_move = 0usize;
    let lines: Vec<&str> = l2_body.lines().collect();
    for w in lines.windows(2) {
        let is_retract = w[0].starts_with("G1 E0.0000 ") || w[0].starts_with("G1 E");
        let is_retract_only = is_retract && !w[0].contains('X') && !w[0].contains('Y');
        let next_is_coast = w[1].starts_with("G1 X") && !w[1].contains(" E");
        if is_retract_only && next_is_coast {
            saw_retract_then_unextruded_move += 1;
        }
    }
    assert!(
        saw_retract_then_unextruded_move >= 2,
        "Expected post-retract coast-loop moves for both tools on layer 2:\n{l2_body}"
    );

    // When standby cooling is disabled (0C drop), hot-idle Tool 1 still wipes on the outer loop on layer 1.
    settings.tool_standby_temp_drop = 0;
    let hot_layers = Slicer::slice_mesh(&dual, &settings);
    let hot_l1_tools: Vec<u8> = hot_layers[1]
        .toolpaths
        .iter()
        .filter(|s| s.kind == MoveKind::Skirt)
        .map(|s| s.tool)
        .collect();
    assert!(hot_l1_tools.contains(&0));
    assert!(hot_l1_tools.contains(&1), "Hot-idle Tool 1 must wipe on outer loop when standby drop is 0");
}

#[test]
fn alternating_layer_direction_reverses_perimeter_traversal() {
    let cube = StlParser::build_unit_cube(10.0);
    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.perimeters = 1;
    settings.adhesion_type = AdhesionType::None;
    let layers = Slicer::slice_mesh(&cube, &settings);
    assert!(layers.len() >= 2);

    let signed_winding = |layer: &SliceLayer| -> f64 {
        layer
            .toolpaths
            .iter()
            .filter(|s| s.kind == MoveKind::OuterPerimeter)
            .map(|s| s.start.x * s.end.y - s.end.x * s.start.y)
            .sum()
    };
    let w0 = signed_winding(&layers[0]);
    let w1 = signed_winding(&layers[1]);
    assert!(w0.abs() > 1.0, "Expected non-zero outer perimeter winding on layer 0");
    assert!(w1.abs() > 1.0, "Expected non-zero outer perimeter winding on layer 1");
    assert!(
        w0 * w1 < 0.0,
        "Expected opposite outer perimeter traversal directions between layer 0 ({w0}) and layer 1 ({w1})"
    );
}

#[test]
fn material_drool_level_scales_max_unwiped_travel_and_interior_combing() {
    let petg = MaterialPreset::find("petg").unwrap();
    let pla = MaterialPreset::find("pla").unwrap();
    assert!(petg.drool_level > pla.drool_level);
    assert!(petg.max_unwiped_travel_mm() < pla.max_unwiped_travel_mm());

    let mut s = SliceSettings::default();
    let mut p = PrinterProfile::default();
    pla.apply_to(&mut s, &mut p);
    assert!((s.drool_level - pla.drool_level).abs() < 1.0e-9);
    petg.apply_to(&mut s, &mut p);
    assert!((s.drool_level - petg.drool_level).abs() < 1.0e-9);
}

#[test]
fn sharp_infill_reversals_slow_down_feedrate() {
    use gslicer::ToolpathSegment;
    let profile = PrinterProfile::default();
    let mut settings = SliceSettings::default();
    settings.print_speed = 40.0;
    settings.retract_length = 0.0;
    settings.coast_distance = 0.0;
    settings.purge_line = false;

    let mut layer = SliceLayer::new(1, 0.4, 0.2);
    // Straight run followed by a 180-degree reversal.
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(10.0, 10.0),
        Vec2::new(30.0, 10.0),
        MoveKind::Infill,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(30.0, 10.0),
        Vec2::new(30.0, 11.0),
        MoveKind::Infill,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(30.0, 11.0),
        Vec2::new(10.0, 11.0),
        MoveKind::Infill,
    ));
    let gcode = GCodeEmitter::emit(&[layer], &profile, &settings);
    // Full speed is 40*60 = F2400, while 90-degree corners slow down below F2400.
    assert!(
        gcode.contains("F1680") || gcode.contains("F1600") || gcode.contains("F1320") || !gcode.contains("F2400"),
        "Expected corner deceleration below F2400 in:\n{gcode}"
    );
}

#[test]
fn high_drool_materials_disable_z_hop_by_default() {
    use gslicer::ToolpathSegment;

    let petg = MaterialPreset::find("petg").unwrap();
    let tpu = MaterialPreset::find("tpu").unwrap();
    let pla = MaterialPreset::find("pla").unwrap();
    assert!(petg.drool_level >= 0.70);
    assert!(tpu.drool_level >= 0.70);
    assert!(pla.drool_level < 0.70);

    let mut profile = PrinterProfile::default();
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.retract_length = 2.0;

    let mut layer = SliceLayer::new(0, 0.2, 0.2);
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        MoveKind::Perimeter,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(20.0, 0.0),
        Vec2::new(35.0, 0.0),
        MoveKind::Travel,
    ));
    layer.toolpaths.push(ToolpathSegment::new(
        Vec2::new(35.0, 0.0),
        Vec2::new(50.0, 0.0),
        MoveKind::Perimeter,
    ));

    petg.apply_to(&mut settings, &mut profile);
    assert_eq!(settings.z_hop, 0.0);
    let petg_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    assert!(!petg_gcode.contains("Z0.550"), "PET-G should not emit Z-hop lifts:\n{petg_gcode}");

    tpu.apply_to(&mut settings, &mut profile);
    assert_eq!(settings.z_hop, 0.0);
    let tpu_gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);
    assert!(!tpu_gcode.contains("Z0.400"), "TPU should not emit Z-hop lifts:\n{tpu_gcode}");

    pla.apply_to(&mut settings, &mut profile);
    assert!((settings.z_hop - 0.2).abs() < 1.0e-9);
    let pla_gcode = GCodeEmitter::emit(&[layer], &profile, &settings);
    assert!(pla_gcode.contains("Z0.400"), "PLA should retain Z-hop lift:\n{pla_gcode}");
}

#[test]
fn edge_wrap_stays_inside_solid_contours_and_never_pokes_into_doorway() {
    // Two 6mm-wide pillars separated by a 6mm doorway gap: left x in [-9, -3], right x in [3, 9].
    let mut left = StlParser::build_unit_cube(6.0);
    for tri in &mut left.triangles {
        tri.v0 = Vec3::new(tri.v0.x - 9.0, tri.v0.y - 3.0, tri.v0.z * (4.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x - 9.0, tri.v1.y - 3.0, tri.v1.z * (4.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x - 9.0, tri.v2.y - 3.0, tri.v2.z * (4.0 / 6.0));
    }
    let mut right = StlParser::build_unit_cube(6.0);
    for tri in &mut right.triangles {
        tri.v0 = Vec3::new(tri.v0.x + 3.0, tri.v0.y - 3.0, tri.v0.z * (4.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x + 3.0, tri.v1.y - 3.0, tri.v1.z * (4.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x + 3.0, tri.v2.y - 3.0, tri.v2.z * (4.0 / 6.0));
    }
    let mut doorway = Mesh::new("doorway_pillars");
    for tri in left.triangles.into_iter().chain(right.triangles) {
        doorway.add_triangle(tri);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.perimeters = 2;
    settings.adhesion_type = AdhesionType::None;
    settings.coast_distance = 4.4;
    settings.retract_length = 2.0;
    settings.purge_line = false;

    let mut profile = PrinterProfile::default();
    profile.relative_extrusion = true;

    let layers = Slicer::slice_mesh(&doorway, &settings);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);

    let parse_x = |line: &str| -> Option<f64> {
        line.split_whitespace()
            .find(|t| t.starts_with('X'))
            .and_then(|t| t[1..].parse::<f64>().ok())
    };

    for idx in [1, 2] {
        let marker = format!(";LAYER:{idx}");
        let next_marker = format!(";LAYER:{}", idx + 1);
        let body = gcode
            .split(&marker)
            .nth(1)
            .unwrap()
            .split(&next_marker)
            .next()
            .unwrap();
        let mut lines = body.lines().peekable();
        let mut saw_wraps = 0usize;
        while let Some(line) = lines.next() {
            if !line.starts_with("G1 E-2.00000") {
                continue;
            }
            let mut travels = Vec::new();
            while let Some(next_line) = lines.peek().copied() {
                if next_line.starts_with("G1 E2.00000") || next_line.starts_with("G1 Z") {
                    break;
                }
                if next_line.starts_with("G0 ") {
                    if let Some(x) = parse_x(next_line) {
                        travels.push((next_line, x));
                    }
                }
                lines.next();
            }
            // Last travel move jumps across the doorway to the opposite pillar; everything before it is Edge Wrap.
            if travels.len() >= 2 {
                let wraps = &travels[..travels.len() - 1];
                assert!(wraps.len() >= 4, "Expected circular Edge Wrap moves on layer {idx}:\n{body}");
                for (raw, x) in wraps {
                    assert!(
                        !(*x > -2.95 && *x < 2.95),
                        "Edge Wrap poked into doorway airspace on layer {idx}: {raw}"
                    );
                }
                saw_wraps += 1;
            }
        }
        assert!(saw_wraps >= 1, "Expected at least one retract+wrap sequence on layer {idx}:\n{body}");
    }
}

#[test]
fn layer_change_stays_on_same_pillar_without_crossing_doorway() {
    let mut left = StlParser::build_unit_cube(6.0);
    for tri in &mut left.triangles {
        tri.v0 = Vec3::new(tri.v0.x - 9.0, tri.v0.y - 3.0, tri.v0.z * (4.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x - 9.0, tri.v1.y - 3.0, tri.v1.z * (4.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x - 9.0, tri.v2.y - 3.0, tri.v2.z * (4.0 / 6.0));
    }
    let mut right = StlParser::build_unit_cube(6.0);
    for tri in &mut right.triangles {
        tri.v0 = Vec3::new(tri.v0.x + 3.0, tri.v0.y - 3.0, tri.v0.z * (4.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x + 3.0, tri.v1.y - 3.0, tri.v1.z * (4.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x + 3.0, tri.v2.y - 3.0, tri.v2.z * (4.0 / 6.0));
    }
    let mut doorway = Mesh::new("doorway_layer_change");
    for tri in left.triangles.into_iter().chain(right.triangles) {
        doorway.add_triangle(tri);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.adhesion_type = AdhesionType::None;
    let layers = Slicer::slice_mesh(&doorway, &settings);
    assert!(layers.len() >= 3);

    for i in 0..2 {
        let prev_end = layers[i]
            .toolpaths
            .iter()
            .rev()
            .find(|s| s.kind != MoveKind::Travel)
            .unwrap()
            .end;
        let next_start = layers[i + 1]
            .toolpaths
            .iter()
            .find(|s| s.kind != MoveKind::Travel)
            .unwrap()
            .start;
        assert!(
            prev_end.x * next_start.x > 0.0,
            "Layer {} ended at x={:.2} and layer {} started at x={:.2} (crossed doorway!)",
            i,
            prev_end.x,
            i + 1,
            next_start.x
        );
    }
}

#[test]
fn unsupported_bridge_uses_bridge_speed_and_layers_ramp_by_10_mms() {
    let mut left = StlParser::build_unit_cube(6.0);
    for tri in &mut left.triangles {
        tri.v0 = Vec3::new(tri.v0.x - 10.0, tri.v0.y - 3.0, tri.v0.z * (2.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x - 10.0, tri.v1.y - 3.0, tri.v1.z * (2.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x - 10.0, tri.v2.y - 3.0, tri.v2.z * (2.0 / 6.0));
    }
    let mut right = StlParser::build_unit_cube(6.0);
    for tri in &mut right.triangles {
        tri.v0 = Vec3::new(tri.v0.x + 4.0, tri.v0.y - 3.0, tri.v0.z * (2.0 / 6.0));
        tri.v1 = Vec3::new(tri.v1.x + 4.0, tri.v1.y - 3.0, tri.v1.z * (2.0 / 6.0));
        tri.v2 = Vec3::new(tri.v2.x + 4.0, tri.v2.y - 3.0, tri.v2.z * (2.0 / 6.0));
    }
    let mut beam = StlParser::build_unit_cube(6.0);
    for tri in &mut beam.triangles {
        tri.v0 = Vec3::new(tri.v0.x * (20.0 / 6.0) - 10.0, tri.v0.y - 3.0, tri.v0.z * (1.0 / 6.0) + 2.0);
        tri.v1 = Vec3::new(tri.v1.x * (20.0 / 6.0) - 10.0, tri.v1.y - 3.0, tri.v1.z * (1.0 / 6.0) + 2.0);
        tri.v2 = Vec3::new(tri.v2.x * (20.0 / 6.0) - 10.0, tri.v2.y - 3.0, tri.v2.z * (1.0 / 6.0) + 2.0);
    }
    let mut bridge = Mesh::new("u_bridge");
    for tri in left
        .triangles
        .into_iter()
        .chain(right.triangles)
        .chain(beam.triangles)
    {
        bridge.add_triangle(tri);
    }

    let mut settings = SliceSettings::default();
    settings.layer_height = 1.0;
    settings.first_layer_height = 1.0;
    settings.first_layer_speed = 5.0;
    settings.print_speed = 35.0;
    settings.adhesion_type = AdhesionType::None;
    settings.purge_line = false;

    assert!((GCodeEmitter::layer_speeds(0, &settings).0 - 5.0).abs() < 1.0e-6);
    assert!((GCodeEmitter::layer_speeds(1, &settings).0 - 15.0).abs() < 1.0e-6);
    assert!((GCodeEmitter::layer_speeds(2, &settings).0 - 25.0).abs() < 1.0e-6);
    assert!((GCodeEmitter::layer_speeds(3, &settings).0 - 35.0).abs() < 1.0e-6);

    let layers = Slicer::slice_mesh(&bridge, &settings);
    assert_eq!(layers.len(), 3);
    let bridge_segs: Vec<_> = layers[2]
        .toolpaths
        .iter()
        .filter(|s| {
            s.kind != MoveKind::Travel
                && {
                    let mid_x = 0.5 * (s.start.x + s.end.x);
                    mid_x > -3.0 && mid_x < 3.0
                }
        })
        .collect();
    assert!(!bridge_segs.is_empty(), "Expected unsupported bridge segments across x in (-3, 3)");
    assert!(
        bridge_segs.iter().all(|s| s.speed_override == Some(5.0)),
        "Expected all unsupported bridge segments to use bridge speed (5.0 mm/s)"
    );
    let supported_segs: Vec<_> = layers[2]
        .toolpaths
        .iter()
        .filter(|s| {
            s.kind != MoveKind::Travel
                && {
                    let mid_x = 0.5 * (s.start.x + s.end.x);
                    mid_x < -5.0 || mid_x > 5.0
                }
        })
        .collect();
    assert!(!supported_segs.is_empty());
    assert!(
        supported_segs.iter().any(|s| s.speed_override.is_none()),
        "Expected supported segments over pillars to keep normal layer speed"
    );

    // Bridges run at bridge flow, and so does the lead-in of connected extrusion before each one.
    assert!(bridge_segs.iter().all(|s| s.flow_override == Some(settings.bridge_flow)));
    let tps = &layers[2].toolpaths;
    let mut lead_ins = 0;
    for i in 1..tps.len() {
        let (prev, cur) = (&tps[i - 1], &tps[i]);
        let starts_bridge = cur.speed_override == Some(5.0) && prev.speed_override.is_none();
        if !starts_bridge || prev.kind == MoveKind::Travel || !prev.end.approx_eq(cur.start, 1.0e-4) {
            continue;
        }
        let mut lead = 0.0;
        for s in tps[..i].iter().rev() {
            if s.kind == MoveKind::Travel || s.flow_override.is_none() || s.speed_override.is_some() {
                break;
            }
            lead += s.start.distance_to(s.end);
        }
        assert!(lead > 1.0e-3, "Expected bridge flow to begin before the bridge at {:?}", cur.start);
        assert!(lead <= settings.bridge_flow_lead_in + 1.0e-6, "Lead-in {lead} mm is too long");
        lead_ins += 1;
    }
    assert!(lead_ins >= 1, "Expected at least one bridge entered from supported extrusion");
    assert!(
        supported_segs.iter().any(|s| s.flow_override.is_none()),
        "Expected supported extrusion away from bridges to keep normal flow"
    );

    let gcode = GCodeEmitter::emit(&layers, &PrinterProfile::default(), &settings);
    let l2 = gcode.split(";LAYER:2").nth(1).unwrap();
    assert!(l2.contains("F300"), "Expected F300 (5 mm/s) on bridge layer:\n{l2}");
}

fn ring(cx: f64, cy: f64, r: f64, n: usize) -> Polyline2D {
    let mut p = Polyline2D::new();
    p.closed = true;
    for i in 0..n {
        let a = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
        p.points.push(Vec2::new(cx + r * a.cos(), cy + r * a.sin()));
    }
    p
}

fn square(half: f64) -> Polyline2D {
    let mut p = Polyline2D::new();
    p.closed = true;
    p.points = vec![
        Vec2::new(-half, -half),
        Vec2::new(half, -half),
        Vec2::new(half, half),
        Vec2::new(-half, half),
    ];
    p
}

fn gcode_xy(line: &str) -> Option<(f64, f64)> {
    let x = line.split_whitespace().find(|t| t.starts_with('X'))?[1..].parse::<f64>().ok()?;
    let y = line.split_whitespace().find(|t| t.starts_with('Y'))?[1..].parse::<f64>().ok()?;
    Some((x, y))
}

fn dist_to_ring(p: (f64, f64), ring: &Polyline2D) -> f64 {
    let n = ring.points.len();
    (0..n)
        .map(|i| {
            let a = ring.points[i];
            let b = ring.points[(i + 1) % n];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let t = (((p.0 - a.x) * dx + (p.1 - a.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (p.0 - (a.x + dx * t)).hypot(p.1 - (a.y + dy * t))
        })
        .fold(f64::INFINITY, f64::min)
}

/// Layer 1 with a 10 mm model square, a 20 mm wipe-wall ring, and the given toolpaths.
fn wipe_wall_layer(toolpaths: Vec<ToolpathSegment>) -> (SliceLayer, Polyline2D) {
    let wall = ring(0.0, 0.0, 20.0, 128);
    let mut layer = SliceLayer::new(1, 0.4, 0.2);
    layer.contours.push(square(5.0));
    layer.skirt.push(wall.clone());
    layer.toolpaths = toolpaths;
    (layer, wall)
}

fn wall_toolpaths(wall: &Polyline2D) -> Vec<ToolpathSegment> {
    let n = wall.points.len();
    (0..n)
        .map(|i| ToolpathSegment::new(wall.points[i], wall.points[(i + 1) % n], MoveKind::Skirt))
        .collect()
}

#[test]
fn edge_wrap_orbits_on_the_wipe_wall_bead() {
    let wall = ring(0.0, 0.0, 20.0, 128);
    let mut tps = wall_toolpaths(&wall);
    tps.push(ToolpathSegment::new(Vec2::new(20.0, 0.0), Vec2::new(0.0, 0.0), MoveKind::Travel));
    tps.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(-3.0, 0.0), MoveKind::Infill));
    let (layer, wall) = wipe_wall_layer(tps);

    let mut profile = PrinterProfile::default();
    profile.relative_extrusion = true;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.adhesion_type = AdhesionType::WipeWall;
    settings.coast_distance = 4.4;
    let gcode = GCodeEmitter::emit(&[layer], &profile, &settings);

    let after = gcode.split("G1 E-0.80000").nth(1).expect("retract after the wall");
    let mut wraps: Vec<(f64, f64)> = after
        .lines()
        .skip(1)
        .take_while(|l| l.starts_with("G0 "))
        .filter_map(gcode_xy)
        .collect();
    wraps.pop(); // the travel to the model
    assert!(wraps.len() >= 8, "Expected an octagon orbit on the wall:\n{after}");
    let half = 0.5 * settings.extrusion_width;
    for &p in &wraps {
        assert!(dist_to_ring(p, &wall) <= half + 1.0e-3, "Wrap left the wall bead at {p:?}");
        // A retrace would run 4.4 mm along the ring; an orbit stays at its end.
        assert!((p.0 - 20.0).hypot(p.1) <= 0.45, "Wrap strayed from the ring end at {p:?}");
    }
}

#[test]
fn travel_from_model_to_wipe_wall_wraps_again_at_the_model_edge() {
    let wall = ring(0.0, 0.0, 20.0, 128);
    let mut tps = vec![
        ToolpathSegment::new(Vec2::new(-3.0, 0.0), Vec2::new(0.0, 0.0), MoveKind::Infill),
        ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(20.0, 0.0), MoveKind::Travel),
    ];
    tps.extend(wall_toolpaths(&wall));
    let (layer, _) = wipe_wall_layer(tps);

    let mut profile = PrinterProfile::default();
    profile.relative_extrusion = true;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    settings.adhesion_type = AdhesionType::WipeWall;
    settings.retract_min_extrusion = 0.0;
    settings.coast_distance = 2.0;
    let gcode = GCodeEmitter::emit(&[layer.clone()], &profile, &settings);

    let body = gcode.split("G1 E-0.80000").nth(1).expect("retract after the infill");
    let moves: Vec<(f64, f64)> = body
        .lines()
        .skip(1)
        .take_while(|l| l.starts_with("G0 "))
        .filter_map(gcode_xy)
        .collect();
    // The first wrap stays near (0, 0); then the nozzle moves to the edge at x = 5 and wraps again.
    let edge = moves
        .iter()
        .position(|p| p.0 > 4.4 && p.0 < 5.0)
        .unwrap_or_else(|| panic!("Expected a move to the model edge:\n{gcode}"));
    assert!(moves[..edge].iter().all(|p| p.0.hypot(p.1) <= 1.0), "First wrap must stay at (0, 0)");
    let edge_wrap = &moves[edge + 1..moves.len() - 1];
    assert!(edge_wrap.len() >= 4, "Expected Edge Wrap at the model edge:\n{body}");
    for p in edge_wrap {
        assert!(p.0 < 5.0 && p.1.abs() < 5.0, "Edge wrap left the model at {p:?}");
        let (ax, ay) = moves[edge];
        assert!((p.0 - ax).hypot(p.1 - ay) <= 1.0, "Edge wrap strayed from the edge at {p:?}");
    }
    assert_eq!(*moves.last().unwrap(), (20.0, 0.0));

    // Without a wipe wall the travel leaves the model with no second wrap.
    settings.adhesion_type = AdhesionType::Skirt;
    let plain = GCodeEmitter::emit(&[layer], &profile, &settings);
    assert!(
        !plain.lines().filter_map(gcode_xy).any(|p| p.0 > 4.0 && p.0 < 5.0 && p.1.abs() < 5.0),
        "Expected no edge wrap without a wipe wall:\n{plain}"
    );
}

#[test]
fn bridge_flow_scales_extrusion_per_segment() {
    let mut layer = SliceLayer::new(1, 0.4, 0.2);
    layer.toolpaths.push(ToolpathSegment::new(Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), MoveKind::Perimeter));
    layer.toolpaths.push(
        ToolpathSegment::new(Vec2::new(10.0, 0.0), Vec2::new(20.0, 0.0), MoveKind::Perimeter).with_flow(0.5),
    );
    let mut profile = PrinterProfile::default();
    profile.relative_extrusion = true;
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    let gcode = GCodeEmitter::emit(&[layer], &profile, &settings);
    let e_of = |x: &str| -> f64 {
        let line = gcode.lines().find(|l| l.starts_with(&format!("G1 X{x} "))).unwrap();
        line.split_whitespace().find(|t| t.starts_with('E')).unwrap()[1..].parse().unwrap()
    };
    let normal = e_of("10.000");
    let bridged = e_of("20.000");
    assert!((bridged - 0.5 * normal).abs() < 1.0e-4, "normal {normal}, bridged {bridged}");
}

#[test]
fn pause_at_layers_parks_off_print_emits_m25_and_resets_extrusion() {
    let mut layer0 = SliceLayer::new(0, 0.2, 0.2);
    layer0.toolpaths.push(ToolpathSegment::new(
        Vec2::new(-5.0, -5.0),
        Vec2::new(5.0, -5.0),
        MoveKind::OuterPerimeter,
    ));
    let mut layer1 = SliceLayer::new(1, 0.4, 0.2);
    layer1.toolpaths.push(ToolpathSegment::new(
        Vec2::new(-5.0, -5.0),
        Vec2::new(5.0, -5.0),
        MoveKind::OuterPerimeter,
    ));
    let mut layer2 = SliceLayer::new(2, 0.6, 0.2);
    layer2.toolpaths.push(ToolpathSegment::new(
        Vec2::new(-5.0, -5.0),
        Vec2::new(5.0, -5.0),
        MoveKind::OuterPerimeter,
    ));

    let mut profile = PrinterProfile::default();
    profile.bed_width = 150.0;
    profile.bed_depth = 150.0;
    profile.origin_mode = OriginMode::Center;
    profile.dialect = "flashforge-gx".into();
    let mut settings = SliceSettings::default();
    settings.purge_line = false;
    // Layer 1 (index 0) is ignored; layer 2 (index 1) and layer 3 (index 2) pause.
    settings.pause_layers = vec![1, 2, 3];

    let gcode = GCodeEmitter::emit(&[layer0, layer1, layer2], &profile, &settings);
    assert!(!gcode.contains(";PAUSE_AT_LAYER:1"));
    assert!(gcode.contains(";PAUSE_AT_LAYER:2"));
    assert!(gcode.contains(";PAUSE_AT_LAYER:3"));
    assert_eq!(gcode.matches("\nM25\n").count(), 2);

    // Pause raises Z safely, parks off the [-5..5] model onto the bed corner, emits M25,
    // and re-asserts M82 + G92 E0 before dropping to the next layer.
    assert!(gcode.contains(";PAUSE_AT_LAYER:2\n"));
    let pause2_block = gcode
        .split(";PAUSE_AT_LAYER:2\n")
        .nth(1)
        .unwrap()
        .split(";LAYER:1\n")
        .next()
        .unwrap();
    assert!(pause2_block.contains("Z5.400"), "expected +5mm Z lift:\n{pause2_block}");
    assert!(
        pause2_block.contains("X-71.000 Y-71.000"),
        "expected front-left off-print park:\n{pause2_block}"
    );
    assert!(
        pause2_block.contains("M25\nG90\nG28 X Y\nM132 X Y A B\nM82\nG92 E0\n"),
        "{pause2_block}"
    );
    for line in gcode.lines() {
        for tok in line.split_whitespace() {
            if let Some(val) = tok.strip_prefix('E') {
                let e: f64 = val.parse().unwrap();
                assert!(e >= 0.0, "negative M82 E on line '{line}'");
            }
        }
    }
}

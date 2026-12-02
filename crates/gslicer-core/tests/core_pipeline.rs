use gslicer_core::{
    AdhesionType, GCodeEmitter, MaterialPreset, Mesh, MoveKind, OriginMode, Polyline2D,
    PrinterProfile, SliceJob, SliceLayer, SliceSettings, Slicer, StlParser, SupportType,
    ToolpathSegment, Triangle, Vec2, Vec3,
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
    settings.infill_percent = 25;

    let layers = Slicer::slice_mesh(&cube, &settings);
    let layer = &layers[5];

    let mut infill_len = 0.0;
    let mut travel_len = 0.0;
    for tp in &layer.toolpaths {
        let d = tp.start.distance_to(tp.end);
        match tp.kind {
            MoveKind::Infill => infill_len += d,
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
    let layers = Slicer::slice_mesh(&tube, &settings);
    assert_eq!(layers.len(), 4);
    for tp in &layers[1].toolpaths {
        if tp.kind == MoveKind::Perimeter
            || tp.kind == MoveKind::OuterPerimeter
            || tp.kind == MoveKind::Infill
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

    // Apply PET-G preset on PWM RepRap profile: 240C / 80C / 30% fan / 35 mm/s (22 outer) / 5 mm/s first layer / 80 mm/s travel.
    MaterialPreset::find("petg")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert_eq!(profile.hotend_temp, 240);
    assert_eq!(profile.bed_temp, 80);
    assert_eq!(settings.fan_speed_percent, 30);
    assert_eq!(settings.print_speed, 35.0);
    assert_eq!(settings.outer_perimeter_speed, 22.0);
    assert_eq!(settings.first_layer_speed, 5.0);
    assert_eq!(settings.travel_speed, 80.0);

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
        .split("G92 E0")
        .next()
        .unwrap();
    let purge_extrusions = purge_sec
        .lines()
        .filter(|l| l.starts_with("G1 ") && l.contains(" E"))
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

    let layers = Slicer::slice_mesh(&cube, &settings);
    assert_eq!(layers.len(), 20);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);

    // G90 must precede M82 and G92 E0.
    let g90_pos = gcode.find("G90").unwrap();
    let m82_pos = gcode.rfind("M82").unwrap();
    let g92_pos = gcode[m82_pos..].find("G92 E0").unwrap() + m82_pos;
    assert!(g90_pos < m82_pos && m82_pos < g92_pos);

    // Verify monotonic E within purge + each layer, exact retract/de-retract, and G92 resets.
    let mut g92_count = 0usize;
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
            g92_count += 1;
            let e_tok = line.split_whitespace().find(|t| t.starts_with('E')).unwrap();
            cur_e = e_tok[1..].parse::<f64>().unwrap();
            continue;
        }
        if line.starts_with("G1 ") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let has_xy = parts.iter().any(|t| t.starts_with('X') || t.starts_with('Y'));
            if let Some(e_tok) = parts.iter().find(|t| t.starts_with('E')) {
                let next_e = e_tok[1..].parse::<f64>().unwrap();
                if !has_xy {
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
                        "M82 extrusion E must advance monotonically: prev={cur_e}, next={next_e}"
                    );
                }
                cur_e = next_e;
            }
        }
    }
    assert_eq!(g92_count, 20);

    // Compare total extruded filament across M82 and M83 modes.
    let est_m82 = GCodeEmitter::estimate_filament_mm(&gcode);
    let mut rel_prof = profile;
    rel_prof.relative_extrusion = true;
    let gcode_m83 = GCodeEmitter::emit(&layers, &rel_prof, &settings);
    let est_m83 = GCodeEmitter::estimate_filament_mm(&gcode_m83);
    assert!(est_m82 > 100.0);
    assert!(
        (est_m82 - est_m83).abs() < 0.05,
        "M82 ({est_m82}) and M83 ({est_m83}) filament totals diverged"
    );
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
    profile.default_retract_length = 5.0;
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
    settings.adhesion_type = AdhesionType::Brim;
    settings.brim_width = 2.0;
    MaterialPreset::find("petg")
        .unwrap()
        .apply_to(&mut settings, &mut profile);
    assert!((settings.retract_length - 5.0).abs() < 1.0e-9);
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
    assert!(gcode.contains("G1 E-5.00000 F2100"));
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

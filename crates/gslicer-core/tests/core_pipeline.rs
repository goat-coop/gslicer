use gslicer_core::{
    GCodeEmitter, OriginMode, PrinterProfile, SliceJob, SliceSettings, Slicer, StlParser,
};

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

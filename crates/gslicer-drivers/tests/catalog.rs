use std::collections::HashSet;

use gslicer_core::{
    DriverError, GCodeEmitter, MoveKind, PrinterProfile, SliceLayer, SliceSettings,
    ToolpathSegment, Vec2,
};
use gslicer_drivers::{DriverRegistry, FlashForge};

fn package(
    reg: &DriverRegistry,
    p: &PrinterProfile,
    start: Vec2,
    end: Vec2,
    z: f64,
) -> Result<Vec<u8>, DriverError> {
    let mut layer = SliceLayer::new(0, z, 0.2);
    layer
        .toolpaths
        .push(ToolpathSegment::new(start, end, MoveKind::Perimeter));
    let layers = [layer];
    let settings = SliceSettings {
        purge_line: false,
        ..Default::default()
    };
    let text = GCodeEmitter::emit(&layers, p, &settings);
    reg.package_payload(&layers, &text, p, &settings, None)
}

#[test]
fn catalog_models_have_unique_ids_and_export_centered_jobs() {
    let reg = DriverRegistry::with_builtin_drivers();
    let mut ids = HashSet::new();
    let mut count = 0;
    for m in reg.supported_models() {
        assert!(ids.insert(m.model_id.clone()), "duplicate {}", m.model_id);
        if m.driver_id != "catalog" {
            continue;
        }
        count += 1;
        let p = reg
            .create_profile(
                &m.model_id.to_uppercase(),
                "my-printer",
                "My printer",
                "lan",
                8000,
            )
            .unwrap();
        assert!(p.validate(), "{}", m.model_id);
        assert_eq!(
            (&*p.id, &*p.name, &*p.host, p.port),
            ("my-printer", "My printer", "lan", 8000)
        );
        assert!(!p.has_network());
        let center = if p.uses_center_origin() {
            Vec2::default()
        } else {
            Vec2::new(p.bed_width / 2.0, p.bed_depth / 2.0)
        };
        let result = package(&reg, &p, center, center.add(Vec2::new(1.0, 0.0)), 0.2);
        if matches!(
            p.model.as_str(),
            "ideaformer-ir3-v2" | "generic-belt-printer" | "printcepts-babybelt-pro"
        ) {
            assert!(matches!(result, Err(DriverError::UnsupportedOperation(_))));
            continue;
        }
        let bytes = result.unwrap_or_else(|err| panic!("{}: {err}", p.model));
        let gcode = if p.output_format == "gx" {
            FlashForge::extract_gx_gcode(&bytes).unwrap()
        } else {
            String::from_utf8(bytes).unwrap()
        };
        assert!(
            gcode.contains(";LAYER:0") && !gcode.contains(['{', '}', '[', ']']),
            "{}",
            p.model
        );
        if p.max_bed_temp == 0 {
            assert!(
                !gcode.contains("M140") && !gcode.contains("M190"),
                "{}",
                p.model
            );
        }
    }
    assert_eq!(count, 424);
}

#[test]
fn export_checks_offset_beds_delta_corners_height_and_exclusions() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = |id| reg.create_profile(id, "", "", "", 0).unwrap();
    let p = profile("dremel-3d45");
    let job = package(&reg, &p, Vec2::default(), Vec2::new(1.0, 1.0), 1.0).unwrap();
    let text = String::from_utf8(job).unwrap();
    assert!(text.contains("X-15.000 Y0.000"));
    assert!(text.contains("X-14.000 Y1.000"));
    assert!(package(
        &reg,
        &p,
        Vec2::default(),
        Vec2::new(1.0, 1.0),
        p.bed_height + 1.0
    )
    .is_err());

    let delta = profile("anycubic-predator");
    let corner = Vec2::new(180.0, 180.0);
    assert!(package(&reg, &delta, corner, corner.add(Vec2::new(1.0, 0.0)), 0.2).is_err());
    // Both endpoints lie outside the P1S front cutout. The segment crosses it.
    let p1s = profile("bambu-lab-p1s");
    assert!(package(&reg, &p1s, Vec2::new(1.0, 30.0), Vec2::new(20.0, 1.0), 0.2).is_err());
}

#[test]
fn tool_zero_jobs_use_machine_specific_heating_and_headers() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = |id| reg.create_profile(id, "", "", "", 0).unwrap();
    let syringe = profile("felix-printers-felix-food-double");
    assert_eq!(syringe.filament_diameter, 31.22);
    assert!(!syringe.start_gcode.contains("M104"));
    let pellet = profile("re3d-gigabotx-2");
    assert!(pellet.start_gcode.contains("M109 T2 S200"));
    assert!(pellet.end_gcode.contains("M104 T2 S0"));
    let s5 = profile("ultimaker-s5");
    let bytes = package(&reg, &s5, Vec2::new(50.0, 50.0), Vec2::new(55.0, 55.0), 0.2).unwrap();
    let job = String::from_utf8(bytes).unwrap();
    assert!(job.starts_with(";START_OF_HEADER\n"));
    assert!(job.contains(";PRINT.SIZE.MAX.X:55.000"));
    for (id, firmware) in [
        ("prusa-mk2s", "MK2S"),
        ("prusa-mk2.5", "MK2.5"),
        ("prusa-mk2.5s", "MK2.5S"),
        ("prusa-mk3", "MK3"),
    ] {
        let p = profile(id);
        assert!(p.start_gcode.contains(&format!("M862.3 P\"{firmware}\"")));
        assert!(p.start_gcode.contains("G28 W\nG80\n"));
    }
}

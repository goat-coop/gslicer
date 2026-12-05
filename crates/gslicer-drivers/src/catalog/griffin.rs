use std::fmt::Write;

use gslicer_core::{GCodeEmitter, PrinterProfile, SliceLayer, SliceSettings};

// Griffin firmware reads the header before interpreting the motion stream.
pub(super) fn griffin_job(
    gcode: &str,
    layers: &[SliceLayer],
    profile: &PrinterProfile,
    settings: &SliceSettings,
) -> Result<String, gslicer_core::DriverError> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (index, layer) in layers.iter().enumerate() {
        let points = layer.toolpaths.iter().flat_map(|s| [s.start, s.end]);
        let purge = (index == 0)
            .then(|| GCodeEmitter::compute_purge_line(layer, profile, settings))
            .flatten();
        for p in points.chain(purge.into_iter().flatten()) {
            for (axis, value) in [p.x, p.y, layer.z].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
    }
    if !min[0].is_finite() {
        return Err(gslicer_core::DriverError::InvalidData(
            "No Griffin toolpaths".into(),
        ));
    }
    let volume = GCodeEmitter::estimate_filament_mm(gcode).max(0.0)
        * std::f64::consts::PI
        * (profile.filament_diameter / 2.0).powi(2);
    let mut header = format!(";START_OF_HEADER\n;HEADER_VERSION:0.1\n;FLAVOR:Griffin\n;GENERATOR.NAME:GSlicer\n;GENERATOR.VERSION:{}\n;TARGET_MACHINE.NAME:Ultimaker S5\n", env!("CARGO_PKG_VERSION"));
    writeln!(
        header,
        ";EXTRUDER_TRAIN.0.INITIAL_TEMPERATURE:{}",
        profile.hotend_temp
    )
    .unwrap();
    writeln!(header, ";EXTRUDER_TRAIN.0.MATERIAL.VOLUME_USED:{volume:.2}").unwrap();
    writeln!(
        header,
        ";EXTRUDER_TRAIN.0.NOZZLE.DIAMETER:{0}\n;EXTRUDER_TRAIN.0.NOZZLE.NAME:AA {0}",
        profile.nozzle_diameter
    )
    .unwrap();
    writeln!(
        header,
        ";BUILD_PLATE.INITIAL_TEMPERATURE:{}",
        profile.bed_temp
    )
    .unwrap();
    writeln!(
        header,
        ";PRINT.TIME:{}",
        GCodeEmitter::estimate_print_time_sec(layers, settings)
    )
    .unwrap();
    for (axis, label) in ["X", "Y", "Z"].iter().enumerate() {
        writeln!(
            header,
            ";PRINT.SIZE.MIN.{label}:{:.3}\n;PRINT.SIZE.MAX.{label}:{:.3}",
            min[axis], max[axis]
        )
        .unwrap();
    }
    header.push_str(";END_OF_HEADER\n");
    header.push_str(gcode);
    Ok(header)
}

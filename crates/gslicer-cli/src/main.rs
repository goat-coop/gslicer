//! Native headless CLI for GSlicer (`--list-drivers`, `--slice`).

use std::env;
use std::fs;
use std::path::Path;
use std::process;

use gslicer_core::{
    AdhesionType, CalibrationPattern, GCodeEmitter, MaterialPreset, PrinterProfile, SliceSettings,
    Slicer, StlParser, SupportPlacement, SupportType,
};
use gslicer_drivers::DriverRegistry;

fn print_usage() {
    println!("GSlicer CLI 0.1.0");
    println!("Usage:");
    println!("  gslicer-cli --list-drivers");
    println!("  gslicer-cli --calibration-test [-o <output.gcode|output.gx>] [options]");
    println!("  gslicer-cli --extruder-test [-o <output.gcode|output.gx>] [options]");
    println!("  gslicer-cli --retract-test [-o <output.gcode|output.gx>] [options]");
    println!("  gslicer-cli --slice <input.stl> [-o <output.gcode|output.gx>] [options]");
    println!();
    println!("Options:");
    println!("  -h, --help                   Show this help message");
    println!("  -V, --version                Show version");
    println!("  --list-drivers               List built-in printer drivers and models");
    println!("  --calibration-test           Generate 4-layer speed/E-step/retract/raft test");
    println!("  --extruder-test              Generate 1-layer 6-strip zero-retract extruder diagnostic");
    println!("  --retract-test               Generate 1-layer 5-row retract & resume-dwell test");
    println!("  --slice <input.stl>          Slice STL file");
    println!("  -o <output>                  Output path");
    println!("  --printer <model>            Printer model ID (default: reprap-generic)");
    println!("  --layer-height <mm>          Layer height in mm (default: 0.2)");
    println!("  --infill <pct>               Infill percent 0-100 (default: 20)");
    println!("  --perimeters <n>             Perimeter count >= 1 (default: 2)");
    println!("  --solid-layers <n>           Top and bottom solid layers (default: 3)");
    println!("  --top-layers <n>             Top solid layers (default: 3)");
    println!("  --bottom-layers <n>          Bottom solid layers (default: 3)");
    println!("  --rotate-x <deg>             Rotate mesh around X axis before slicing");
    println!("  --rotate-y <deg>             Rotate mesh around Y axis before slicing");
    println!("  --rotate-z <deg>             Rotate mesh around Z axis before slicing");
    println!("  --offset-x <mm>              Shift mesh X placement relative to bed center");
    println!("  --offset-y <mm>              Shift mesh Y placement relative to bed center");
    println!("  --support <mode>             Support mode: none, normal, tree (default: none)");
    println!("  --overhang <deg>             Support overhang angle threshold (default: 45)");
    println!("  --support-span <mm>          Max unsupported edge/bridge span in mm (default: 5.5)");
    println!("  --support-placement <mode>   Support placement: everywhere, buildplate_only");
    println!("  --support-buildplate-only    Only place supports on build plate / raft");
    println!("  --adhesion <mode>            Bed adhesion: none, skirt, brim, raft (default: skirt)");
    println!("  --min-contact <mm2>          Min layer-0 contact area for stabilization (default: 64)");
    println!("  --retract <mm>               Retraction length in mm (default: printer/material)");
    println!("  --retract-speed <mm/s>       Retraction speed in mm/s (default: 25)");
    println!("  --retract-pause <ms>         Pre-move dwell after retract in ms (default: 0)");
    println!("  --retract-dwell <ms>         Post-resume dwell delay in ms (default: 0)");
    println!("  --flow <pct>                 Extrusion flow multiplier % (default: 100)");
    println!("  --z-hop <mm>                 Travel Z-hop lift in mm (default: 0.35)");
    println!("  --fuzzy-skin                 Enable fuzzy skin on outer perimeters");
    println!("  --fuzzy-thickness <mm>       Fuzzy skin max displacement in mm (default: 0.3)");
    println!("  --fuzzy-point-dist <mm>      Fuzzy skin point spacing in mm (default: 0.8)");
    println!("  --material <preset>          Material preset: petg, pla, tpu, abs, asa");
    println!("  --fan <pct>                  Fan speed percent 0-100 after layer 4 (default: 50)");
    println!("  --first-layer-speed <mm/s>   First layer print & travel speed in mm/s (default: 5)");
    println!("  --model-tool <0|1>           Primary extruder for model (default: 0)");
    println!("  --support-tool <0|1>         Extruder for supports and raft (default: model tool)");
    println!("  --swap-layer <n>             Layer index to swap model to opposite tool (0=off)");
    println!("  --t1-temp <C>                Secondary extruder (T1) target temperature in C");
    println!("  --no-prime-tower             Disable dual-extruder prime tower");
    println!("  --prime-tower-size <mm>      Prime tower XY footprint in mm (default: 15)");
    println!("  --tool-retract <mm>          Park retract distance on tool change (default: 6)");
    println!("  --standby-drop <C>           Cooldown drop for idle nozzle during dual prints");
}

fn run(args: &[String]) -> Result<(), String> {
    if args.len() <= 1 {
        print_usage();
        return Ok(());
    }

    let registry = DriverRegistry::with_builtin_drivers();
    let mut slice_input: Option<String> = None;
    let mut output_path: Option<String> = None;
    let mut printer_model = "reprap-generic".to_string();
    let mut settings = SliceSettings::default();
    let mut material_name: Option<String> = None;
    let mut fan_override: Option<u32> = None;
    let mut first_layer_speed_override: Option<f64> = None;
    let mut adhesion_override: Option<AdhesionType> = None;
    let mut z_hop_override: Option<f64> = None;
    let mut overhang_override: Option<f64> = None;
    let mut support_span_override: Option<f64> = None;
    let mut min_contact_override: Option<f64> = None;
    let mut retract_override: Option<f64> = None;
    let mut retract_speed_override: Option<f64> = None;
    let mut retract_pause_override: Option<u32> = None;
    let mut retract_dwell_override: Option<u32> = None;
    let mut flow_override: Option<f64> = None;
    let mut fuzzy_skin_override: Option<bool> = None;
    let mut fuzzy_thickness_override: Option<f64> = None;
    let mut fuzzy_point_dist_override: Option<f64> = None;
    let mut t1_temp_override: Option<i32> = None;
    let mut rot_x_deg: f64 = 0.0;
    let mut rot_y_deg: f64 = 0.0;
    let mut rot_z_deg: f64 = 0.0;
    let mut offset_x_mm: f64 = 0.0;
    let mut offset_y_mm: f64 = 0.0;
    let mut list_drivers = false;
    let mut calibration_test = false;
    let mut extruder_test = false;
    let mut retract_test = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                return Ok(());
            }
            "-V" | "--version" => {
                println!("gslicer-cli 0.1.0");
                return Ok(());
            }
            "--list-drivers" => {
                list_drivers = true;
            }
            "--calibration-test" => {
                calibration_test = true;
            }
            "--extruder-test" => {
                extruder_test = true;
            }
            "--retract-test" => {
                retract_test = true;
            }
            "--slice" => {
                i += 1;
                slice_input = Some(args.get(i).ok_or("Missing value for --slice")?.clone());
            }
            "-o" => {
                i += 1;
                output_path = Some(args.get(i).ok_or("Missing value for -o")?.clone());
            }
            "--printer" => {
                i += 1;
                printer_model = args.get(i).ok_or("Missing value for --printer")?.clone();
            }
            "--layer-height" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --layer-height")?;
                let v: f64 = raw.parse().map_err(|_| format!("Invalid layer height: {raw}"))?;
                settings.layer_height = v;
                settings.first_layer_height = v;
            }
            "--infill" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --infill")?;
                settings.infill_percent = raw.parse().map_err(|_| format!("Invalid infill: {raw}"))?;
            }
            "--perimeters" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --perimeters")?;
                settings.perimeters =
                    raw.parse().map_err(|_| format!("Invalid perimeters: {raw}"))?;
            }
            "--solid-layers" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --solid-layers")?;
                let n: usize = raw
                    .parse()
                    .map_err(|_| format!("Invalid --solid-layers: {raw}"))?;
                settings.bottom_solid_layers = n;
                settings.top_solid_layers = n;
            }
            "--top-layers" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --top-layers")?;
                settings.top_solid_layers = raw
                    .parse()
                    .map_err(|_| format!("Invalid --top-layers: {raw}"))?;
            }
            "--bottom-layers" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --bottom-layers")?;
                settings.bottom_solid_layers = raw
                    .parse()
                    .map_err(|_| format!("Invalid --bottom-layers: {raw}"))?;
            }
            "--support" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --support")?;
                settings.support_type = match raw.trim().to_ascii_lowercase().as_str() {
                    "none" => SupportType::None,
                    "normal" => SupportType::Normal,
                    "tree" => SupportType::Tree,
                    _ => {
                        return Err(format!(
                            "Invalid support mode '{raw}': expected none, normal, or tree"
                        ))
                    }
                };
            }
            "--support-placement" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --support-placement")?;
                settings.support_placement = match raw.trim().to_ascii_lowercase().as_str() {
                    "everywhere" => SupportPlacement::Everywhere,
                    "buildplate_only" | "build_plate_only" | "buildplate" | "plate" | "raft" => {
                        SupportPlacement::BuildPlateOnly
                    }
                    _ => {
                        return Err(format!(
                            "Invalid support placement '{raw}': expected everywhere or buildplate_only"
                        ))
                    }
                };
            }
            "--support-buildplate-only" => {
                settings.support_placement = SupportPlacement::BuildPlateOnly;
            }
            "--material" => {
                i += 1;
                material_name = Some(args.get(i).ok_or("Missing value for --material")?.clone());
            }
            "--adhesion" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --adhesion")?;
                let mode = match raw.trim().to_ascii_lowercase().as_str() {
                    "none" => AdhesionType::None,
                    "skirt" => AdhesionType::Skirt,
                    "brim" => AdhesionType::Brim,
                    "raft" => AdhesionType::Raft,
                    _ => {
                        return Err(format!(
                            "Invalid adhesion mode '{raw}': expected none, skirt, brim, or raft"
                        ))
                    }
                };
                adhesion_override = Some(mode);
            }
            "--rotate-x" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --rotate-x")?;
                rot_x_deg = raw.parse().map_err(|_| format!("Invalid --rotate-x: {raw}"))?;
            }
            "--rotate-y" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --rotate-y")?;
                rot_y_deg = raw.parse().map_err(|_| format!("Invalid --rotate-y: {raw}"))?;
            }
            "--rotate-z" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --rotate-z")?;
                rot_z_deg = raw.parse().map_err(|_| format!("Invalid --rotate-z: {raw}"))?;
            }
            "--offset-x" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --offset-x")?;
                offset_x_mm = raw.parse().map_err(|_| format!("Invalid --offset-x: {raw}"))?;
            }
            "--offset-y" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --offset-y")?;
                offset_y_mm = raw.parse().map_err(|_| format!("Invalid --offset-y: {raw}"))?;
            }
            "--overhang" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --overhang")?;
                overhang_override =
                    Some(raw.parse().map_err(|_| format!("Invalid overhang angle: {raw}"))?);
            }
            "--support-span" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --support-span")?;
                support_span_override =
                    Some(raw.parse().map_err(|_| format!("Invalid --support-span: {raw}"))?);
            }
            "--min-contact" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --min-contact")?;
                min_contact_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --min-contact area: {raw}"))?,
                );
            }
            "--retract" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --retract")?;
                retract_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --retract length: {raw}"))?,
                );
            }
            "--retract-speed" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --retract-speed")?;
                retract_speed_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --retract-speed: {raw}"))?,
                );
            }
            "--retract-pause" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --retract-pause")?;
                retract_pause_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --retract-pause: {raw}"))?,
                );
            }
            "--retract-dwell" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --retract-dwell")?;
                retract_dwell_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --retract-dwell: {raw}"))?,
                );
            }
            "--flow" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --flow")?;
                let pct: f64 = raw.parse().map_err(|_| format!("Invalid --flow: {raw}"))?;
                flow_override = Some(pct / 100.0);
            }
            "--z-hop" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --z-hop")?;
                z_hop_override = Some(raw.parse().map_err(|_| format!("Invalid Z-hop: {raw}"))?);
            }
            "--fuzzy-skin" => {
                fuzzy_skin_override = Some(true);
            }
            "--fuzzy-thickness" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --fuzzy-thickness")?;
                fuzzy_thickness_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --fuzzy-thickness: {raw}"))?,
                );
            }
            "--fuzzy-point-dist" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --fuzzy-point-dist")?;
                fuzzy_point_dist_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --fuzzy-point-dist: {raw}"))?,
                );
            }
            "--fan" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --fan")?;
                fan_override = Some(raw.parse().map_err(|_| format!("Invalid fan speed: {raw}"))?);
            }
            "--first-layer-speed" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or("Missing value for --first-layer-speed")?;
                first_layer_speed_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid first layer speed: {raw}"))?,
                );
            }
            "--model-tool" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --model-tool")?;
                settings.model_tool = raw
                    .parse()
                    .map_err(|_| format!("Invalid --model-tool: {raw}"))?;
            }
            "--support-tool" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --support-tool")?;
                let t: u8 = raw
                    .parse()
                    .map_err(|_| format!("Invalid --support-tool: {raw}"))?;
                settings.support_tool = Some(t);
            }
            "--swap-layer" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --swap-layer")?;
                let n: usize = raw
                    .parse()
                    .map_err(|_| format!("Invalid --swap-layer: {raw}"))?;
                settings.swap_at_layer = (n > 0).then_some(n);
            }
            "--t1-temp" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --t1-temp")?;
                t1_temp_override = Some(
                    raw.parse()
                        .map_err(|_| format!("Invalid --t1-temp: {raw}"))?,
                );
            }
            "--no-prime-tower" => {
                settings.prime_tower = false;
            }
            "--prime-tower-size" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --prime-tower-size")?;
                settings.prime_tower_size = raw
                    .parse()
                    .map_err(|_| format!("Invalid --prime-tower-size: {raw}"))?;
            }
            "--tool-retract" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --tool-retract")?;
                settings.tool_change_retract = raw
                    .parse()
                    .map_err(|_| format!("Invalid --tool-retract: {raw}"))?;
            }
            "--standby-drop" => {
                i += 1;
                let raw = args.get(i).ok_or("Missing value for --standby-drop")?;
                settings.tool_standby_temp_drop = raw
                    .parse()
                    .map_err(|_| format!("Invalid --standby-drop: {raw}"))?;
            }
            unknown => return Err(format!("Unknown argument: {unknown}")),
        }
        i += 1;
    }

    if list_drivers {
        for d in registry.drivers() {
            println!("{} ({}) v{}", d.driver_id(), d.display_name(), d.version());
            for m in d.supported_models() {
                let note = if m.description.contains("preview only") { " (preview only)" } else { "" };
                println!("  - {}: {}{note}", m.model_id, m.display_name);
            }
        }
        return Ok(());
    }

    if !calibration_test && !extruder_test && !retract_test && slice_input.is_none() {
        print_usage();
        return Ok(());
    }

    let mut profile: PrinterProfile = registry
        .create_profile(&printer_model, &printer_model, &printer_model, "", 0)
        .map_err(|e| e.to_string())?;

    settings.extrusion_width = profile.nozzle_diameter * 1.05;
    if let Some(mat) = material_name {
        let preset = MaterialPreset::find(&mat)
            .ok_or_else(|| format!("Unknown material preset '{mat}'"))?;
        preset.apply_to(&mut settings, &mut profile);
    } else {
        settings.retract_length = profile.default_retract_length;
    }
    if let Some(fan) = fan_override {
        settings.fan_speed_percent = fan;
    }
    if let Some(fls) = first_layer_speed_override {
        settings.first_layer_speed = fls;
    }
    if let Some(adh) = adhesion_override {
        settings.adhesion_type = adh;
    }
    if let Some(zh) = z_hop_override {
        settings.z_hop = zh;
    }
    if let Some(ang) = overhang_override {
        settings.support_overhang_angle = ang;
    }
    if let Some(span) = support_span_override {
        settings.support_max_span = span;
    }
    if let Some(area) = min_contact_override {
        settings.min_bed_contact_area = area;
    }
    if let Some(rl) = retract_override {
        settings.retract_length = rl;
    }
    if let Some(rs) = retract_speed_override {
        settings.retract_speed = rs;
    }
    if let Some(rp) = retract_pause_override {
        settings.retract_pause_ms = rp;
    }
    if let Some(rd) = retract_dwell_override {
        settings.retract_resume_dwell_ms = rd;
    }
    if let Some(flow) = flow_override {
        settings.flow_multiplier = flow;
    }
    if let Some(fs) = fuzzy_skin_override {
        settings.fuzzy_skin = fs;
    }
    if let Some(ft) = fuzzy_thickness_override {
        settings.fuzzy_skin_thickness = ft;
    }
    if let Some(fp) = fuzzy_point_dist_override {
        settings.fuzzy_skin_point_dist = fp;
    }
    if let Some(t1) = t1_temp_override {
        profile.second_hotend_temp = t1;
    }

    if !settings.validate() || !profile.validate() {
        return Err("Invalid slice settings or printer profile".into());
    }

    if retract_test {
        let test_profile = CalibrationPattern::retract_dwell_profile(&profile);
        let layers = CalibrationPattern::generate_retract_dwell_layers(&test_profile, &settings);
        let gcode = CalibrationPattern::emit_retract_dwell_test(&test_profile, &settings);
        let mut diag_settings = settings.clone();
        diag_settings.adhesion_type = AdhesionType::None;
        let payload = registry
            .package_payload(&layers, &gcode, &test_profile, &diag_settings, None)
            .map_err(|e| e.to_string())?;
        let out = output_path
            .unwrap_or_else(|| format!("retract_dwell_test{}", test_profile.file_extension()));
        fs::write(&out, &payload).map_err(|e| format!("Failed to write '{out}': {e}"))?;
        println!(
            "Generated 5-row retract & dwell test -> {} ({} bytes, {:.1} mm E, bed {} C)",
            out,
            payload.len(),
            GCodeEmitter::estimate_filament_mm(&gcode),
            test_profile.bed_temp
        );
        return Ok(());
    }

    if extruder_test {
        let layers = CalibrationPattern::generate_extruder_diagnostic_layers(&profile, &settings);
        let gcode = CalibrationPattern::emit_extruder_diagnostic(&profile, &settings);
        let mut diag_settings = settings.clone();
        diag_settings.adhesion_type = AdhesionType::None;
        let payload = registry
            .package_payload(&layers, &gcode, &profile, &diag_settings, None)
            .map_err(|e| e.to_string())?;
        let out = output_path.unwrap_or_else(|| format!("extruder_test{}", profile.file_extension()));
        fs::write(&out, &payload).map_err(|e| format!("Failed to write '{out}': {e}"))?;
        println!(
            "Generated 6-strip extruder diagnostic -> {} ({} bytes, {:.1} mm E)",
            out,
            payload.len(),
            GCodeEmitter::estimate_filament_mm(&gcode)
        );
        return Ok(());
    }

    if calibration_test {
        let layers = CalibrationPattern::generate_layers(&profile, &settings);
        let gcode = CalibrationPattern::emit_gcode(&profile, &settings);
        let mut calib_settings = settings.clone();
        calib_settings.adhesion_type = AdhesionType::None;
        let payload = registry
            .package_payload(&layers, &gcode, &profile, &calib_settings, None)
            .map_err(|e| e.to_string())?;
        let out = output_path.unwrap_or_else(|| format!("calibration_test{}", profile.file_extension()));
        fs::write(&out, &payload).map_err(|e| format!("Failed to write '{out}': {e}"))?;
        println!(
            "Generated {} calibration layers -> {} ({} bytes)",
            layers.len(),
            out,
            payload.len()
        );
        return Ok(());
    }

    let input = slice_input.unwrap();
    let mut mesh = StlParser::load_file(&input).map_err(|e| e.to_string())?;
    if rot_x_deg.abs() > 1.0e-6 || rot_y_deg.abs() > 1.0e-6 || rot_z_deg.abs() > 1.0e-6 {
        mesh.rotate_euler_deg(rot_x_deg, rot_y_deg, rot_z_deg);
    }
    mesh.place_on_bed(
        profile.bed_width,
        profile.bed_depth,
        profile.uses_center_origin(),
        offset_x_mm,
        offset_y_mm,
    );
    let layers = Slicer::slice_mesh(&mesh, &settings);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let payload = registry
        .package_payload(&layers, &gcode, &profile, &settings, Some(&mesh))
        .map_err(|e| e.to_string())?;

    let out = output_path.unwrap_or_else(|| {
        let stem = Path::new(&input)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        format!("{stem}{}", profile.file_extension())
    });
    fs::write(&out, &payload).map_err(|e| format!("Failed to write '{out}': {e}"))?;
    println!(
        "Sliced {} layers -> {} ({} bytes)",
        layers.len(),
        out,
        payload.len()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if let Err(err) = run(&args) {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}

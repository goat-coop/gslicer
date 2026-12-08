//! Single-tool file-export profiles. Geometry and machine parameters come from
//! [OrcaSlicer](https://github.com/OrcaSlicer/OrcaSlicer/tree/fc461923b49de12a50f961dc1a4bd73d40158205/resources/profiles)
//! and [Cura](https://github.com/Ultimaker/Cura/tree/1a221ec29a86960d16a412940becc1f63534c41f/resources). Bounds use firmware XY coordinates.
//! The viewport uses corner- or center-relative coordinates. Only sliced moves
//! need translation on an offset bed. Firmware setup and shutdown use native coordinates.

mod area;
mod griffin;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::OnceLock;

use gslicer_core::{
    DriverError, Mesh, OriginMode, PrinterDriver, PrinterModelInfo, PrinterProfile, SliceLayer,
    SliceSettings,
};
use serde::Deserialize;

use crate::FlashForgeDriver;

#[derive(Deserialize)]
struct Model {
    id: String,
    name: String,
    bounds: [f64; 5],
    #[serde(default)]
    outline: Vec<[f64; 2]>,
    #[serde(default)]
    exclude: Vec<[f64; 2]>,
    limits: Option<[i32; 2]>,
    nozzle: f64,
    filament: Option<f64>,
    retract: f64,
    tools: Option<usize>,
    flavor: String,
    setup: String,
    finish: Option<String>,
    format: Option<String>,
    pending: Option<String>,
    feed: Option<String>,
    note: Option<String>,
    #[serde(default)]
    unheated: bool,
    #[serde(default)]
    relative: bool,
}

fn catalog() -> &'static BTreeMap<String, Vec<Model>> {
    static MODELS: OnceLock<BTreeMap<String, Vec<Model>>> = OnceLock::new();
    MODELS.get_or_init(|| {
        serde_json::from_str(include_str!("models.json")).expect("built-in printer catalog")
    })
}

fn model(id: &str) -> Result<&'static Model, DriverError> {
    catalog()
        .values()
        .flatten()
        .find(|m| m.id.eq_ignore_ascii_case(id.trim()))
        .ok_or_else(|| DriverError::ModelNotFound(id.into()))
}

pub(crate) struct CatalogDriver;

impl PrinterDriver for CatalogDriver {
    fn driver_id(&self) -> &'static str {
        "catalog"
    }
    fn display_name(&self) -> &'static str {
        "Printer file export"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supports_model(&self, id: &str) -> bool {
        model(id).is_ok()
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        catalog()
            .iter()
            .flat_map(|(maker, models)| {
                models.iter().map(move |m| {
                    let [x, y, right, back, z] = m.bounds;
                    let capability = match &m.pending {
                        Some(reason) => format!("preview only, requires {reason}"),
                        None => {
                            format!("tool 0, .{} export", m.format.as_deref().unwrap_or("gcode"))
                        }
                    };
                    PrinterModelInfo::new(
                        &m.id,
                        &m.name,
                        maker,
                        format!(
                            "{}×{}×{z} mm, {capability}{}",
                            right - x,
                            back - y,
                            m.note
                                .as_deref()
                                .map_or(String::new(), |note| format!(" ({note})"))
                        ),
                        0,
                        self.driver_id(),
                    )
                })
            })
            .collect()
    }

    fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError> {
        let m = model(model_id)?;
        let [min_x, min_y, max_x, max_y, bed_height] = m.bounds;
        let cold = m.feed.as_deref() == Some("syringe");
        let pellets = m.feed.as_deref() == Some("pellets");
        let gx = m.format.as_deref() == Some("gx");
        let temperatures = if cold {
            [0, 0]
        } else if pellets {
            [220, 75]
        } else {
            [205, if m.unheated { 0 } else { 60 }]
        };
        // Use published material operating points as caps while hardware limits await verification.
        let limits = m
            .limits
            .unwrap_or([if cold { 0 } else { 220 }, temperatures[1]]);
        let mut p = PrinterProfile {
            id: if id.trim().is_empty() {
                &m.id
            } else {
                id.trim()
            }
            .into(),
            name: if name.trim().is_empty() {
                &m.name
            } else {
                name.trim()
            }
            .into(),
            model: m.id.clone(),
            driver_id: self.driver_id().into(),
            extruder_count: m.tools.unwrap_or(1).clamp(1, 8) as u8,
            bed_width: max_x - min_x,
            bed_depth: max_y - min_y,
            bed_height,
            origin_mode: if min_x < 0.0 && min_y < 0.0 {
                OriginMode::Center
            } else {
                OriginMode::Corner
            },
            allow_edge_purge: m.outline.is_empty()
                && m.exclude.is_empty()
                && m.pending.is_none()
                && !cold,
            use_g1_for_travel: true,
            relative_extrusion: m.relative && !gx,
            binary_fan: gx,
            default_retract_length: m.retract,
            nozzle_diameter: m.nozzle,
            filament_diameter: m.filament.unwrap_or(1.75),
            dialect: if gx {
                "flashforge-gx".into()
            } else {
                m.flavor.clone()
            },
            output_format: m.format.as_deref().unwrap_or("gcode").into(),
            host: host.trim().into(),
            port,
            hotend_temp: temperatures[0],
            bed_temp: temperatures[1],
            max_hotend_temp: limits[0],
            max_bed_temp: limits[1],
            ..PrinterProfile::default()
        };
        p.start_gcode = String::from("G90\n");
        if m.tools.unwrap_or(1) > 1 {
            p.start_gcode.push_str("T0\n");
        }
        if !m.unheated {
            p.start_gcode.push_str("M140 S{bed_temp}\n");
        }
        if !cold {
            p.start_gcode.push_str("M104 S{hotend_temp}\n");
        }
        if !m.unheated && !gx {
            p.start_gcode.push_str("M190 S{bed_temp}\n");
        }
        writeln!(p.start_gcode, "{}", m.setup).unwrap();
        if pellets {
            // The stock re3D rPETG profile uses three barrel zones and a 2.85 mm equivalent feed.
            p.start_gcode
                .push_str("M104 T1 S210\nM104 T2 S200\nM109 T1 S210\nM109 T2 S200\n");
        }
        if !gx && !cold {
            p.start_gcode.push_str("M109 S{hotend_temp}\n");
        }
        p.start_gcode.push_str("G90\nG92 E0\n");
        p.end_gcode = String::from("M400\n");
        if let Some(finish) = &m.finish {
            writeln!(p.end_gcode, "{finish}").unwrap();
        }
        if !cold {
            p.end_gcode.push_str("M104 S0\n");
        }
        if !m.unheated {
            p.end_gcode.push_str("M140 S0\n");
        }
        p.end_gcode.push_str("M107\n");
        if m.id == "flashforge-adventurer-3-series" {
            let ad3 = crate::FlashForge::adventurer_3_lite_profile("", "", "", 0);
            p.start_gcode = ad3.start_gcode;
            p.end_gcode = ad3.end_gcode;
            p.min_extrusion_step = ad3.min_extrusion_step;
        }
        Ok(p)
    }

    fn package_payload(
        &self,
        layers: &[SliceLayer],
        gcode: &str,
        profile: &PrinterProfile,
        settings: &SliceSettings,
        mesh: Option<&Mesh>,
    ) -> Result<Vec<u8>, DriverError> {
        let m = model(&profile.model)?;
        if let Some(reason) = &m.pending {
            return Err(DriverError::UnsupportedOperation(format!(
                "{} requires {reason}",
                m.name
            )));
        }
        if m.feed.as_deref() == Some("pellets")
            && (profile.hotend_temp, profile.bed_temp) != (220, 75)
        {
            return Err(DriverError::InvalidData(
                "The re3D rPETG barrel profile requires a 220 °C nozzle and 75 °C bed".into(),
            ));
        }
        let output = m.machine_coordinates(gcode, profile)?;
        if m.format.as_deref() == Some("gx") {
            FlashForgeDriver.package_payload(layers, &output, profile, settings, mesh)
        } else if m.flavor == "griffin" {
            Ok(griffin::griffin_job(&output, layers, profile, settings)?.into_bytes())
        } else {
            Ok(output.into_bytes())
        }
    }
}

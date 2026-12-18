//! FlashForge Adventurer 3 Lite `.gx` packaging, response parsers, and sans-I/O TCP 8899 protocol session.

use std::collections::VecDeque;

use crate::{
    DiscoveredPrinter, DriverAction, DriverError, GCodeEmitter, Mesh, OriginMode, PrinterDriver,
    PrinterInfo, PrinterModelInfo, PrinterProfile, PrinterStatus, SliceLayer, SliceSettings, Vec3,
};

/// Metadata fields stored in the 58-byte FlashForge `.gx` (`xgcode 1.0`) header.
///
/// ```
/// use gslicer::drivers::GxMetadata;
/// let mut meta = GxMetadata::default();
/// meta.layer_height_um = 200;
/// meta.bed_temp = 60;
/// meta.right_temp = 205;
/// assert_eq!(meta.multi_extruder, 1);
/// assert_eq!(meta.layer_height_um, 200);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GxMetadata {
    pub print_time_sec: i32,
    pub filament_mm_right: i32,
    pub filament_mm_left: i32,
    pub multi_extruder: i16,
    pub layer_height_um: i16,
    pub shells: i16,
    pub print_speed: i16,
    pub bed_temp: i16,
    pub right_temp: i16,
    pub left_temp: i16,
}

impl Default for GxMetadata {
    fn default() -> Self {
        Self {
            print_time_sec: 0,
            filament_mm_right: 0,
            filament_mm_left: 0,
            multi_extruder: 1,
            layer_height_um: 200,
            shells: 2,
            print_speed: 50,
            bed_temp: 60,
            right_temp: 205,
            left_temp: 0,
        }
    }
}

/// FlashForge `.gx` container encoding, CRC32 packet helpers, discovery, and protocol parsers.
pub struct FlashForge;

impl FlashForge {
    pub const DRIVER_ID: &'static str = "flashforge";
    pub const DEFAULT_PORT: u16 = 8899;
    pub const GX_HEADER_SIZE: usize = 58;
    pub const GX_BMP_WIDTH: usize = 80;
    pub const GX_BMP_HEIGHT: usize = 60;
    pub const GX_BMP_SIZE: usize = 14454;
    pub const GX_GCODE_OFFSET: usize = 14512;
    pub const PACKET_SIZE: usize = 4112;
    pub const PACKET_PAYLOAD_SIZE: usize = 4096;
    pub const RAW_CHUNK_SIZE: usize = 8192;
    pub const ADVENTURER_3_LITE_MODEL_ID: &'static str = "flashforge-adventurer-3-lite";
    pub const DREAMER_MODEL_ID: &'static str = "flashforge-dreamer";

    /// Builds a configured `PrinterProfile` for the FlashForge Adventurer 3 Lite.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let p = FlashForge::adventurer_3_lite_profile("adv3", "Lab Adv3", "192.168.1.42", 8899);
    /// assert_eq!(p.id, "adv3");
    /// assert_eq!(p.driver_id, FlashForge::DRIVER_ID);
    /// assert!(p.uses_center_origin());
    /// assert!(p.use_g1_for_travel);
    /// assert!(p.binary_fan);
    /// assert!((p.default_retract_length - 5.0).abs() < 1.0e-9);
    /// assert!((p.min_extrusion_step - 0.01).abs() < 1.0e-9);
    /// assert_eq!(p.dialect, "flashforge-gx");
    /// assert_eq!(p.output_format, "gx");
    /// assert_eq!(p.transport, "flashforge-tcp");
    /// assert!(p.has_network());
    /// assert!(p.start_gcode.contains("M132 X Y Z A B"));
    /// assert!(p.format_start_gcode_with_bounds_and_exhaust(10.0, 10.0, 10.0, 0).contains("M652"));
    /// assert!(p.format_start_gcode_with_bounds_and_exhaust(10.0, 10.0, 10.0, 255).contains("M651"));
    /// assert!(p.validate());
    /// ```
    pub fn adventurer_3_lite_profile(
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> PrinterProfile {
        let mut p = PrinterProfile::default();
        p.id = if id.trim().is_empty() {
            "adventurer-3-lite".into()
        } else {
            id.trim().into()
        };
        p.name = if name.trim().is_empty() {
            "FlashForge Adventurer 3 Lite".into()
        } else {
            name.trim().into()
        };
        p.model = Self::ADVENTURER_3_LITE_MODEL_ID.into();
        p.driver_id = Self::DRIVER_ID.into();
        p.bed_width = 150.0;
        p.bed_depth = 150.0;
        p.bed_height = 150.0;
        p.origin_mode = OriginMode::Center;
        p.use_g1_for_travel = true;
        p.relative_extrusion = false;
        p.binary_fan = true;
        p.default_retract_length = 5.0;
        p.min_extrusion_step = 0.01;
        p.dialect = "flashforge-gx".into();
        p.output_format = "gx".into();
        p.transport = "flashforge-tcp".into();
        p.host = host.trim().into();
        p.port = if port > 0 { port } else { Self::DEFAULT_PORT };
        p.nozzle_diameter = 0.4;
        p.filament_diameter = 1.75;
        p.hotend_temp = 205;
        p.bed_temp = 60;
        p.max_hotend_temp = 240;
        p.max_bed_temp = 100;
        p.start_gcode = concat!(
            "M118 X{bound_x} Y{bound_y} Z{bound_z} T0\n",
            "M201 X1000 Y1000 Z100 E1000\n",
            "M203 X150 Y150 Z20 E60\n",
            "M204 P800 R1000 T1000\n",
            "M205 X8.00 Y8.00 Z0.40 E2.50\n",
            "M140 S{bed_temp} T0\n",
            "M104 S{hotend_temp} T0\n",
            "M104 S0 T1\n",
            "M107\n",
            "M900 K0.02 T0\n",
            "G90\n",
            "M82\n",
            "G28\n",
            "M132 X Y Z A B\n",
            "G1 Z50.00 F400\n",
            "G161 X Y F3300\n",
            "M7 T0\n",
            "M6 T0\n",
            "{exhaust_fan_gcode}\n",
            "M108 T0\n",
            "G92 E0\n",
        )
        .into();
        p.end_gcode = concat!(
            "M104 S0 T0\n",
            "M140 S0 T0\n",
            "G162 Z F1800\n",
            "G28 X Y\n",
            "M132 X Y A B\n",
            "M652\n",
            "M107\n",
            "G91\n",
            "M18\n",
        )
        .into();
        p
    }

    /// Returns true if `model_id` identifies a FlashForge Adventurer 3 Lite alias.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// assert!(FlashForge::is_adventurer_3_lite_model("flashforge-adventurer-3-lite"));
    /// assert!(FlashForge::is_adventurer_3_lite_model("adventurer-3-lite"));
    /// assert!(FlashForge::is_adventurer_3_lite_model("adv3-lite"));
    /// assert!(!FlashForge::is_adventurer_3_lite_model("other-printer"));
    /// ```
    pub fn is_adventurer_3_lite_model(model_id: &str) -> bool {
        let clean = model_id.trim().to_ascii_lowercase();
        clean == Self::ADVENTURER_3_LITE_MODEL_ID
            || clean == "adventurer-3-lite"
            || clean == "adv3-lite"
    }

    /// Builds a configured dual-extruder `PrinterProfile` for the FlashForge Dreamer.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let p = FlashForge::dreamer_profile("drm1", "Lab Dreamer", "192.168.1.60", 8899);
    /// assert_eq!(p.id, "drm1");
    /// assert_eq!(p.model, FlashForge::DREAMER_MODEL_ID);
    /// assert_eq!(p.extruder_count, 2);
    /// assert_eq!((p.bed_width, p.bed_depth, p.bed_height), (230.0, 150.0, 140.0));
    /// assert!(p.uses_center_origin());
    /// assert!(p.use_g1_for_travel);
    /// assert!(p.binary_fan);
    /// assert!((p.default_retract_length - 1.2).abs() < 1.0e-9);
    /// assert_eq!(p.dialect, "flashforge-gx");
    /// assert_eq!(p.output_format, "gx");
    /// assert!(p.start_gcode.contains("{hotend_temp_t1}"));
    /// assert!(p.end_gcode.contains("M104 S0 T1"));
    /// assert!(p.validate());
    /// ```
    pub fn dreamer_profile(
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> PrinterProfile {
        let mut p = PrinterProfile::default();
        p.id = if id.trim().is_empty() {
            "dreamer".into()
        } else {
            id.trim().into()
        };
        p.name = if name.trim().is_empty() {
            "FlashForge Dreamer".into()
        } else {
            name.trim().into()
        };
        p.model = Self::DREAMER_MODEL_ID.into();
        p.driver_id = Self::DRIVER_ID.into();
        p.extruder_count = 2;
        p.bed_width = 230.0;
        p.bed_depth = 150.0;
        p.bed_height = 140.0;
        p.origin_mode = OriginMode::Center;
        p.use_g1_for_travel = true;
        p.relative_extrusion = false;
        p.binary_fan = true;
        p.default_retract_length = 1.2;
        p.min_extrusion_step = 0.01;
        p.dialect = "flashforge-gx".into();
        p.output_format = "gx".into();
        p.transport = "flashforge-tcp".into();
        p.host = host.trim().into();
        p.port = if port > 0 { port } else { Self::DEFAULT_PORT };
        p.nozzle_diameter = 0.4;
        p.filament_diameter = 1.75;
        p.hotend_temp = 205;
        p.second_hotend_temp = 205;
        p.bed_temp = 60;
        p.max_hotend_temp = 240;
        p.max_bed_temp = 120;
        p.start_gcode = concat!(
            "M118 X{bound_x} Y{bound_y} Z{bound_z} T{initial_tool}\n",
            "M201 X800 Y800 Z100 E1000\n",
            "M203 X150 Y150 Z20 E60\n",
            "M205 X6.00 Y6.00 Z0.40 E2.50\n",
            "M140 S{bed_temp} T0\n",
            "M104 S{hotend_temp_t0} T0\n",
            "M104 S{hotend_temp_t1} T1\n",
            "M107\n",
            "G90\n",
            "M82\n",
            "G28\n",
            "M132 X Y Z A B\n",
            "G1 Z50.00 F400\n",
            "G161 X Y F3300\n",
            "M7 T0\n",
            "{wait_tools_gcode}\n",
            "{exhaust_fan_gcode}\n",
            "M907 X100 Y100 Z40 A100 B100\n",
            "M108 T{initial_tool}\n",
            "G92 E0\n",
        )
        .into();
        p.end_gcode = concat!(
            "M104 S0 T0\n",
            "M104 S0 T1\n",
            "M140 S0 T0\n",
            "G162 Z F1800\n",
            "G28 X Y\n",
            "M132 X Y A B\n",
            "M652\n",
            "M107\n",
            "G91\n",
            "M18\n",
        )
        .into();
        p
    }

    /// Returns true if `model_id` identifies a FlashForge Dreamer alias.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// assert!(FlashForge::is_dreamer_model("flashforge-dreamer"));
    /// assert!(FlashForge::is_dreamer_model("dreamer"));
    /// assert!(!FlashForge::is_dreamer_model("flashforge-adventurer-3-lite"));
    /// ```
    pub fn is_dreamer_model(model_id: &str) -> bool {
        let clean = model_id.trim().to_ascii_lowercase();
        clean == Self::DREAMER_MODEL_ID || clean == "dreamer"
    }

    /// Sanitizes a model or file name into a short ASCII `.gx` filename safe for `0:/user/`.
    ///
    /// Keeps only `[A-Za-z0-9_-]` in the stem and caps stem length at 20 characters so
    /// `0:/user/<name>.gx` stays safely under the firmware's 36-byte path limit.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// assert_eq!(
    ///     FlashForge::sanitize_filename("/tmp/My Cool Part (v2).stl"),
    ///     "My_Cool_Part__v2_.gx"
    /// );
    /// assert!(FlashForge::sanitize_filename("very_long_model_filename_exceeding_limit.gx").len() <= 23);
    /// assert!(FlashForge::sanitize_filename("...").ends_with(".gx"));
    /// ```
    pub fn sanitize_filename(raw: &str) -> String {
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
        let lower = base.to_ascii_lowercase();
        let trimmed = if lower.ends_with(".gcode") {
            &base[..base.len() - 6]
        } else if lower.ends_with(".stl") {
            &base[..base.len() - 4]
        } else if lower.ends_with(".gx") {
            &base[..base.len() - 3]
        } else {
            base
        };

        let mut stem = String::new();
        for ch in trimmed.chars() {
            if stem.len() >= 20 {
                break;
            }
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                stem.push(ch);
            } else {
                stem.push('_');
            }
        }
        if stem.is_empty() {
            stem.push_str("print");
        }
        format!("{stem}.gx")
    }

    /// Computes standard IEEE 802.3 CRC32 over `data`.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// assert_eq!(FlashForge::crc32(b"123456789"), 0xCBF4_3926);
    /// assert_eq!(FlashForge::crc32(&[]), 0);
    /// ```
    pub fn crc32(data: &[u8]) -> u32 {
        if data.is_empty() {
            return 0;
        }
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= byte as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        crc ^ 0xFFFF_FFFF
    }

    /// Renders an uncompressed 80x60 24-bit Windows BMP thumbnail (14,454 bytes).
    ///
    /// ```
    /// use gslicer::StlParser;
    /// use gslicer::drivers::FlashForge;
    /// let mut cube = StlParser::build_unit_cube(20.0);
    /// cube.center_on_bed_with_origin(150.0, 150.0, true);
    /// let bmp = FlashForge::render_thumbnail_bmp(Some(&cube), 150.0, 150.0, true);
    /// assert_eq!(bmp.len(), FlashForge::GX_BMP_SIZE);
    /// assert_eq!(&bmp[0..2], b"BM");
    /// ```
    pub fn render_thumbnail_bmp(
        mesh: Option<&Mesh>,
        bed_width: f64,
        bed_depth: f64,
        center_origin: bool,
    ) -> Vec<u8> {
        let mut bmp = vec![0u8; Self::GX_BMP_SIZE];

        // 14-byte BITMAPFILEHEADER
        bmp[0] = b'B';
        bmp[1] = b'M';
        write_u32_le(&mut bmp, 2, Self::GX_BMP_SIZE as u32);
        write_u32_le(&mut bmp, 10, 54);

        // 40-byte BITMAPINFOHEADER
        write_u32_le(&mut bmp, 14, 40);
        write_i32_le(&mut bmp, 18, Self::GX_BMP_WIDTH as i32);
        write_i32_le(&mut bmp, 22, Self::GX_BMP_HEIGHT as i32);
        write_u16_le(&mut bmp, 26, 1);
        write_u16_le(&mut bmp, 28, 24);
        write_u32_le(&mut bmp, 34, (Self::GX_BMP_WIDTH * Self::GX_BMP_HEIGHT * 3) as u32);
        write_i32_le(&mut bmp, 38, 2835);
        write_i32_le(&mut bmp, 42, 2835);

        for y in 0..Self::GX_BMP_HEIGHT as i32 {
            for x in 0..Self::GX_BMP_WIDTH as i32 {
                set_bmp_pixel(&mut bmp, x, y, 32, 36, 44);
            }
        }

        for bx in 6..(Self::GX_BMP_WIDTH as i32 - 6) {
            set_bmp_pixel(&mut bmp, bx, 6, 95, 105, 120);
            set_bmp_pixel(
                &mut bmp,
                bx,
                Self::GX_BMP_HEIGHT as i32 - 7,
                95,
                105,
                120,
            );
        }
        for by in 6..(Self::GX_BMP_HEIGHT as i32 - 6) {
            set_bmp_pixel(&mut bmp, 6, by, 95, 105, 120);
            set_bmp_pixel(
                &mut bmp,
                Self::GX_BMP_WIDTH as i32 - 7,
                by,
                95,
                105,
                120,
            );
        }

        if let Some(m) = mesh {
            if m.triangle_count() > 0 {
                let safe_w = if bed_width > 1.0 { bed_width } else { 150.0 };
                let safe_d = if bed_depth > 1.0 { bed_depth } else { 150.0 };
                let min_x = if center_origin { -safe_w * 0.5 } else { 0.0 };
                let min_y = if center_origin { -safe_d * 0.5 } else { 0.0 };

                let step = (m.triangles.len() / 8000).max(1);
                for tri in m.triangles.iter().step_by(step) {
                    let (x0, y0) = project_bmp_point(tri.v0, min_x, safe_w, min_y, safe_d);
                    let (x1, y1) = project_bmp_point(tri.v1, min_x, safe_w, min_y, safe_d);
                    let (x2, y2) = project_bmp_point(tri.v2, min_x, safe_w, min_y, safe_d);
                    draw_bmp_line(&mut bmp, x0, y0, x1, y1, 224, 144, 64);
                    draw_bmp_line(&mut bmp, x1, y1, x2, y2, 224, 144, 64);
                    draw_bmp_line(&mut bmp, x2, y2, x0, y0, 224, 144, 64);
                }
            }
        }
        bmp
    }

    /// Builds `GxMetadata` from sliced layers, G-code text, printer profile, and slice settings.
    ///
    /// ```
    /// use gslicer::{GCodeEmitter, MoveKind, SliceLayer, SliceSettings, ToolpathSegment, Vec2};
    /// use gslicer::drivers::FlashForge;
    /// let p = FlashForge::adventurer_3_lite_profile("adv3", "Adv3", "", 8899);
    /// let s = SliceSettings::default();
    /// let mut layer = SliceLayer::new(0, 0.2, 0.2);
    /// layer.toolpaths.push(ToolpathSegment::new(Vec2::new(-25.0, 0.0), Vec2::new(25.0, 0.0), MoveKind::Perimeter));
    /// let gcode = GCodeEmitter::emit(&[layer.clone()], &p, &s);
    /// let meta = FlashForge::build_gx_metadata(&[layer], &gcode, &p, &s);
    /// assert_eq!(meta.layer_height_um, 200);
    /// assert_eq!(meta.bed_temp, 60);
    /// assert_eq!(meta.right_temp, 205);
    /// assert!(meta.print_time_sec >= 1);
    /// assert!(meta.filament_mm_right > 0);
    /// ```
    pub fn build_gx_metadata(
        layers: &[SliceLayer],
        gcode: &str,
        profile: &PrinterProfile,
        settings: &SliceSettings,
    ) -> GxMetadata {
        let [right_mm, left_mm] = GCodeEmitter::estimate_filament_mm_by_tool(gcode);
        let left_active = left_mm > 0.0 || gcode.contains("M108 T1");
        let right_active = right_mm > 0.0 || !left_active || gcode.contains("M108 T0");
        GxMetadata {
            print_time_sec: GCodeEmitter::estimate_print_time_sec(layers, settings) as i32,
            filament_mm_right: right_mm.round() as i32,
            filament_mm_left: left_mm.round() as i32,
            multi_extruder: if left_active { 2 } else { 1 },
            layer_height_um: (settings.layer_height * 1000.0).round() as i16,
            shells: settings.perimeters as i16,
            print_speed: settings.print_speed.round() as i16,
            bed_temp: profile.bed_temp as i16,
            right_temp: if right_active {
                profile.effective_tool_temp(0) as i16
            } else {
                0
            },
            left_temp: if left_active {
                profile.effective_tool_temp(1) as i16
            } else {
                0
            },
        }
    }

    /// Packages ASCII G-code, metadata, and an 80x60 BMP thumbnail into a FlashForge `.gx` binary.
    ///
    /// ```
    /// use gslicer::drivers::{FlashForge, GxMetadata};
    /// let mut meta = GxMetadata::default();
    /// meta.print_time_sec = 123;
    /// meta.filament_mm_right = 456;
    /// let gx = FlashForge::encode_gx("G28\nM132 X Y Z A B\n", &meta, None, 150.0, 150.0, true);
    /// assert_eq!(gx.len(), FlashForge::GX_GCODE_OFFSET + "G28\nM132 X Y Z A B\n".len());
    /// let parsed = FlashForge::parse_gx_header(&gx).unwrap();
    /// assert_eq!(parsed.print_time_sec, 123);
    /// assert_eq!(parsed.filament_mm_right, 456);
    /// assert_eq!(FlashForge::extract_gx_gcode(&gx).unwrap(), "G28\nM132 X Y Z A B\n");
    /// ```
    pub fn encode_gx(
        gcode: &str,
        meta: &GxMetadata,
        mesh: Option<&Mesh>,
        bed_width: f64,
        bed_depth: f64,
        center_origin: bool,
    ) -> Vec<u8> {
        let bmp = Self::render_thumbnail_bmp(mesh, bed_width, bed_depth, center_origin);
        let gbytes = gcode.as_bytes();
        let mut out = vec![0u8; Self::GX_GCODE_OFFSET + gbytes.len()];

        let magic = b"xgcode 1.0\n\0";
        out[..magic.len()].copy_from_slice(magic);
        write_i32_le(&mut out, 12, 0);
        write_i32_le(&mut out, 16, Self::GX_HEADER_SIZE as i32);
        write_i32_le(&mut out, 20, Self::GX_GCODE_OFFSET as i32);
        write_i32_le(&mut out, 24, Self::GX_GCODE_OFFSET as i32);
        write_i32_le(&mut out, 28, meta.print_time_sec);
        write_i32_le(&mut out, 32, meta.filament_mm_right);
        write_i32_le(&mut out, 36, meta.filament_mm_left);
        write_i16_le(&mut out, 40, meta.multi_extruder);
        write_i16_le(&mut out, 42, meta.layer_height_um);
        write_i16_le(&mut out, 44, 0);
        write_i16_le(&mut out, 46, meta.shells);
        write_i16_le(&mut out, 48, meta.print_speed);
        write_i16_le(&mut out, 50, meta.bed_temp);
        write_i16_le(&mut out, 52, meta.right_temp);
        write_i16_le(&mut out, 54, meta.left_temp);
        out[56] = 0xFE;
        out[57] = 0xFE;

        out[Self::GX_HEADER_SIZE..Self::GX_HEADER_SIZE + Self::GX_BMP_SIZE].copy_from_slice(&bmp);
        if !gbytes.is_empty() {
            out[Self::GX_GCODE_OFFSET..].copy_from_slice(gbytes);
        }
        out
    }

    /// Validates and parses the 58-byte `xgcode 1.0` header from a `.gx` byte slice.
    pub fn parse_gx_header(data: &[u8]) -> Result<GxMetadata, DriverError> {
        if data.len() < Self::GX_GCODE_OFFSET {
            return Err(DriverError::InvalidData("GX file too short".into()));
        }
        if &data[..12] != b"xgcode 1.0\n\0" {
            return Err(DriverError::InvalidData(
                "Invalid xgcode 1.0 magic header".into(),
            ));
        }
        let bmp_start = read_i32_le(data, 16);
        let gcode_start = read_i32_le(data, 20) as usize;
        if bmp_start != Self::GX_HEADER_SIZE as i32
            || gcode_start < Self::GX_GCODE_OFFSET
            || gcode_start > data.len()
        {
            return Err(DriverError::InvalidData(
                "Invalid xgcode section offsets".into(),
            ));
        }

        Ok(GxMetadata {
            print_time_sec: read_i32_le(data, 28),
            filament_mm_right: read_i32_le(data, 32),
            filament_mm_left: read_i32_le(data, 36),
            multi_extruder: read_i16_le(data, 40),
            layer_height_um: read_i16_le(data, 42),
            shells: read_i16_le(data, 46),
            print_speed: read_i16_le(data, 48),
            bed_temp: read_i16_le(data, 50),
            right_temp: read_i16_le(data, 52),
            left_temp: read_i16_le(data, 54),
        })
    }

    /// Extracts the embedded ASCII/UTF-8 G-code payload from a `.gx` byte slice.
    pub fn extract_gx_gcode(data: &[u8]) -> Result<String, DriverError> {
        Self::parse_gx_header(data)?;
        let gcode_start = read_i32_le(data, 20) as usize;
        String::from_utf8(data[gcode_start..].to_vec())
            .map_err(|_| DriverError::InvalidData("Non-UTF8 G-code payload in .gx".into()))
    }

    /// Populates a pre-allocated 4,112-byte FlashForge TCP 8899 packet in-place.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let mut pkt = [0u8; FlashForge::PACKET_SIZE];
    /// FlashForge::fill_data_packet(&mut pkt, 3, b"HELLO").unwrap();
    /// let (counter, plen, crc) = FlashForge::parse_data_packet_header(&pkt).unwrap();
    /// assert_eq!(counter, 3);
    /// assert_eq!(plen, 5);
    /// assert_eq!(crc, FlashForge::crc32(b"HELLO"));
    /// assert_eq!(pkt[16 + 5], 0);
    /// ```
    pub fn fill_data_packet(
        pkt: &mut [u8],
        counter: u32,
        chunk: &[u8],
    ) -> Result<(), DriverError> {
        if pkt.len() != Self::PACKET_SIZE {
            return Err(DriverError::InvalidData(
                "Destination packet buffer must be 4112 bytes".into(),
            ));
        }
        if chunk.is_empty() || chunk.len() > Self::PACKET_PAYLOAD_SIZE {
            return Err(DriverError::InvalidData(
                "Packet chunk length must be in 1..=4096".into(),
            ));
        }
        pkt[0] = 0x5A;
        pkt[1] = 0x5A;
        pkt[2] = 0xA5;
        pkt[3] = 0xA5;
        write_u32_be(pkt, 4, counter);
        write_u32_be(pkt, 8, chunk.len() as u32);
        write_u32_be(pkt, 12, Self::crc32(chunk));
        pkt[16..16 + chunk.len()].copy_from_slice(chunk);
        if chunk.len() < Self::PACKET_PAYLOAD_SIZE {
            pkt[16 + chunk.len()..].fill(0);
        }
        Ok(())
    }

    /// Builds a 4,112-byte FlashForge TCP 8899 upload packet with CRC32 over unpadded payload.
    pub fn build_data_packet(counter: u32, chunk: &[u8]) -> Result<Vec<u8>, DriverError> {
        let mut pkt = vec![0u8; Self::PACKET_SIZE];
        Self::fill_data_packet(&mut pkt, counter, chunk)?;
        Ok(pkt)
    }

    /// Verifies a 4,112-byte FlashForge upload packet header and unpadded CRC32 checksum.
    pub fn parse_data_packet_header(packet: &[u8]) -> Option<(u32, u32, u32)> {
        if packet.len() != Self::PACKET_SIZE {
            return None;
        }
        if packet[0..4] != [0x5A, 0x5A, 0xA5, 0xA5] {
            return None;
        }
        let counter = read_u32_be(packet, 4);
        let length = read_u32_be(packet, 8);
        let checksum = read_u32_be(packet, 12);
        if length == 0 || length as usize > Self::PACKET_PAYLOAD_SIZE {
            return None;
        }
        let actual = Self::crc32(&packet[16..16 + length as usize]);
        if actual == checksum {
            Some((counter, length, checksum))
        } else {
            None
        }
    }

    /// Returns true when a response line marks command completion (`"ok"`, `"ok."`, `"N0000 ok"`).
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// assert!(FlashForge::is_ok_line("ok\r\n"));
    /// assert!(FlashForge::is_ok_line("ok."));
    /// assert!(FlashForge::is_ok_line("N0001 ok"));
    /// assert!(!FlashForge::is_ok_line("CMD M115 Received."));
    /// ```
    pub fn is_ok_line(line: &str) -> bool {
        let t = line.trim().to_ascii_lowercase();
        t == "ok" || t == "ok." || t.ends_with(" ok") || t.ends_with(" ok.")
    }

    /// Parses a `~M115` machine info response into `PrinterInfo`.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let resp = "CMD M115 Received.\nMachine Type: FlashForge Adventurer 3 Lite\nMachine Name: MyAdv3\nFirmware: V1.3.7\nSN: SNFF123456\nX: 150 Y: 150 Z: 150\nTool Count: 1\nMac Address: 88:A9:A7:00:11:22\nok\n";
    /// let info = FlashForge::parse_m115_response(resp);
    /// assert_eq!(info.machine_type, "FlashForge Adventurer 3 Lite");
    /// assert_eq!(info.machine_name, "MyAdv3");
    /// assert_eq!(info.firmware, "V1.3.7");
    /// assert_eq!(info.serial_number, "SNFF123456");
    /// assert_eq!((info.x_size, info.y_size, info.z_size), (150, 150, 150));
    /// assert_eq!(info.tool_count, 1);
    /// assert_eq!(info.mac_address, "88:A9:A7:00:11:22");
    /// ```
    pub fn parse_m115_response(text: &str) -> PrinterInfo {
        let mut info = PrinterInfo {
            raw_response: text.to_string(),
            ..Default::default()
        };
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(v) = line.strip_prefix("Machine Type:") {
                info.machine_type = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Machine Name:") {
                info.machine_name = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Firmware:") {
                info.firmware = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("SN:") {
                info.serial_number = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Tool Count:") {
                info.tool_count = v.trim().parse().unwrap_or(1);
            } else if let Some(v) = line.strip_prefix("Mac Address:") {
                info.mac_address = v.trim().to_string();
            } else if line.starts_with("X:") {
                info.x_size = extract_labeled_int(line, "X:");
                info.y_size = extract_labeled_int(line, "Y:");
                info.z_size = extract_labeled_int(line, "Z:");
            }
        }
        info
    }

    /// Parses a `~M119` status response into an existing `PrinterStatus`.
    ///
    /// ```
    /// use gslicer::PrinterStatus;
    /// use gslicer::drivers::FlashForge;
    /// let mut st = PrinterStatus::default();
    /// FlashForge::parse_m119_response(
    ///     "Endstop: X-max:0 Y-max:0 Z-min:0\nMachineStatus: BUILDING_FROM_SD\nMoveMode: MOVING\nCurrentFile: benchy.gx\nok\n",
    ///     &mut st,
    /// );
    /// assert_eq!(st.machine_status, "BUILDING_FROM_SD");
    /// assert_eq!(st.move_mode, "MOVING");
    /// assert_eq!(st.current_file, "benchy.gx");
    /// ```
    pub fn parse_m119_response(text: &str, status: &mut PrinterStatus) {
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(v) = line.strip_prefix("MachineStatus:") {
                status.machine_status = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("MoveMode:") {
                status.move_mode = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("CurrentFile:") {
                status.current_file = v.trim().to_string();
            }
        }
    }

    /// Parses a `~M105` temperature response (`T0`, optional `T1`, and `B`) into `PrinterStatus`.
    ///
    /// ```
    /// use gslicer::PrinterStatus;
    /// use gslicer::drivers::FlashForge;
    /// let mut st = PrinterStatus::default();
    /// FlashForge::parse_m105_response("CMD M105 Received.\nT0:204 /205 T1:198 /200 B:59/60\nok\n", &mut st);
    /// assert_eq!((st.nozzle_temp, st.nozzle_target), (204, 205));
    /// assert_eq!((st.nozzle_temp_t1, st.nozzle_target_t1), (198, 200));
    /// assert_eq!((st.bed_temp, st.bed_target), (59, 60));
    /// ```
    pub fn parse_m105_response(text: &str, status: &mut PrinterStatus) {
        if let Some((cur, tgt)) = parse_temp_pair(text, "T0:") {
            status.nozzle_temp = cur;
            status.nozzle_target = tgt;
        }
        if let Some((cur, tgt)) = parse_temp_pair(text, "T1:") {
            status.nozzle_temp_t1 = cur;
            status.nozzle_target_t1 = tgt;
        }
        if let Some((cur, tgt)) = parse_temp_pair(text, "B:") {
            status.bed_temp = cur;
            status.bed_target = tgt;
        }
    }

    /// Parses a `~M27` SD print progress response into an existing `PrinterStatus`.
    ///
    /// ```
    /// use gslicer::PrinterStatus;
    /// use gslicer::drivers::FlashForge;
    /// let mut st = PrinterStatus::default();
    /// FlashForge::parse_m27_response("CMD M27 Received.\nSD printing byte 1234/5678\nok\n", &mut st);
    /// assert_eq!((st.progress_bytes, st.total_bytes), (1234, 5678));
    /// ```
    pub fn parse_m27_response(text: &str, status: &mut PrinterStatus) {
        let Some(idx) = text.find("SD printing byte ") else {
            return;
        };
        let rest = text[idx + 17..].trim();
        let Some(slash) = rest.find('/') else {
            return;
        };
        let cur_str = rest[..slash].trim();
        let tail = rest[slash + 1..].trim();
        let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let (Ok(cur), Ok(tot)) = (cur_str.parse::<u64>(), digits.parse::<u64>()) {
            status.progress_bytes = cur;
            status.total_bytes = tot;
        }
    }

    /// Parses file entries returned by `~M661` on `0:/user/`.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let files = FlashForge::parse_m661_response("CMD M661 Received.\n0:/user/cube.gx\n0:/user/benchy.gx\nok\n");
    /// assert_eq!(files, vec!["0:/user/cube.gx", "0:/user/benchy.gx"]);
    /// ```
    pub fn parse_m661_response(text: &str) -> Vec<String> {
        let mut files = Vec::new();
        for raw in text.lines() {
            let mut line = raw.trim();
            if line.is_empty() || line.starts_with("CMD ") || Self::is_ok_line(line) {
                continue;
            }
            if line.starts_with('D') && line.len() > 2 && line.as_bytes()[1] == b':' {
                line = line[2..].trim();
            }
            if !line.is_empty() {
                files.push(line.to_string());
            }
        }
        files
    }

    /// Builds the 16-byte UDP multicast discovery probe for `225.0.0.9:19000`.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let probe = FlashForge::build_multicast_probe([192, 168, 1, 100]);
    /// assert_eq!(probe.len(), 16);
    /// assert_eq!(&probe[0..6], &[192, 168, 1, 100, 0x46, 0x50]);
    /// ```
    pub fn build_multicast_probe(local_ipv4: [u8; 4]) -> [u8; 16] {
        let mut pkt = [0u8; 16];
        pkt[..4].copy_from_slice(&local_ipv4);
        pkt[4] = 0x46;
        pkt[5] = 0x50;
        pkt
    }

    /// Parses a FlashForge UDP multicast or `HF-A11ASSISTHREAD` discovery reply.
    ///
    /// ```
    /// use gslicer::drivers::FlashForge;
    /// let hf = FlashForge::parse_discovery_reply(
    ///     b"192.168.1.50,88A9A7001122,Adventurer3Lite",
    ///     "192.168.1.50",
    /// ).unwrap();
    /// assert_eq!(hf.ip, "192.168.1.50");
    /// assert_eq!(hf.name, "Adventurer3Lite");
    /// assert_eq!(hf.serial_or_mac, "88A9A7001122");
    /// assert_eq!(hf.driver_id, FlashForge::DRIVER_ID);
    /// ```
    pub fn parse_discovery_reply(data: &[u8], sender_ip: &str) -> Option<DiscoveredPrinter> {
        if data.is_empty() {
            return None;
        }
        let text = String::from_utf8_lossy(data).trim().to_string();
        if text.contains(',') && text.len() >= 7 {
            let parts: Vec<&str> = text.split(',').collect();
            if parts.len() >= 2 && parts[0].trim().contains('.') {
                let name = parts
                    .get(2)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("FlashForge Printer");
                return Some(DiscoveredPrinter {
                    driver_id: Self::DRIVER_ID.into(),
                    model_id: Self::ADVENTURER_3_LITE_MODEL_ID.into(),
                    ip: parts[0].trim().into(),
                    port: Self::DEFAULT_PORT,
                    serial_or_mac: parts[1].trim().into(),
                    name: name.into(),
                    raw_response: text,
                });
            }
        }
        let name: String = data
            .iter()
            .take(64)
            .take_while(|&&b| b != 0)
            .filter(|&&b| (32..=126).contains(&b))
            .map(|&b| b as char)
            .collect();
        let clean_name = name.trim();
        Some(DiscoveredPrinter {
            driver_id: Self::DRIVER_ID.into(),
            model_id: Self::ADVENTURER_3_LITE_MODEL_ID.into(),
            ip: sender_ip.into(),
            port: Self::DEFAULT_PORT,
            serial_or_mac: String::new(),
            name: if clean_name.is_empty() {
                "FlashForge Printer".into()
            } else {
                clean_name.into()
            },
            raw_response: clean_name.into(),
        })
    }
}

/// Built-in GSlicer `PrinterDriver` implementation for FlashForge printers.
///
/// ```
/// use gslicer::PrinterDriver;
/// use gslicer::drivers::{FlashForge, FlashForgeDriver};
/// let drv = FlashForgeDriver;
/// assert_eq!(drv.driver_id(), "flashforge");
/// assert!(drv.supports_model("adventurer-3-lite"));
/// assert!(drv.matches_output_path("cube.gx"));
/// assert!(!drv.matches_output_path("cube.gcode"));
/// assert_eq!(drv.default_port(), 8899);
/// let prof = drv.create_profile("adventurer-3-lite", "ff1", "Lab Adv3", "192.168.1.50", 0).unwrap();
/// assert_eq!(prof.driver_id, FlashForge::DRIVER_ID);
/// assert_eq!(prof.port, 8899);
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct FlashForgeDriver;

impl PrinterDriver for FlashForgeDriver {
    fn driver_id(&self) -> &'static str {
        FlashForge::DRIVER_ID
    }

    fn display_name(&self) -> &'static str {
        "FlashForge"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        vec![
            PrinterModelInfo::new(
                FlashForge::ADVENTURER_3_LITE_MODEL_ID,
                "FlashForge Adventurer 3 Lite",
                "FlashForge",
                "150x150x150 mm center-origin, .gx format, TCP port 8899",
                FlashForge::DEFAULT_PORT,
                FlashForge::DRIVER_ID,
            ),
            PrinterModelInfo::new(
                FlashForge::DREAMER_MODEL_ID,
                "FlashForge Dreamer",
                "FlashForge",
                "230x150x140 mm center-origin, dual extruder, .gx format, TCP port 8899",
                FlashForge::DEFAULT_PORT,
                FlashForge::DRIVER_ID,
            ),
        ]
    }

    fn supports_model(&self, model_id: &str) -> bool {
        FlashForge::is_adventurer_3_lite_model(model_id) || FlashForge::is_dreamer_model(model_id)
    }

    fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError> {
        if FlashForge::is_adventurer_3_lite_model(model_id) {
            Ok(FlashForge::adventurer_3_lite_profile(id, name, host, port))
        } else if FlashForge::is_dreamer_model(model_id) {
            Ok(FlashForge::dreamer_profile(id, name, host, port))
        } else {
            Err(DriverError::ModelNotFound(format!(
                "Unsupported FlashForge printer model: {model_id}"
            )))
        }
    }

    fn matches_output_path(&self, path: &str) -> bool {
        path.trim().to_ascii_lowercase().ends_with(".gx")
    }

    fn default_port(&self) -> u16 {
        FlashForge::DEFAULT_PORT
    }

    fn sanitize_remote_filename(&self, raw: &str, _profile: &PrinterProfile) -> String {
        FlashForge::sanitize_filename(raw)
    }

    fn package_payload(
        &self,
        layers: &[SliceLayer],
        gcode: &str,
        profile: &PrinterProfile,
        settings: &SliceSettings,
        mesh: Option<&Mesh>,
    ) -> Result<Vec<u8>, DriverError> {
        let meta = FlashForge::build_gx_metadata(layers, gcode, profile, settings);
        Ok(FlashForge::encode_gx(
            gcode,
            &meta,
            mesh,
            profile.bed_width,
            profile.bed_depth,
            profile.uses_center_origin(),
        ))
    }

    fn supports_network(&self) -> bool {
        true
    }
}

/// Operation executed by a sans-I/O `FlashForgeSession`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlashForgeOp {
    FetchInfo,
    FetchStatus,
    ListFiles,
    Upload {
        filename: String,
        data: Vec<u8>,
        start_after: bool,
    },
    StartPrint {
        filename: String,
    },
    Pause,
    Resume,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionPhase {
    SendM601,
    WaitM601,
    OpStart,
    WaitM115,
    WaitStatusM119,
    WaitStatusM105,
    WaitStatusM27,
    WaitM661,
    WaitM28,
    SendUploadChunk,
    WaitLegacyPacketAck,
    WaitM29,
    WaitM23,
    WaitStartM119,
    WaitM24AfterStart,
    WaitSimpleCmd,
    SendM602,
    WaitM602,
    Finished,
}

/// Sans-I/O state machine driving the FlashForge TCP 8899 protocol for WASM and native clients.
///
/// ```
/// use gslicer::DriverAction;
/// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
/// let mut s = FlashForgeSession::new(FlashForgeOp::FetchStatus);
/// assert!(matches!(s.poll(), DriverAction::SendBytes { .. }));
/// assert_eq!(s.poll(), DriverAction::NeedInput);
/// s.feed(b"CMD M601 Received.\nControl Success.\nok\n");
/// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M119
/// s.feed(b"MachineStatus: READY\nMoveMode: READY\nCurrentFile: \nok\n");
/// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M105
/// s.feed(b"T0:25 /0 B:24/0\nok\n");
/// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M27
/// s.feed(b"SD printing byte 0/0\nok\n");
/// assert!(matches!(s.poll(), DriverAction::Status { .. }));
/// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M602
/// s.feed(b"ok\n");
/// assert!(matches!(s.poll(), DriverAction::Done { .. }));
/// ```
#[derive(Debug)]
pub struct FlashForgeSession {
    op: FlashForgeOp,
    phase: SessionPhase,
    use_raw_upload: bool,
    rx_buf: Vec<u8>,
    queued_actions: VecDeque<DriverAction>,
    status: PrinterStatus,
    upload_offset: usize,
    packet_counter: u32,
    remote_name: String,
    done_message: String,
}

impl FlashForgeSession {
    /// Creates a new sans-I/O session for `op`.
    pub fn new(op: FlashForgeOp) -> Self {
        Self {
            op,
            phase: SessionPhase::SendM601,
            use_raw_upload: false,
            rx_buf: Vec::new(),
            queued_actions: VecDeque::new(),
            status: PrinterStatus::default(),
            upload_offset: 0,
            packet_counter: 0,
            remote_name: String::new(),
            done_message: String::new(),
        }
    }

    /// Feeds raw incoming bytes from the printer TCP stream into the session.
    pub fn feed(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.rx_buf.extend_from_slice(bytes);
        }
    }

    /// Returns true once the print job has already been committed (past `~M23`) and the
    /// session is only verifying start or logging out (`~M602`), so an early TCP close
    /// by the printer should not be surfaced as an upload failure.
    ///
    /// ```
    /// use gslicer::DriverAction;
    /// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
    /// let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
    ///     filename: "cube.gx".into(),
    ///     data: b"G28\n".to_vec(),
    ///     start_after: true,
    /// });
    /// assert!(!s.is_post_commit_closing());
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    /// s.feed(b"Control Success V2.1.\nok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // raw data
    /// assert!(matches!(s.poll(), DriverAction::Progress { .. })); // upload progress
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M29
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M23
    /// assert!(!s.is_post_commit_closing());
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M119
    /// assert!(s.is_post_commit_closing());
    /// assert_eq!(s.done_message(), "Started print cube.gx");
    /// ```
    pub fn is_post_commit_closing(&self) -> bool {
        matches!(
            self.phase,
            SessionPhase::WaitStartM119
                | SessionPhase::WaitM24AfterStart
                | SessionPhase::SendM602
                | SessionPhase::WaitM602
                | SessionPhase::Finished
        )
    }

    /// Returns the completion message built for this session.
    pub fn done_message(&self) -> &str {
        &self.done_message
    }

    /// Returns a human-readable label for the current protocol phase.
    pub fn phase_label(&self) -> &'static str {
        match self.phase {
            SessionPhase::SendM601 | SessionPhase::WaitM601 => "M601 login",
            SessionPhase::OpStart => "command start",
            SessionPhase::WaitM115 => "M115 info",
            SessionPhase::WaitStatusM119 => "M119 status",
            SessionPhase::WaitStatusM105 => "M105 temps",
            SessionPhase::WaitStatusM27 => "M27 progress",
            SessionPhase::WaitM661 => "M661 files",
            SessionPhase::WaitM28 => "M28 upload open",
            SessionPhase::SendUploadChunk => "uploading data",
            SessionPhase::WaitLegacyPacketAck => "waiting packet ack",
            SessionPhase::WaitM29 => "M29 finish upload",
            SessionPhase::WaitM23 => "M23 start print",
            SessionPhase::WaitStartM119 => "M119 verify start",
            SessionPhase::WaitM24AfterStart => "M24 start",
            SessionPhase::WaitSimpleCmd => "command reply",
            SessionPhase::SendM602 | SessionPhase::WaitM602 => "M602 logout",
            SessionPhase::Finished => "finished",
        }
    }

    /// Returns `(sent_bytes, total_bytes)` when executing an upload operation.
    pub fn upload_progress(&self) -> Option<(usize, usize)> {
        match &self.op {
            FlashForgeOp::Upload { data, .. } => Some((self.upload_offset, data.len())),
            _ => None,
        }
    }

    /// Returns true while a V2.1 raw upload still has file data chunks left to send.
    ///
    /// ```
    /// use gslicer::DriverAction;
    /// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
    /// let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
    ///     filename: "cube.gx".into(),
    ///     data: vec![b'G'; 10_000],
    ///     start_after: true,
    /// });
    /// assert!(!s.is_raw_upload_streaming());
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    /// s.feed(b"Control Success V2.1.\nok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // 8192-byte chunk
    /// assert!(s.is_raw_upload_streaming());
    /// assert!(!s.is_awaiting_raw_m29());
    /// ```
    pub fn is_raw_upload_streaming(&self) -> bool {
        self.phase == SessionPhase::SendUploadChunk
            && self.use_raw_upload
            && matches!(&self.op, FlashForgeOp::Upload { data, .. } if self.upload_offset < data.len())
    }

    /// Returns true once all V2.1 raw file bytes have been queued and the next
    /// `poll()` call will emit `~M29\r\n`.
    ///
    /// ```
    /// use gslicer::DriverAction;
    /// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
    /// let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
    ///     filename: "cube.gx".into(),
    ///     data: b"G28\n".to_vec(),
    ///     start_after: true,
    /// });
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    /// s.feed(b"Control Success V2.1.\nok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // raw data
    /// assert!(matches!(s.poll(), DriverAction::Progress { .. }));
    /// assert!(s.is_awaiting_raw_m29());
    /// assert!(!s.is_raw_upload_streaming());
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M29
    /// assert!(!s.is_awaiting_raw_m29());
    /// ```
    pub fn is_awaiting_raw_m29(&self) -> bool {
        self.phase == SessionPhase::SendUploadChunk
            && self.use_raw_upload
            && matches!(&self.op, FlashForgeOp::Upload { data, .. } if self.upload_offset >= data.len())
    }

    /// Returns true while the session is waiting for the printer's `~M29` save reply.
    ///
    /// ```
    /// use gslicer::DriverAction;
    /// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
    /// let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
    ///     filename: "cube.gx".into(),
    ///     data: b"G28\n".to_vec(),
    ///     start_after: false,
    /// });
    /// assert!(!s.is_waiting_m29());
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    /// s.feed(b"Control Success V2.1.\nok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // raw data
    /// assert!(matches!(s.poll(), DriverAction::Progress { .. }));
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M29
    /// assert!(s.is_waiting_m29());
    /// ```
    pub fn is_waiting_m29(&self) -> bool {
        self.phase == SessionPhase::WaitM29
    }

    /// Re-emits `~M29\r\n` while stuck in `WaitM29`.
    ///
    /// V2.1 firmware can discard an early `~M29` coalesced in its `recv()` buffer with the tail
    /// of `~M28` raw data, leaving the printer idle in command mode without sending `ok`.
    ///
    /// ```
    /// use gslicer::DriverAction;
    /// use gslicer::drivers::{FlashForgeOp, FlashForgeSession};
    /// let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
    ///     filename: "cube.gx".into(),
    ///     data: b"G28\n".to_vec(),
    ///     start_after: false,
    /// });
    /// assert!(s.retry_m29().is_none());
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    /// s.feed(b"Control Success V2.1.\nok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    /// s.feed(b"ok\n");
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // raw data
    /// assert!(matches!(s.poll(), DriverAction::Progress { .. }));
    /// assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M29
    /// assert!(matches!(s.retry_m29(), Some(DriverAction::SendBytes { bytes, .. }) if bytes == b"~M29\r\n"));
    /// ```
    pub fn retry_m29(&mut self) -> Option<DriverAction> {
        if self.phase == SessionPhase::WaitM29 {
            Some(send_cmd("M29"))
        } else {
            None
        }
    }

    /// Advances the protocol state machine and returns the next `DriverAction`.
    pub fn poll(&mut self) -> DriverAction {
        if let Some(act) = self.queued_actions.pop_front() {
            return act;
        }

        loop {
            match self.phase {
                SessionPhase::SendM601 => {
                    self.phase = SessionPhase::WaitM601;
                    return send_cmd("M601 S1");
                }
                SessionPhase::WaitM601 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    let lower = reply.to_ascii_lowercase();
                    if lower.contains("control failed") {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: format!(
                                "Printer refused control session (~M601 S1): {}",
                                reply.trim()
                            ),
                        };
                    }
                    if lower.contains("v2.1") {
                        self.use_raw_upload = true;
                    }
                    self.phase = SessionPhase::OpStart;
                }
                SessionPhase::OpStart => match &self.op {
                    FlashForgeOp::FetchInfo => {
                        self.phase = SessionPhase::WaitM115;
                        return send_cmd("M115");
                    }
                    FlashForgeOp::FetchStatus => {
                        self.status = PrinterStatus::default();
                        self.phase = SessionPhase::WaitStatusM119;
                        return send_cmd("M119");
                    }
                    FlashForgeOp::ListFiles => {
                        self.phase = SessionPhase::WaitM661;
                        return send_cmd("M661");
                    }
                    FlashForgeOp::Upload { filename, data, .. } => {
                        if data.is_empty() {
                            self.phase = SessionPhase::Finished;
                            return DriverAction::Error {
                                message: "Cannot upload empty file".into(),
                            };
                        }
                        self.remote_name = FlashForge::sanitize_filename(filename);
                        self.upload_offset = 0;
                        self.packet_counter = 0;
                        let cmd = format!("M28 {} 0:/user/{}", data.len(), self.remote_name);
                        self.phase = SessionPhase::WaitM28;
                        return send_cmd(&cmd);
                    }
                    FlashForgeOp::StartPrint { filename } => {
                        self.remote_name = FlashForge::sanitize_filename(filename);
                        let cmd = format!("M23 0:/user/{}", self.remote_name);
                        self.phase = SessionPhase::WaitM23;
                        return send_cmd(&cmd);
                    }
                    FlashForgeOp::Pause => {
                        self.done_message = "Paused print (~M25)".into();
                        self.phase = SessionPhase::WaitSimpleCmd;
                        return send_cmd("M25");
                    }
                    FlashForgeOp::Resume => {
                        self.done_message = "Resumed print (~M24)".into();
                        self.phase = SessionPhase::WaitSimpleCmd;
                        return send_cmd("M24");
                    }
                    FlashForgeOp::Cancel => {
                        self.done_message = "Cancelled print (~M26)".into();
                        self.phase = SessionPhase::WaitSimpleCmd;
                        return send_cmd("M26");
                    }
                },
                SessionPhase::WaitM115 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    let info = FlashForge::parse_m115_response(&reply);
                    self.done_message = "Fetched printer info".into();
                    self.phase = SessionPhase::SendM602;
                    return DriverAction::Info { info };
                }
                SessionPhase::WaitStatusM119 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    FlashForge::parse_m119_response(&reply, &mut self.status);
                    self.phase = SessionPhase::WaitStatusM105;
                    return send_cmd("M105");
                }
                SessionPhase::WaitStatusM105 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    FlashForge::parse_m105_response(&reply, &mut self.status);
                    self.phase = SessionPhase::WaitStatusM27;
                    return send_cmd("M27");
                }
                SessionPhase::WaitStatusM27 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    FlashForge::parse_m27_response(&reply, &mut self.status);
                    self.done_message = "Fetched printer status".into();
                    self.phase = SessionPhase::SendM602;
                    return DriverAction::Status {
                        status: self.status.clone(),
                    };
                }
                SessionPhase::WaitM661 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    let files = FlashForge::parse_m661_response(&reply);
                    self.done_message = format!("Listed {} files", files.len());
                    self.phase = SessionPhase::SendM602;
                    return DriverAction::Files { files };
                }
                SessionPhase::WaitM28 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    if reply_indicates_failure(&reply, &self.remote_name) {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: format!("Printer rejected M28 upload open: {}", reply.trim()),
                        };
                    }
                    self.phase = SessionPhase::SendUploadChunk;
                }
                SessionPhase::SendUploadChunk => {
                    let FlashForgeOp::Upload { data, .. } = &self.op else {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: "Internal upload state mismatch".into(),
                        };
                    };
                    if self.upload_offset >= data.len() {
                        self.phase = SessionPhase::WaitM29;
                        return send_cmd("M29");
                    }

                    let remaining = data.len() - self.upload_offset;
                    if self.use_raw_upload {
                        let chunk_len = remaining.min(FlashForge::RAW_CHUNK_SIZE);
                        let bytes =
                            data[self.upload_offset..self.upload_offset + chunk_len].to_vec();
                        self.upload_offset += chunk_len;
                        self.packet_counter += 1;
                        self.queued_actions.push_back(DriverAction::Progress {
                            sent: self.upload_offset as u64,
                            total: data.len() as u64,
                        });
                        return send_raw(bytes);
                    } else {
                        let chunk_len = remaining.min(FlashForge::PACKET_PAYLOAD_SIZE);
                        let chunk = &data[self.upload_offset..self.upload_offset + chunk_len];
                        let pkt = match FlashForge::build_data_packet(self.packet_counter, chunk) {
                            Ok(pkt) => pkt,
                            Err(e) => {
                                self.phase = SessionPhase::Finished;
                                return DriverAction::Error {
                                    message: e.to_string(),
                                };
                            }
                        };
                        self.upload_offset += chunk_len;
                        self.packet_counter += 1;
                        self.phase = SessionPhase::WaitLegacyPacketAck;
                        return send_raw(pkt);
                    }
                }
                SessionPhase::WaitLegacyPacketAck => {
                    let Some(ack) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    let lower = ack.to_ascii_lowercase();
                    if lower.contains("error") || lower.contains("resend") {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: format!(
                                "Packet {} rejected: {ack}",
                                self.packet_counter.saturating_sub(1)
                            ),
                        };
                    }
                    let total = match &self.op {
                        FlashForgeOp::Upload { data, .. } => data.len() as u64,
                        _ => 0,
                    };
                    self.phase = SessionPhase::SendUploadChunk;
                    return DriverAction::Progress {
                        sent: self.upload_offset as u64,
                        total,
                    };
                }
                SessionPhase::WaitM29 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    if reply_indicates_failure(&reply, &self.remote_name) {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: format!(
                                "Printer rejected M29 finish upload: {}",
                                reply.trim()
                            ),
                        };
                    }
                    let start_after = matches!(
                        self.op,
                        FlashForgeOp::Upload {
                            start_after: true,
                            ..
                        }
                    );
                    if start_after {
                        let cmd = format!("M23 0:/user/{}", self.remote_name);
                        self.phase = SessionPhase::WaitM23;
                        return send_cmd(&cmd);
                    }
                    self.done_message = format!("Uploaded {}", self.remote_name);
                    self.phase = SessionPhase::SendM602;
                }
                SessionPhase::WaitM23 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    let lower = reply.to_ascii_lowercase();
                    if lower.contains("cmd m29") && !lower.contains("m23") {
                        continue;
                    }
                    if reply_indicates_failure(&reply, &self.remote_name) || m23_reports_zero_size(&reply) {
                        self.phase = SessionPhase::Finished;
                        return DriverAction::Error {
                            message: format!("Printer rejected M23 start print: {}", reply.trim()),
                        };
                    }
                    self.done_message = format!("Started print {}", self.remote_name);
                    self.status = PrinterStatus::default();
                    self.phase = SessionPhase::WaitStartM119;
                    return send_cmd("M119");
                }
                SessionPhase::WaitStartM119 => {
                    let Some(reply) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    FlashForge::parse_m119_response(&reply, &mut self.status);
                    if self.status.machine_status != "BUILDING_FROM_SD" {
                        self.phase = SessionPhase::WaitM24AfterStart;
                        return send_cmd("M24");
                    }
                    self.done_message = format!("Started print {}", self.remote_name);
                    self.phase = SessionPhase::SendM602;
                }
                SessionPhase::WaitM24AfterStart => {
                    let Some(_) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    self.done_message = format!("Started print {}", self.remote_name);
                    self.phase = SessionPhase::SendM602;
                }
                SessionPhase::WaitSimpleCmd => {
                    let Some(_) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    self.phase = SessionPhase::SendM602;
                }
                SessionPhase::SendM602 => {
                    self.phase = SessionPhase::WaitM602;
                    return send_cmd("M602");
                }
                SessionPhase::WaitM602 => {
                    let Some(_) = self.take_reply() else {
                        return DriverAction::NeedInput;
                    };
                    self.phase = SessionPhase::Finished;
                    return DriverAction::Done {
                        message: self.done_message.clone(),
                        remote_filename: if self.remote_name.is_empty() {
                            None
                        } else {
                            Some(self.remote_name.clone())
                        },
                    };
                }
                SessionPhase::Finished => {
                    return DriverAction::Done {
                        message: self.done_message.clone(),
                        remote_filename: if self.remote_name.is_empty() {
                            None
                        } else {
                            Some(self.remote_name.clone())
                        },
                    };
                }
            }
        }
    }

    fn take_reply(&mut self) -> Option<String> {
        let mut scan_pos = 0usize;
        while let Some(rel_nl) = self.rx_buf[scan_pos..].iter().position(|&b| b == b'\n') {
            let line_end = scan_pos + rel_nl + 1;
            let line = String::from_utf8_lossy(&self.rx_buf[scan_pos..line_end]);
            if FlashForge::is_ok_line(&line) {
                let raw: Vec<u8> = self.rx_buf.drain(..line_end).collect();
                return Some(String::from_utf8_lossy(&raw).into_owned());
            }
            scan_pos = line_end;
        }
        None
    }
}

fn m23_reports_zero_size(reply: &str) -> bool {
    let lower = reply.to_ascii_lowercase();
    let Some(idx) = lower.find("size:") else {
        return false;
    };
    let rest = lower[idx + 5..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    !digits.is_empty() && digits.chars().all(|c| c == '0')
}

fn reply_indicates_failure(reply: &str, remote_name: &str) -> bool {
    let mut lower = reply.to_ascii_lowercase();
    let remote_lower = remote_name.to_ascii_lowercase();
    if !remote_lower.is_empty() {
        lower = lower.replace(&remote_lower, "");
    }
    lower.contains("error")
        || lower.contains("fail")
        || lower.contains("cannot ")
        || lower.contains("can't ")
        || lower.contains("not found")
}

fn send_cmd(cmd: &str) -> DriverAction {
    let clean = cmd.trim().strip_prefix('~').unwrap_or(cmd.trim());
    let wire = format!("~{clean}\r\n").into_bytes();
    send_raw(wire)
}

fn send_raw(bytes: Vec<u8>) -> DriverAction {
    let byte_length = bytes.len();
    DriverAction::SendBytes { bytes, byte_length }
}

fn set_bmp_pixel(bmp: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8) {
    if x < 0
        || x >= FlashForge::GX_BMP_WIDTH as i32
        || y < 0
        || y >= FlashForge::GX_BMP_HEIGHT as i32
    {
        return;
    }
    let offset = 54 + ((y as usize) * FlashForge::GX_BMP_WIDTH + (x as usize)) * 3;
    bmp[offset] = b;
    bmp[offset + 1] = g;
    bmp[offset + 2] = r;
}

fn project_bmp_point(v: Vec3, min_x: f64, span_x: f64, min_y: f64, span_y: f64) -> (i32, i32) {
    let nx = (v.x - min_x) / span_x;
    let ny = (v.y - min_y) / span_y;
    let fx = 8.0 + nx * (FlashForge::GX_BMP_WIDTH as f64 - 16.0);
    let fy = 8.0 + ny * (FlashForge::GX_BMP_HEIGHT as f64 - 16.0) + (v.z * 0.15).min(10.0);
    (fx.round() as i32, fy.round() as i32)
}

#[allow(clippy::too_many_arguments)]
fn draw_bmp_line(bmp: &mut [u8], x0: i32, y0: i32, x1: i32, y1: i32, r: u8, g: u8, b: u8) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut cx = x0;
    let mut cy = y0;
    loop {
        set_bmp_pixel(bmp, cx, cy, r, g, b);
        if cx == x1 && cy == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            cx += sx;
        }
        if e2 <= dx {
            err += dx;
            cy += sy;
        }
    }
}

fn extract_labeled_int(line: &str, label: &str) -> i32 {
    let Some(idx) = line.find(label) else {
        return 0;
    };
    let sub = line[idx + label.len()..].trim();
    let digits: String = sub.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn parse_temp_pair(text: &str, prefix: &str) -> Option<(i32, i32)> {
    let idx = text.find(prefix)?;
    let sub = text[idx + prefix.len()..].trim();
    let slash = sub.find('/')?;
    let cur_str = sub[..slash].trim();
    let tail = sub[slash + 1..].trim();
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    Some((cur_str.parse().ok()?, digits.parse().ok()?))
}

fn write_u16_le(buf: &mut [u8], offset: usize, val: u16) {
    buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
}

fn write_i16_le(buf: &mut [u8], offset: usize, val: i16) {
    write_u16_le(buf, offset, val as u16);
}

fn read_i16_le(buf: &[u8], offset: usize) -> i16 {
    i16::from_le_bytes([buf[offset], buf[offset + 1]])
}

fn write_u32_le(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
}

fn write_i32_le(buf: &mut [u8], offset: usize, val: i32) {
    write_u32_le(buf, offset, val as u32);
}

fn read_i32_le(buf: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn write_u32_be(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_be_bytes());
}

fn read_u32_be(buf: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

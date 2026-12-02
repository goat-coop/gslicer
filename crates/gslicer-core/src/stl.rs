//! Binary and ASCII STL 3D mesh parser and serializer.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::geometry::{Mesh, Triangle, Vec3};

/// Error returned when loading or parsing STL data fails.
///
/// ```
/// use gslicer_core::StlError;
/// let err = StlError::InvalidHeader("bad header".into());
/// assert!(err.to_string().contains("bad header"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StlError {
    InvalidHeader(String),
    TruncatedFile(String),
    MalformedAscii(String),
    EmptyMesh(String),
    IoFailed(String),
}

impl fmt::Display for StlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader(msg) => write!(f, "Invalid STL header: {msg}"),
            Self::TruncatedFile(msg) => write!(f, "Truncated STL file: {msg}"),
            Self::MalformedAscii(msg) => write!(f, "Malformed ASCII STL: {msg}"),
            Self::EmptyMesh(msg) => write!(f, "Empty STL mesh: {msg}"),
            Self::IoFailed(msg) => write!(f, "STL I/O failed: {msg}"),
        }
    }
}

impl std::error::Error for StlError {}

/// Parser and serializer for binary and ASCII STL 3D mesh files.
///
/// ```
/// use gslicer_core::StlParser;
/// let cube = StlParser::build_unit_cube(10.0);
/// let bytes = StlParser::write_binary_bytes(&cube);
/// let loaded = StlParser::parse_bytes(&bytes, "cube").unwrap();
/// assert_eq!(loaded.triangle_count(), 12);
/// ```
pub struct StlParser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsciiState {
    ExpectSolid,
    InSolid,
    ExpectOuterLoop,
    InLoop,
    ExpectEndFacet,
    AfterEndSolid,
}

impl StlParser {
    /// Returns true if `data` matches binary STL layout (`84 + 50 * triangle_count` bytes).
    ///
    /// Binary STL files whose 80-byte header happens to begin with `"solid"` are
    /// still detected as binary when the byte length matches the header triangle count.
    ///
    /// ```
    /// use gslicer_core::StlParser;
    /// assert!(!StlParser::is_binary_stl(&[0u8; 83]));
    /// let cube = StlParser::build_unit_cube(10.0);
    /// let mut bin = StlParser::write_binary_bytes(&cube);
    /// assert!(StlParser::is_binary_stl(&bin));
    /// let fake = b"solid fake_ascii_header";
    /// bin[..fake.len()].copy_from_slice(fake);
    /// assert!(StlParser::is_binary_stl(&bin));
    /// let ascii = b"solid tri\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 0\n      vertex 1 0 0\n      vertex 0 1 0\n    endloop\n  endfacet\nendsolid tri\n";
    /// assert!(!StlParser::is_binary_stl(ascii));
    /// ```
    pub fn is_binary_stl(data: &[u8]) -> bool {
        if data.len() < 84 {
            return false;
        }
        let count = read_uint32_le(data, 80) as u64;
        let expected = 84u64.saturating_add(count.saturating_mul(50));
        data.len() as u64 == expected
    }

    /// Reads a 32-bit IEEE 754 little-endian float from `data` starting at `offset`.
    ///
    /// ```
    /// use gslicer_core::StlParser;
    /// let mut buf = [0u8; 8];
    /// StlParser::write_float_le(&mut buf, 2, -12.375);
    /// let val = StlParser::read_float_le(&buf, 2);
    /// assert!((val - (-12.375)).abs() < 1.0e-6);
    /// ```
    pub fn read_float_le(data: &[u8], offset: usize) -> f32 {
        let bytes: [u8; 4] = [
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ];
        f32::from_le_bytes(bytes)
    }

    /// Writes a 32-bit IEEE 754 float in little-endian byte order into `data` at `offset`.
    ///
    /// ```
    /// use gslicer_core::StlParser;
    /// let mut buf = [0u8; 4];
    /// StlParser::write_float_le(&mut buf, 0, 1.0);
    /// assert_eq!(buf, [0x00, 0x00, 0x80, 0x3F]);
    /// assert!((StlParser::read_float_le(&buf, 0) - 1.0).abs() < 1.0e-6);
    /// ```
    pub fn write_float_le(data: &mut [u8], offset: usize, val: f32) {
        let bytes = val.to_le_bytes();
        data[offset..offset + 4].copy_from_slice(&bytes);
    }

    /// Parses a binary STL byte slice into a `Mesh`.
    ///
    /// ```
    /// use gslicer_core::{StlError, StlParser};
    /// let cube = StlParser::build_unit_cube(20.0);
    /// let bytes = StlParser::write_binary_bytes(&cube);
    /// let parsed = StlParser::parse_binary(&bytes, "cube").unwrap();
    /// assert_eq!(parsed.name, "cube");
    /// assert_eq!(parsed.triangle_count(), 12);
    /// assert!(matches!(
    ///     StlParser::parse_binary(&bytes[..100], "bad"),
    ///     Err(StlError::TruncatedFile(_))
    /// ));
    /// ```
    pub fn parse_binary(data: &[u8], name: &str) -> Result<Mesh, StlError> {
        if data.len() < 84 {
            return Err(StlError::InvalidHeader(
                "Binary STL requires at least 84 bytes".into(),
            ));
        }
        let count = read_uint32_le(data, 80);
        if count == 0 {
            return Err(StlError::EmptyMesh(
                "Binary STL contains 0 triangles".into(),
            ));
        }
        let required = 84u64 + (count as u64) * 50;
        if (data.len() as u64) < required {
            return Err(StlError::TruncatedFile(format!(
                "Binary STL truncated: expected {required} bytes, got {}",
                data.len()
            )));
        }

        let mut mesh = Mesh::new(name);
        mesh.triangles.reserve(count as usize);
        for i in 0..count as usize {
            let offset = 84 + i * 50;
            let n = read_vec3_le(data, offset);
            let v0 = read_vec3_le(data, offset + 12);
            let v1 = read_vec3_le(data, offset + 24);
            let v2 = read_vec3_le(data, offset + 36);
            let mut tri = Triangle::with_normal(v0, v1, v2, n);
            if tri.normal.length() <= 1.0e-6 {
                tri.normal = tri.compute_normal();
            }
            mesh.add_triangle(tri);
        }
        Ok(mesh)
    }

    /// Parses an ASCII STL string into a `Mesh`.
    ///
    /// ```
    /// use gslicer_core::{StlError, StlParser, Vec3};
    /// let prism = "solid prism\r\n\
    ///   facet normal 0 0 -1\r\n\
    ///     outer loop\r\n\
    ///       vertex 0 0 0\r\n\
    ///       vertex 0 10 0\r\n\
    ///       vertex 10 0 0\r\n\
    ///     endloop\r\n\
    ///   endfacet\r\n\
    ///   facet normal 0 0 1\r\n\
    ///     outer loop\r\n\
    ///       vertex 0 0 5\r\n\
    ///       vertex 10 0 5\r\n\
    ///       vertex 0 10 5\r\n\
    ///     endloop\r\n\
    ///   endfacet\r\n\
    /// endsolid prism\r\n";
    /// let mesh = StlParser::parse_ascii(prism, "prism").unwrap();
    /// assert_eq!(mesh.triangle_count(), 2);
    /// let b = mesh.bounds();
    /// assert!(b.min.approx_eq(Vec3::new(0.0, 0.0, 0.0), 1.0e-6));
    /// assert!(b.max.approx_eq(Vec3::new(10.0, 10.0, 5.0), 1.0e-6));
    /// let bad = "solid broken\n  facet normal 0 0 1\n    outer loop\n      vertex 1 2 not_a_float\n    endloop\n  endfacet\nendsolid\n";
    /// assert!(matches!(StlParser::parse_ascii(bad, "bad"), Err(StlError::MalformedAscii(_))));
    /// ```
    pub fn parse_ascii(text: &str, name: &str) -> Result<Mesh, StlError> {
        let mut mesh = Mesh::new(name);
        let mut state = AsciiState::ExpectSolid;
        let mut cur_normal = Vec3::default();
        let mut verts = [Vec3::default(); 3];
        let mut vert_count = 0usize;

        for raw_line in text.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let tokens: Vec<&str> = trimmed.split_whitespace().collect();
            if tokens.is_empty() {
                continue;
            }
            let kw = tokens[0].to_ascii_lowercase();

            match state {
                AsciiState::ExpectSolid => {
                    if kw != "solid" {
                        return Err(StlError::MalformedAscii(
                            "Expected 'solid' header in ASCII STL".into(),
                        ));
                    }
                    state = AsciiState::InSolid;
                }
                AsciiState::InSolid => {
                    if kw == "endsolid" {
                        state = AsciiState::AfterEndSolid;
                    } else if kw == "facet" {
                        cur_normal = parse_facet_normal(&tokens)?;
                        vert_count = 0;
                        state = AsciiState::ExpectOuterLoop;
                    } else {
                        return Err(StlError::MalformedAscii(format!(
                            "Expected 'facet' or 'endsolid', got: {}",
                            tokens[0]
                        )));
                    }
                }
                AsciiState::ExpectOuterLoop => {
                    if tokens.len() != 2
                        || kw != "outer"
                        || tokens[1].to_ascii_lowercase() != "loop"
                    {
                        return Err(StlError::MalformedAscii(
                            "Expected 'outer loop' after 'facet normal'".into(),
                        ));
                    }
                    state = AsciiState::InLoop;
                }
                AsciiState::InLoop => {
                    if kw == "vertex" {
                        if vert_count >= 3 {
                            return Err(StlError::MalformedAscii(
                                "Too many vertices inside facet loop".into(),
                            ));
                        }
                        verts[vert_count] = parse_vertex(&tokens)?;
                        vert_count += 1;
                    } else if kw == "endloop" {
                        if tokens.len() != 1 || vert_count != 3 {
                            return Err(StlError::MalformedAscii(
                                "Facet loop must contain exactly 3 vertices".into(),
                            ));
                        }
                        state = AsciiState::ExpectEndFacet;
                    } else {
                        return Err(StlError::MalformedAscii(format!(
                            "Expected 'vertex' or 'endloop', got: {}",
                            tokens[0]
                        )));
                    }
                }
                AsciiState::ExpectEndFacet => {
                    if tokens.len() != 1 || kw != "endfacet" {
                        return Err(StlError::MalformedAscii(
                            "Expected 'endfacet' after 'endloop'".into(),
                        ));
                    }
                    let mut tri = Triangle::with_normal(verts[0], verts[1], verts[2], cur_normal);
                    if tri.normal.length() <= 1.0e-6 {
                        tri.normal = tri.compute_normal();
                    }
                    mesh.add_triangle(tri);
                    state = AsciiState::InSolid;
                }
                AsciiState::AfterEndSolid => {
                    return Err(StlError::MalformedAscii(format!(
                        "Unexpected content after 'endsolid': {}",
                        tokens[0]
                    )));
                }
            }
        }

        if state != AsciiState::AfterEndSolid {
            return Err(StlError::MalformedAscii(
                "Incomplete ASCII STL: missing 'endsolid'".into(),
            ));
        }
        if mesh.triangle_count() == 0 {
            return Err(StlError::EmptyMesh("ASCII STL contains 0 triangles".into()));
        }
        Ok(mesh)
    }

    /// Auto-detects binary vs ASCII STL from raw bytes and parses into a `Mesh`.
    ///
    /// ```
    /// use gslicer_core::StlParser;
    /// let cube = StlParser::build_unit_cube(15.0);
    /// let bin = StlParser::write_binary_bytes(&cube);
    /// assert_eq!(StlParser::parse_bytes(&bin, "bin").unwrap().triangle_count(), 12);
    /// let ascii = b"solid tri\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid tri\n";
    /// assert_eq!(StlParser::parse_bytes(ascii, "ascii").unwrap().triangle_count(), 1);
    /// ```
    pub fn parse_bytes(data: &[u8], name: &str) -> Result<Mesh, StlError> {
        if Self::is_binary_stl(data) {
            return Self::parse_binary(data, name);
        }
        match std::str::from_utf8(data) {
            Ok(text) => Self::parse_ascii(text, name),
            Err(_) => {
                // If non-UTF8 and >= 84 bytes, try binary so truncated binary reports TruncatedFile.
                if data.len() >= 84 {
                    Self::parse_binary(data, name)
                } else {
                    Err(StlError::InvalidHeader(
                        "Data is neither valid binary nor UTF-8 ASCII STL".into(),
                    ))
                }
            }
        }
    }

    /// Reads an STL file from disk and parses it into a `Mesh`.
    pub fn load_file(path: impl AsRef<Path>) -> Result<Mesh, StlError> {
        let p = path.as_ref();
        let data = fs::read(p)
            .map_err(|e| StlError::IoFailed(format!("Failed to read '{}': {e}", p.display())))?;
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        Self::parse_bytes(&data, name)
    }

    /// Builds a watertight 12-triangle axis-aligned cube spanning `[0..size]^3`.
    ///
    /// ```
    /// use gslicer_core::{StlParser, Vec3};
    /// let cube = StlParser::build_unit_cube(20.0);
    /// assert_eq!(cube.triangle_count(), 12);
    /// let b = cube.bounds();
    /// assert!(b.valid);
    /// assert!(b.min.approx_eq(Vec3::default(), 1.0e-6));
    /// assert!(b.max.approx_eq(Vec3::new(20.0, 20.0, 20.0), 1.0e-6));
    /// ```
    pub fn build_unit_cube(size: f64) -> Mesh {
        let mut mesh = Mesh::new("unit_cube");
        let p000 = Vec3::new(0.0, 0.0, 0.0);
        let p100 = Vec3::new(size, 0.0, 0.0);
        let p110 = Vec3::new(size, size, 0.0);
        let p010 = Vec3::new(0.0, size, 0.0);
        let p001 = Vec3::new(0.0, 0.0, size);
        let p101 = Vec3::new(size, 0.0, size);
        let p111 = Vec3::new(size, size, size);
        let p011 = Vec3::new(0.0, size, size);

        add_quad(&mut mesh, p000, p010, p110, p100);
        add_quad(&mut mesh, p001, p101, p111, p011);
        add_quad(&mut mesh, p000, p100, p101, p001);
        add_quad(&mut mesh, p010, p011, p111, p110);
        add_quad(&mut mesh, p000, p001, p011, p010);
        add_quad(&mut mesh, p100, p110, p111, p101);
        mesh
    }

    /// Serializes a `Mesh` into standard binary STL bytes (`84 + 50 * N` bytes).
    ///
    /// ```
    /// use gslicer_core::{StlParser, Vec3};
    /// let cube = StlParser::build_unit_cube(25.0);
    /// let bytes = StlParser::write_binary_bytes(&cube);
    /// assert_eq!(bytes.len(), 84 + 12 * 50);
    /// let rt = StlParser::parse_binary(&bytes, "rt").unwrap();
    /// assert_eq!(rt.triangle_count(), 12);
    /// assert!(rt.bounds().max.approx_eq(Vec3::new(25.0, 25.0, 25.0), 1.0e-6));
    /// ```
    pub fn write_binary_bytes(mesh: &Mesh) -> Vec<u8> {
        let count = mesh.triangle_count();
        let mut data = vec![0u8; 84 + count * 50];
        let header = b"GSlicer binary STL";
        data[..header.len()].copy_from_slice(header);
        write_uint32_le(&mut data, 80, count as u32);

        for (idx, tri) in mesh.triangles.iter().enumerate() {
            let offset = 84 + idx * 50;
            let n = if tri.normal.length() <= 1.0e-12 {
                tri.compute_normal()
            } else {
                tri.normal
            };
            write_vec3_le(&mut data, offset, n);
            write_vec3_le(&mut data, offset + 12, tri.v0);
            write_vec3_le(&mut data, offset + 24, tri.v1);
            write_vec3_le(&mut data, offset + 36, tri.v2);
        }
        data
    }
}

fn read_uint32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

fn write_uint32_le(data: &mut [u8], offset: usize, val: u32) {
    data[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
}

fn read_vec3_le(data: &[u8], offset: usize) -> Vec3 {
    Vec3::new(
        StlParser::read_float_le(data, offset) as f64,
        StlParser::read_float_le(data, offset + 4) as f64,
        StlParser::read_float_le(data, offset + 8) as f64,
    )
}

fn write_vec3_le(data: &mut [u8], offset: usize, v: Vec3) {
    StlParser::write_float_le(data, offset, v.x as f32);
    StlParser::write_float_le(data, offset + 4, v.y as f32);
    StlParser::write_float_le(data, offset + 8, v.z as f32);
}

fn parse_f64(token: &str) -> Result<f64, StlError> {
    let val: f64 = token
        .parse()
        .map_err(|_| StlError::MalformedAscii(format!("Invalid floating-point number: {token}")))?;
    if !val.is_finite() {
        return Err(StlError::MalformedAscii(format!(
            "Non-finite floating-point number: {token}"
        )));
    }
    Ok(val)
}

fn parse_vec3_tokens(tokens: &[&str], start_idx: usize) -> Result<Vec3, StlError> {
    Ok(Vec3::new(
        parse_f64(tokens[start_idx])?,
        parse_f64(tokens[start_idx + 1])?,
        parse_f64(tokens[start_idx + 2])?,
    ))
}

fn parse_facet_normal(tokens: &[&str]) -> Result<Vec3, StlError> {
    if tokens.len() != 5 || tokens[1].to_ascii_lowercase() != "normal" {
        return Err(StlError::MalformedAscii(
            "Malformed 'facet normal' line".into(),
        ));
    }
    parse_vec3_tokens(tokens, 2)
}

fn parse_vertex(tokens: &[&str]) -> Result<Vec3, StlError> {
    if tokens.len() != 4 {
        return Err(StlError::MalformedAscii("Malformed 'vertex' line".into()));
    }
    parse_vec3_tokens(tokens, 1)
}

fn add_quad(mesh: &mut Mesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    mesh.add_triangle(Triangle::new(a, b, c));
    mesh.add_triangle(Triangle::new(a, c, d));
}

//! Native 3MF archive parser supporting ZIP deflate decompression, components, transforms, and Bambu/Orca tool assignments.

use std::collections::HashMap;

use crate::geometry::{Mesh, Triangle, Vec3};

#[derive(Debug, Clone, Copy)]
struct ZipEntry {
    method: u16,
    payload_off: usize,
    comp_size: usize,
    uncomp_size: usize,
}

#[derive(Debug, Clone)]
struct ParsedModel {
    objects: HashMap<String, (Vec<[f64; 3]>, Vec<[usize; 3]>)>,
    components: HashMap<String, Vec<(String, String, Option<[f64; 12]>)>>,
    items: Vec<(String, Option<[f64; 12]>)>,
}

/// Fast native parser for 3MF ZIP archives (`.3mf`).
pub struct ThreeMfParser;

impl ThreeMfParser {
    /// Returns `true` when `filename` ends with `.3mf` or `data` starts with a ZIP signature.
    ///
    /// ```
    /// use gslicer::ThreeMfParser;
    /// assert!(ThreeMfParser::is_3mf(&[], "benchy.3mf"));
    /// assert!(ThreeMfParser::is_3mf(b"PK\x03\x04...", "model.bin"));
    /// assert!(!ThreeMfParser::is_3mf(b"solid cube\n", "cube.stl"));
    /// ```
    pub fn is_3mf(data: &[u8], filename: &str) -> bool {
        let lower = filename.trim().to_ascii_lowercase();
        if lower.ends_with(".3mf") {
            return true;
        }
        data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06")
    }

    /// Parses a `.3mf` archive into a [`Mesh`], preserving multi-extruder tool assignments
    /// from `Metadata/model_settings.config` and nested `<component>` transforms.
    ///
    /// ```
    /// use gslicer::ThreeMfParser;
    /// let err = ThreeMfParser::parse_bytes(b"not a zip", "bad.3mf").unwrap_err();
    /// assert!(err.contains("central directory"));
    /// ```
    pub fn parse_bytes(data: &[u8], filename: &str) -> Result<Mesh, String> {
        let (models, settings_entry) = list_3mf_entries(data)?;
        let part_tools = read_bambu_part_extruders(data, settings_entry.as_ref())?;

        let root_path = find_root_model_path(&models)
            .ok_or_else(|| "Invalid 3MF: no .model XML found".to_string())?;

        let mut parsed: HashMap<String, ParsedModel> = HashMap::new();
        let root_parsed = parse_single_model_entry(data, models[&root_path], &root_path)?;
        parsed.insert(root_path.clone(), root_parsed);

        let mut resolved: Vec<(String, String, Option<[f64; 12]>, u8)> = Vec::new();
        {
            let root = &parsed[&root_path];
            let targets: Vec<(String, Option<[f64; 12]>)> = if root.items.is_empty() {
                root.objects
                    .keys()
                    .chain(root.components.keys())
                    .map(|oid| (oid.clone(), None))
                    .collect()
            } else {
                root.items.clone()
            };

            for (oid, item_mat) in targets {
                if root.objects.contains_key(&oid) {
                    let tool = part_tools
                        .get(&(oid.clone(), oid.clone()))
                        .copied()
                        .unwrap_or(0);
                    resolved.push((root_path.clone(), oid, item_mat, tool));
                } else if let Some(comps) = root.components.get(&oid) {
                    for (cpath, coid, cmat) in comps {
                        if models.contains_key(cpath) {
                            let tool = part_tools
                                .get(&(oid.clone(), coid.clone()))
                                .copied()
                                .unwrap_or(0);
                            resolved.push((
                                cpath.clone(),
                                coid.clone(),
                                mul_3mf_mat(item_mat, *cmat),
                                tool,
                            ));
                        }
                    }
                }
            }
        }

        let mut total_tris = 0usize;
        for (path, oid, _, _) in &resolved {
            if !parsed.contains_key(path) {
                if let Some(&entry) = models.get(path) {
                    let m = parse_single_model_entry(data, entry, path)?;
                    parsed.insert(path.clone(), m);
                }
            }
            if let Some(pm) = parsed.get(path) {
                if let Some((_, tris)) = pm.objects.get(oid) {
                    total_tris += tris.len();
                }
            }
        }

        if total_tris == 0 {
            return Err("3MF contained no triangles".into());
        }

        let mesh_name = if filename.trim().is_empty() {
            "model.3mf"
        } else {
            filename.trim()
        };
        let mut out = Mesh::new(mesh_name);
        out.triangles.reserve(total_tris);

        for (path, oid, mat, tool) in resolved {
            let Some(pm) = parsed.get(&path) else {
                continue;
            };
            let Some((verts, tris)) = pm.objects.get(&oid) else {
                continue;
            };
            for &[i0, i1, i2] in tris {
                let Some(&p0) = verts.get(i0) else {
                    continue;
                };
                let Some(&p1) = verts.get(i1) else {
                    continue;
                };
                let Some(&p2) = verts.get(i2) else {
                    continue;
                };
                let v0 = apply_3mf_transform(p0, mat.as_ref());
                let v1 = apply_3mf_transform(p1, mat.as_ref());
                let v2 = apply_3mf_transform(p2, mat.as_ref());
                let tri = Triangle::new(
                    Vec3::new(v0[0], v0[1], v0[2]),
                    Vec3::new(v1[0], v1[1], v1[2]),
                    Vec3::new(v2[0], v2[1], v2[2]),
                );
                out.add_triangle_with_tool(tri, tool);
            }
        }

        if out.triangle_count() == 0 {
            return Err("3MF contained no valid triangles".into());
        }
        Ok(out)
    }
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_off = data.len().saturating_sub(65_557);
    let mut pos = data.len() - 22;
    loop {
        if data.get(pos..pos + 4) == Some(b"PK\x05\x06") {
            return Some(pos);
        }
        if pos == min_off {
            break;
        }
        pos -= 1;
    }
    None
}

fn list_3mf_entries(data: &[u8]) -> Result<(HashMap<String, ZipEntry>, Option<ZipEntry>), String> {
    let eocd =
        find_eocd(data).ok_or_else(|| "Invalid 3MF: missing ZIP central directory".to_string())?;
    let total_entries = read_u16_le(data, eocd + 10).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(data, eocd + 16).unwrap_or(0) as usize;

    let mut models = HashMap::new();
    let mut settings_entry = None;
    let mut pos = cd_offset;

    for _ in 0..total_entries {
        if pos + 46 > data.len() || data.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            break;
        }
        let method = read_u16_le(data, pos + 10).unwrap_or(0);
        let comp_size = read_u32_le(data, pos + 20).unwrap_or(0) as usize;
        let uncomp_size = read_u32_le(data, pos + 24).unwrap_or(0) as usize;
        let name_len = read_u16_le(data, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(data, pos + 30).unwrap_or(0) as usize;
        let cmt_len = read_u16_le(data, pos + 32).unwrap_or(0) as usize;
        let lfh_off = read_u32_le(data, pos + 42).unwrap_or(0) as usize;

        let name_end = pos + 46 + name_len;
        if name_end > data.len() {
            break;
        }
        let name = String::from_utf8_lossy(&data[pos + 46..name_end]).into_owned();
        pos = name_end + extra_len + cmt_len;

        if lfh_off + 30 > data.len() || data.get(lfh_off..lfh_off + 4) != Some(b"PK\x03\x04") {
            continue;
        }
        let lf_name_len = read_u16_le(data, lfh_off + 26).unwrap_or(0) as usize;
        let lf_extra_len = read_u16_le(data, lfh_off + 28).unwrap_or(0) as usize;
        let payload_off = lfh_off + 30 + lf_name_len + lf_extra_len;
        if payload_off.saturating_add(comp_size) > data.len() {
            continue;
        }

        let entry = ZipEntry {
            method,
            payload_off,
            comp_size,
            uncomp_size,
        };
        let low = name.to_ascii_lowercase();
        if low.ends_with(".model") {
            models.insert(format!("/{}", name.trim_start_matches('/')), entry);
        } else if low.ends_with("model_settings.config") {
            settings_entry = Some(entry);
        }
    }

    if models.is_empty() {
        return Err("Invalid 3MF: no .model XML found".into());
    }
    Ok((models, settings_entry))
}

fn find_root_model_path(models: &HashMap<String, ZipEntry>) -> Option<String> {
    if models.contains_key("/3D/3dmodel.model") {
        return Some("/3D/3dmodel.model".into());
    }
    if let Some(found) = models
        .keys()
        .find(|p| p.eq_ignore_ascii_case("/3D/3dmodel.model"))
    {
        return Some(found.clone());
    }
    let mut keys: Vec<&String> = models.keys().collect();
    keys.sort();
    keys.first().map(|k| (*k).clone())
}

fn decompress_entry(data: &[u8], entry: ZipEntry) -> Result<Vec<u8>, String> {
    let slice = data
        .get(entry.payload_off..entry.payload_off + entry.comp_size)
        .ok_or_else(|| "Truncated 3MF ZIP payload".to_string())?;
    match entry.method {
        0 => Ok(slice.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(
            slice,
            entry.uncomp_size.max(64 * 1024 * 1024),
        )
        .or_else(|_| miniz_oxide::inflate::decompress_to_vec(slice))
        .map_err(|e| format!("3MF deflate error: {e:?}")),
        other => Err(format!("Unsupported 3MF compression method: {other}")),
    }
}

fn extract_attr<'a>(attrs: &'a [u8], key: &[u8]) -> Option<&'a str> {
    let klen = key.len();
    if attrs.len() < klen + 3 {
        return None;
    }
    let mut i = 0usize;
    while i + klen + 2 <= attrs.len() {
        let boundary_ok = i == 0 || attrs[i - 1].is_ascii_whitespace();
        if boundary_ok && &attrs[i..i + klen] == key && attrs.get(i + klen) == Some(&b'=') {
            if let Some(&quote @ (b'"' | b'\'')) = attrs.get(i + klen + 1) {
                let start = i + klen + 2;
                if let Some(rel_end) = attrs[start..].iter().position(|&b| b == quote) {
                    return std::str::from_utf8(&attrs[start..start + rel_end]).ok();
                }
            }
        }
        i += 1;
    }
    None
}

fn trim_ascii(mut s: &[u8]) -> &[u8] {
    while let Some(&first) = s.first() {
        if first.is_ascii_whitespace() {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if last.is_ascii_whitespace() {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn visit_xml_tags(xml: &[u8], mut f: impl FnMut(&[u8], &[u8])) {
    let mut pos = 0usize;
    while pos < xml.len() {
        let Some(rel_lt) = xml[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        let lt = pos + rel_lt + 1;
        let Some(rel_gt) = xml[lt..].iter().position(|&b| b == b'>') else {
            break;
        };
        let gt = lt + rel_gt;
        pos = gt + 1;

        let raw = trim_ascii(&xml[lt..gt]);
        if raw.is_empty() || raw[0] == b'?' || raw[0] == b'!' {
            continue;
        }
        let body = raw.strip_suffix(b"/").map(trim_ascii).unwrap_or(raw);
        let split_at = body
            .iter()
            .position(|b| b.is_ascii_whitespace())
            .unwrap_or(body.len());
        let name = &body[..split_at];
        let attrs = if split_at < body.len() {
            &body[split_at + 1..]
        } else {
            &[][..]
        };
        f(name, attrs);
    }
}

fn read_bambu_part_extruders(
    data: &[u8],
    settings_entry: Option<&ZipEntry>,
) -> Result<HashMap<(String, String), u8>, String> {
    let Some(&entry) = settings_entry else {
        return Ok(HashMap::new());
    };
    let xml = decompress_entry(data, entry)?;
    let mut part_tools = HashMap::new();
    let mut cur_obj: Option<String> = None;
    let mut cur_part: Option<String> = None;

    visit_xml_tags(&xml, |name, attrs| {
        if name == b"object" {
            cur_obj = extract_attr(attrs, b"id").map(ToOwned::to_owned);
            cur_part = None;
        } else if name == b"/object" {
            cur_obj = None;
            cur_part = None;
        } else if name == b"part" {
            cur_part = extract_attr(attrs, b"id").map(ToOwned::to_owned);
        } else if name == b"/part" {
            cur_part = None;
        } else if name == b"metadata" {
            if let (Some(oid), Some(pid)) = (&cur_obj, &cur_part) {
                if extract_attr(attrs, b"key") == Some("extruder") {
                    if let Some(val) = extract_attr(attrs, b"value") {
                        if let Ok(num) = val.trim().parse::<i32>() {
                            let tool = (num - 1).clamp(0, 7) as u8;
                            part_tools.insert((oid.clone(), pid.clone()), tool);
                        }
                    }
                }
            }
        }
    });

    Ok(part_tools)
}

fn parse_3mf_transform(raw: Option<&str>) -> Option<[f64; 12]> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    let mut out = [0.0f64; 12];
    let mut count = 0usize;
    for tok in s.split_ascii_whitespace() {
        if count >= 12 {
            return None;
        }
        out[count] = tok.parse::<f64>().ok()?;
        count += 1;
    }
    if count == 12 {
        Some(out)
    } else {
        None
    }
}

fn mul_3mf_mat(a: Option<[f64; 12]>, b: Option<[f64; 12]>) -> Option<[f64; 12]> {
    match (a, b) {
        (None, rhs) => rhs,
        (lhs, None) => lhs,
        (Some(a), Some(b)) => Some([
            a[0] * b[0] + a[3] * b[1] + a[6] * b[2],
            a[1] * b[0] + a[4] * b[1] + a[7] * b[2],
            a[2] * b[0] + a[5] * b[1] + a[8] * b[2],
            a[0] * b[3] + a[3] * b[4] + a[6] * b[5],
            a[1] * b[3] + a[4] * b[4] + a[7] * b[5],
            a[2] * b[3] + a[5] * b[4] + a[8] * b[5],
            a[0] * b[6] + a[3] * b[7] + a[6] * b[8],
            a[1] * b[6] + a[4] * b[7] + a[7] * b[8],
            a[2] * b[6] + a[5] * b[7] + a[8] * b[8],
            a[0] * b[9] + a[3] * b[10] + a[6] * b[11] + a[9],
            a[1] * b[9] + a[4] * b[10] + a[7] * b[11] + a[10],
            a[2] * b[9] + a[5] * b[10] + a[8] * b[11] + a[11],
        ]),
    }
}

fn apply_3mf_transform(v: [f64; 3], mat: Option<&[f64; 12]>) -> [f64; 3] {
    let Some(m) = mat else {
        return v;
    };
    let [x, y, z] = v;
    [
        m[0] * x + m[3] * y + m[6] * z + m[9],
        m[1] * x + m[4] * y + m[7] * z + m[10],
        m[2] * x + m[5] * y + m[8] * z + m[11],
    ]
}

fn parse_single_model_entry(
    data: &[u8],
    entry: ZipEntry,
    model_path: &str,
) -> Result<ParsedModel, String> {
    let xml = decompress_entry(data, entry)?;
    let mut objects: HashMap<String, (Vec<[f64; 3]>, Vec<[usize; 3]>)> = HashMap::new();
    let mut components: HashMap<String, Vec<(String, String, Option<[f64; 12]>)>> = HashMap::new();
    let mut items: Vec<(String, Option<[f64; 12]>)> = Vec::new();

    let mut cur_obj_id: Option<String> = None;
    let mut cur_verts: Vec<[f64; 3]> = Vec::new();
    let mut cur_tris: Vec<[usize; 3]> = Vec::new();

    visit_xml_tags(&xml, |name, attrs| {
        if name == b"vertex" {
            if cur_obj_id.is_some() {
                let x = extract_attr(attrs, b"x")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                let y = extract_attr(attrs, b"y")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                let z = extract_attr(attrs, b"z")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                cur_verts.push([x, y, z]);
            }
        } else if name == b"triangle" {
            if cur_obj_id.is_some() {
                let v1 = extract_attr(attrs, b"v1")
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let v2 = extract_attr(attrs, b"v2")
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let v3 = extract_attr(attrs, b"v3")
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                cur_tris.push([v1, v2, v3]);
            }
        } else if name == b"object" {
            cur_obj_id = extract_attr(attrs, b"id").map(ToOwned::to_owned);
            cur_verts = Vec::new();
            cur_tris = Vec::new();
        } else if name == b"/object" {
            if let Some(oid) = cur_obj_id.take() {
                if !cur_verts.is_empty() && !cur_tris.is_empty() {
                    objects.insert(
                        oid,
                        (std::mem::take(&mut cur_verts), std::mem::take(&mut cur_tris)),
                    );
                }
            }
            cur_verts.clear();
            cur_tris.clear();
        } else if name == b"component" {
            if let Some(oid) = &cur_obj_id {
                let raw_path = extract_attr(attrs, b"p:path")
                    .or_else(|| extract_attr(attrs, b"path"))
                    .unwrap_or(model_path);
                let cpath = format!("/{}", raw_path.trim_start_matches('/'));
                if let Some(coid) = extract_attr(attrs, b"objectid") {
                    let mat = parse_3mf_transform(extract_attr(attrs, b"transform"));
                    components
                        .entry(oid.clone())
                        .or_default()
                        .push((cpath, coid.to_owned(), mat));
                }
            }
        } else if name == b"item" {
            if let Some(oid) = extract_attr(attrs, b"objectid") {
                let mat = parse_3mf_transform(extract_attr(attrs, b"transform"));
                items.push((oid.to_owned(), mat));
            }
        }
    });

    Ok(ParsedModel {
        objects,
        components,
        items,
    })
}

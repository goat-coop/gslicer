use std::fmt::Write;

use gslicer_core::{DriverError, PrinterProfile};

use super::Model;

impl Model {
    pub(super) fn machine_coordinates(
        &self,
        gcode: &str,
        profile: &PrinterProfile,
    ) -> Result<String, DriverError> {
        let [left, front, right, back, top] = self.bounds;
        let offset = if profile.uses_center_origin() {
            [(left + right) * 0.5, (front + back) * 0.5]
        } else {
            [left, front]
        };
        let end = profile.format_end_gcode();
        let job = gcode
            .strip_suffix(&end)
            .ok_or_else(|| DriverError::InvalidData("Missing job footer".into()))?;
        let body = job
            .find("\n;PURGE_LINE\n")
            .or_else(|| job.find("\n;LAYER:"))
            .ok_or_else(|| DriverError::InvalidData("Missing sliced toolpaths".into()))?;
        let mut output = String::with_capacity(gcode.len());
        output.push_str(&job[..body + 1]);
        let mut last = None;
        for line in job[body + 1..].lines() {
            if line.starts_with("G1 ") || line.starts_with("G0 ") {
                let mut xy = last.unwrap_or([0.0, 0.0]);
                let mut moved = false;
                for (i, word) in line.split_whitespace().enumerate() {
                    if i > 0 {
                        output.push(' ');
                    }
                    let axis = match word.as_bytes()[0] {
                        b'X' => 0,
                        b'Y' => 1,
                        b'Z' => 2,
                        _ => {
                            output.push_str(word);
                            continue;
                        }
                    };
                    let value = word[1..]
                        .parse::<f64>()
                        .map_err(|_| DriverError::InvalidData(line.into()))?;
                    if !value.is_finite() || (axis == 2 && !(0.0..=top).contains(&value)) {
                        return Err(DriverError::InvalidData(format!(
                            "Outside {} build volume: {line}",
                            self.name
                        )));
                    }
                    if axis < 2 {
                        moved = true;
                        xy[axis] = value + offset[axis];
                        if offset[axis] != 0.0 {
                            write!(output, "{}{:.3}", &word[..1], xy[axis]).unwrap();
                            continue;
                        }
                    }
                    output.push_str(word);
                }
                if moved {
                    let start = last.unwrap_or(xy);
                    if !(left..=right).contains(&xy[0])
                        || !(front..=back).contains(&xy[1])
                        || !within_polygon(start, xy, &self.outline, true)
                        || !within_polygon(start, xy, &self.exclude, false)
                    {
                        return Err(DriverError::InvalidData(format!(
                            "Outside {} printable area: {line}",
                            self.name
                        )));
                    }
                    last = Some(xy);
                }
            } else {
                output.push_str(line);
            }
            output.push('\n');
        }
        output.push_str(&end);
        Ok(output)
    }
}

// Classify each open interval between boundary crossings. This also catches paths
// that enter a cutout exactly at a vertex and leave it at another vertex.
fn within_polygon(a: [f64; 2], b: [f64; 2], polygon: &[[f64; 2]], want_inside: bool) -> bool {
    if polygon.len() < 3 {
        return true;
    }
    let edges = || {
        polygon
            .iter()
            .copied()
            .zip(polygon.iter().copied().cycle().skip(1))
    };
    let allowed = |p: [f64; 2]| {
        let mut inside = false;
        for (u, v) in edges() {
            let side = (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0]);
            if side.abs() < 1e-8
                && (p[0] - u[0]) * (p[0] - v[0]) <= 0.0
                && (p[1] - u[1]) * (p[1] - v[1]) <= 0.0
            {
                return want_inside;
            }
            if (u[1] > p[1]) != (v[1] > p[1]) && (side > 0.0) == (v[1] > u[1]) {
                inside = !inside;
            }
        }
        inside == want_inside
    };
    if !allowed(b) {
        return false;
    }
    if a == b {
        return true;
    }
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let mut cuts = Vec::new();
    for (u, v) in edges() {
        let ex = v[0] - u[0];
        let ey = v[1] - u[1];
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-12 {
            continue;
        }
        let t = ((u[0] - a[0]) * ey - (u[1] - a[1]) * ex) / det;
        let k = ((u[0] - a[0]) * dy - (u[1] - a[1]) * dx) / det;
        if (0.0..1.0).contains(&t) && (0.0..=1.0).contains(&k) {
            if !want_inside {
                return false;
            }
            cuts.push(t);
        }
    }
    if cuts.is_empty() {
        return true;
    }
    cuts.push(1.0);
    cuts.sort_by(f64::total_cmp);
    let mut previous = 0.0;
    for t in cuts {
        let mid = (previous + t) * 0.5;
        if !allowed([a[0] + mid * dx, a[1] + mid * dy]) {
            return false;
        }
        previous = t;
    }
    true
}

// Responsibility: Sampling a path as a motion track: point and tangent at a fraction.

use super::PathData;

/// Where a path is at `t`: position and the unit tangent of travel.
///
/// `t` is arc-length fraction, not parameter fraction: a path's cubics are
/// not uniform in speed, and a motion that rides the path must not speed up
/// through a tight curve. The flattened polyline (de Casteljau at
/// `tolerance`) is the geometry: its cumulative segment lengths are the
/// track. `t` clamps to [0, 1]; an empty or unmeasurable path samples to its
/// first point (or origin) with a zero tangent.
pub fn sample(path: &PathData, tolerance: f32, t: f32) -> Sample {
    let contours = path.flatten(tolerance);
    let t = t.clamp(0.0, 1.0);
    // One track across the subpaths in order: a multi-contour path is a
    // polyline run, pen-up included in the length (the motion travels it).
    let mut total = 0.0_f32;
    let mut points: Vec<(f32, f32)> = Vec::new();
    let mut lengths: Vec<f32> = Vec::new();
    for contour in &contours {
        for pair in contour.windows(2) {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            if len <= f32::EPSILON {
                continue;
            }
            lengths.push(len);
            points.push((ax, ay));
            points.push((bx, by));
            total += len;
        }
    }
    if points.is_empty() || total <= 0.0 {
        let (x, y) = points.first().or(contours.first().and_then(|c| c.first())).copied().unwrap_or((0.0, 0.0));
        return Sample {
            x,
            y,
            tangent: (1.0, 0.0),
        };
    }
    let mut walked = t * total;
    for (i, len) in lengths.iter().enumerate() {
        if walked > *len {
            walked -= len;
            continue;
        }
        let (ax, ay) = points[2 * i];
        let (bx, by) = points[2 * i + 1];
        let k = walked / len;
        // Unit tangent of the segment travelled.
        let tangent = (bx - ax, by - ay);
        let norm = (tangent.0 * tangent.0 + tangent.1 * tangent.1).sqrt().max(f32::EPSILON);
        return Sample {
            x: ax + (bx - ax) * k,
            y: ay + (by - ay) * k,
            tangent: (tangent.0 / norm, tangent.1 / norm),
        };
    }
    // t == 1 exactly walked past the float tail: the last point.
    let (x, y) = *points.last().expect("non-empty");
    let (ax, ay) = points[points.len() - 2];
    let tangent = (x - ax, y - ay);
    let norm = (tangent.0 * tangent.0 + tangent.1 * tangent.1).sqrt().max(f32::EPSILON);
    Sample {
        x,
        y,
        tangent: (tangent.0 / norm, tangent.1 / norm),
    }
}

/// The path's total length: the track a motion rides, and the denominator
/// DrawSVG's reveal walks. The flattened polyline's segments, summed across
/// subpaths in order (the pen-up between subpaths is included, matching
/// [`sample`]'s track).
pub fn length(path: &PathData, tolerance: f32) -> f32 {
    path.flatten(tolerance)
        .iter()
        .flat_map(|contour| contour.windows(2))
        .map(|pair| {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt()
        })
        .sum()
}

/// One sample of a motion track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The point on the path, in path coordinates.
    pub x: f32,
    pub y: f32,
    /// The unit tangent of travel at the point.
    pub tangent: (f32, f32),
}

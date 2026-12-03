// Responsibility: Turning a flattened path into triangles: fill by ear clipping, stroke by ribbon.

use super::PathData;

/// Fill triangles for every closed subpath, in path coordinates.
///
/// Each subpath is ear-clipped as a simple polygon (the point list `flatten`
/// produces, closed by `Close` or by an implicit last-to-first edge). Winding
/// is normalized first, so a clockwise contour clips the same as a
/// counter-clockwise one. Overlapping subpaths are not even-odd resolved:
/// each is triangulated on its own, so a compound path paints its holes
/// filled — the fill-rule work is a later slice.
///
/// Degenerate contours (fewer than three points, zero area) produce nothing
/// rather than a zero-extent triangle.
pub fn fill_triangles(path: &PathData, tolerance: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    for contour in path.flatten(tolerance) {
        if contour.len() < 3 {
            continue;
        }
        let area = signed_area(&contour);
        if area.abs() <= f32::EPSILON {
            continue;
        }
        // `Close` re-pushes the start point; the duplicate poisons the ear
        // test (a vertex on the ear's edge counts as inside), so drop it —
        // the clipping walks the index ring and closes on its own.
        let mut contour = contour;
        if contour.len() > 1 && contour[0] == *contour.last().expect("non-empty") {
            contour.pop();
        }
        if contour.len() < 3 {
            continue;
        }
        let contour = if area > 0.0 { contour } else { contour.into_iter().rev().collect() };
        ear_clip(&contour, &mut out);
    }
    out
}

/// Stroke triangles: a ribbon of `width` px along every subpath's polyline.
///
/// Two triangles per segment, built on the segment's own perpendicular —
/// butt caps, and joints that meet without a mitre (a bend leaves a small
/// open wedge on the outside of the turn). Honest for UI hairlines; real
/// joins belong to a raster stage slice with the fill rules.
pub fn stroke_triangles(path: &PathData, tolerance: f32, width: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    if width <= 0.0 {
        return out;
    }
    let half = width * 0.5;
    for contour in path.flatten(tolerance) {
        for pair in contour.windows(2) {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= f32::EPSILON {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            out.push([ax + nx, ay + ny]);
            out.push([bx + nx, by + ny]);
            out.push([ax - nx, ay - ny]);
            out.push([ax - nx, ay - ny]);
            out.push([bx + nx, by + ny]);
            out.push([bx - nx, by - ny]);
        }
    }
    out
}

/// Ear clipping: repeatedly cut a convex ear no other vertex lies inside.
/// O(n^3) worst case, fine for UI-sized contours; a monotone decomposition
/// would be an optimization without a caller yet.
fn ear_clip(contour: &[(f32, f32)], out: &mut Vec<[f32; 2]>) {
    let n = contour.len();
    let mut indices: Vec<usize> = (0..n).collect();
    let mut guard = 0usize;
    while indices.len() > 3 {
        guard += 1;
        if guard > n * n {
            break;
        }
        let mut cut = None;
        for i in 0..indices.len() {
            let prev = indices[(i + indices.len() - 1) % indices.len()];
            let here = indices[i];
            let next = indices[(i + 1) % indices.len()];
            if !is_ear(contour, &indices, prev, here, next) {
                continue;
            }
            for v in [prev, here, next] {
                out.push([contour[v].0, contour[v].1]);
            }
            cut = Some(i);
            break;
        }
        match cut {
            Some(i) => {
                indices.remove(i);
            }
            // Self-intersecting contour: no ear anywhere. Degrade to nothing
            // rather than spin or emit a wrong-overlap triangle soup.
            None => break,
        }
    }
    if indices.len() == 3 {
        for v in indices {
            out.push([contour[v].0, contour[v].1]);
        }
    }
}

/// Twice-signed area; positive when the contour runs counter-clockwise.
fn signed_area(c: &[(f32, f32)]) -> f32 {
    let mut sum = 0.0;
    for i in 0..c.len() {
        let a = c[i];
        let b = c[(i + 1) % c.len()];
        sum += a.0 * b.1 - b.0 * a.1;
    }
    sum * 0.5
}

fn is_ear(c: &[(f32, f32)], indices: &[usize], prev: usize, here: usize, next: usize) -> bool {
    let a = c[prev];
    let b = c[here];
    let d = c[next];
    let cross = (b.0 - a.0) * (d.1 - a.1) - (b.1 - a.1) * (d.0 - a.0);
    if cross <= 0.0 {
        // Reflex or straight corner: not an ear of a CCW contour.
        return false;
    }
    indices.iter().all(|&i| {
        i == prev || i == here || i == next || !point_in_triangle(c[i], a, b, d)
    })
}

fn point_in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let (d1, d2, d3) = (sign(p, a, b), sign(p, b, c), sign(p, c, a));
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn sign(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1)
}


/// A dashed stroke: the ribbon, cut to the dash pattern.
///
/// `pattern` alternates on/off lengths in path units (`[4.0, 2.0]` is four
/// painted, two skipped). An odd-length pattern repeats from its start, so
/// the SVG rule "the dash continues" holds. Coverage walks each subpath's
/// cumulative length: a polyline segment is subdivided at every dash
/// boundary it crosses, and each on-span is a ribbon quad — so a dash ends
/// mid-segment exactly where the length says, which is what makes a
/// stroke-dashoffset reveal (DrawSVG) animate from this same geometry.
pub fn stroke_triangles_dashed(
    path: &PathData,
    tolerance: f32,
    width: f32,
    pattern: &[f32],
) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    if width <= 0.0 || pattern.is_empty() {
        return out;
    }
    let half = width * 0.5;
    let period: f32 = pattern.iter().sum();
    if period <= 0.0 {
        return out;
    }
    for contour in path.flatten(tolerance) {
        let mut walked = 0.0_f32;
        for pair in contour.windows(2) {
            let (ax, ay) = pair[0];
            let (bx, by) = pair[1];
            let (dx, dy) = (bx - ax, by - ay);
            let len = (dx * dx + dy * dy).sqrt();
            if len <= f32::EPSILON {
                continue;
            }
            let (nx, ny) = (-dy / len * half, dx / len * half);
            // Walk the segment in dash phase; every crossing is a boundary.
            let mut at = 0.0_f32;
            while at < len {
                // Where in the pattern this point sits.
                let phase = (walked + at) % period;
                let (index, into) = span_of(pattern, period, phase);
                let span_end = into.min(len - at);
                if index % 2 == 0 {
                    // An on-span: one ribbon quad from `at` to `at + span_end`.
                    let (x0, y0) = (ax + dx / len * at, ay + dy / len * at);
                    let (x1, y1) = (
                        ax + dx / len * (at + span_end),
                        ay + dy / len * (at + span_end),
                    );
                    for v in [
                        [x0 + nx, y0 + ny],
                        [x1 + nx, y1 + ny],
                        [x0 - nx, y0 - ny],
                        [x0 - nx, y0 - ny],
                        [x1 + nx, y1 + ny],
                        [x1 - nx, y1 - ny],
                    ] {
                        out.push(v);
                    }
                }
                at += span_end;
            }
            walked += len;
        }
    }
    out
}

/// Which pattern span `phase` falls in, and how far into it: (index, into).
fn span_of(pattern: &[f32], period: f32, phase: f32) -> (usize, f32) {
    let mut rest = phase % period;
    for (index, len) in pattern.iter().enumerate() {
        if rest < *len {
            return (index, *len - rest);
        }
        rest -= len;
    }
    (pattern.len() - 1, 0.0)
}

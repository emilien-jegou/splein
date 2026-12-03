// Responsibility: Fill tessellation — fill rules over compound subpaths,
// hole bridging, ear clipping.

use super::PathData;

/// How overlapping subpaths decide what is inside (the SVG `fill-rule`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FillRule {
    /// A point is inside when its winding number is non-zero. The SVG
    /// default, and the engine raster's rule today.
    #[default]
    NonZero,
    /// A point is inside when a ray from it crosses the path an odd number
    /// of times: every overlap flips, so any contour inside another is a
    /// hole regardless of direction.
    EvenOdd,
}

/// Fill triangles honouring `rule` across all subpaths, in path coordinates.
///
/// Solid contours are ear-clipped on their own. A hole contour is spliced
/// into the solid that immediately contains it (a keyhole bridge at the
/// hole's rightmost vertex), so one simple polygon clips with the hole cut
/// out. Nested rings alternate: an island inside a hole classifies solid
/// again under both rules. Overlapping-at-the-same-depth contours (two
/// solid rings crossing each other) still triangulate independently — the
/// overlap paints twice, which only translucent fills would show.
///
/// Degenerate contours (fewer than three points, zero area) produce nothing.
pub fn fill_triangles(path: &PathData, tolerance: f32, rule: FillRule) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let contours = closed_contours(path, tolerance);
    // A contour is a hole when what the OTHER contours do at one of its
    // vertices cancels what it does itself.
    let is_hole: Vec<bool> = (0..contours.len())
        .map(|k| {
            // Probe just inside the contour: a raw vertex can graze the ray
            // cast and read its own winding as zero.
            let c = &contours[k];
            let cx = c.iter().map(|p| p.0).sum::<f32>() / c.len() as f32;
            let cy = c.iter().map(|p| p.1).sum::<f32>() / c.len() as f32;
            let p = c[0];
            let p = (p.0 + (cx - p.0) * 1e-3, p.1 + (cy - p.1) * 1e-3);
            let others = winding_of(&contours, &|j| j != k, p);
            match rule {
                FillRule::EvenOdd => others % 2 == 1,
                FillRule::NonZero => {
                    let own = winding_of(&contours, &|j| j == k, p);
                    others + own == 0
                }
            }
        })
        .collect();
    // Each solid clips alone; holes are bridged into the smallest solid
    // that contains them.
    let solids: Vec<usize> = (0..contours.len()).filter(|&k| !is_hole[k]).collect();
    for &k in &solids {
        let solid = normalize(contours[k].clone(), true);
        let hole_indices: Vec<usize> = (0..contours.len())
            .filter(|&j| is_hole[j] && contains(&solid, contours[j][0]))
            // Smallest containing solid wins: an island inside a hole is a
            // solid again and must not adopt its grandparent's holes.
            .filter(|&j| {
                (0..contours.len())
                    .filter(|&m| m != k && !is_hole[m] && contains(&contours[m], contours[j][0]))
                    .all(|m| signed_area(&contours[m]).abs() > signed_area(&contours[k]).abs())
            })
            .collect();
        let mut merged = solid;
        for j in hole_indices {
            bridge_hole(&mut merged, &normalize(contours[j].clone(), false));
        }
        ear_clip(&merged, &mut out);
    }
    out
}

/// Flattened, closed, duplicate-tail-dropped contours with non-zero area.
fn closed_contours(path: &PathData, tolerance: f32) -> Vec<Vec<(f32, f32)>> {
    let mut out = Vec::new();
    for contour in path.flatten(tolerance) {
        if contour.len() < 3 {
            continue;
        }
        let mut contour = contour;
        if contour.len() > 1 && contour[0] == *contour.last().expect("non-empty") {
            contour.pop();
        }
        if contour.len() >= 3 && signed_area(&contour).abs() > f32::EPSILON {
            out.push(contour);
        }
    }
    out
}

/// The winding of the ray +x from `p`, summed over the selected contours.
/// Crossings count only to the right of `p`; the ray grazes its own
/// contour's vertices consistently because the caller excludes it.
fn winding_of(contours: &[Vec<(f32, f32)>], pick: &dyn Fn(usize) -> bool, p: (f32, f32)) -> i32 {
    let mut wind = 0;
    for (j, c) in contours.iter().enumerate() {
        if !pick(j) {
            continue;
        }
        for i in 0..c.len() {
            let a = c[i];
            let b = c[(i + 1) % c.len()];
            if (a.1 > p.1) != (b.1 > p.1) {
                let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
                if x > p.0 {
                    wind += if b.1 > a.1 { 1 } else { -1 };
                }
            }
        }
    }
    wind
}

/// Crossing parity: is `p` inside the (simple) polygon?
fn contains(poly: &[(f32, f32)], p: (f32, f32)) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if x > p.0 {
                inside = !inside;
            }
        }
    }
    inside
}

/// Re-orient a contour: CCW when `ccw`, CW otherwise.
fn normalize(mut c: Vec<(f32, f32)>, ccw: bool) -> Vec<(f32, f32)> {
    if (signed_area(&c) > 0.0) != ccw {
        c.reverse();
    }
    c
}

/// Splice a CW hole into a CCW polygon through a keyhole bridge at the
/// hole's rightmost vertex, so ear clipping sees one simple polygon.
fn bridge_hole(outer: &mut Vec<(f32, f32)>, hole: &[(f32, f32)]) {
    let Some(start) = hole
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0).then(a.1 .1.total_cmp(&b.1 .1)))
        .map(|(i, _)| i)
    else {
        return;
    };
    // Nearest outer vertex across the ray +x from the bridge point.
    let Some(target) = visible_vertex(outer, hole[start]) else {
        return; // No bridge: the hole degrades to filled, never to a crash.
    };
    let mut spliced = Vec::with_capacity(outer.len() + hole.len() + 2);
    spliced.extend_from_slice(&outer[..=target]);
    spliced.extend(hole.iter().cycle().skip(start).take(hole.len()));
    spliced.push(hole[start]);
    spliced.extend_from_slice(&outer[target..]);
    *outer = spliced;
}

/// The outer vertex a bridge from `p` along +x may land on: the endpoint
/// with the greater x of the nearest ray-crossing edge, or the nearest
/// visible vertex to its right as a fallback.
fn visible_vertex(outer: &[(f32, f32)], p: (f32, f32)) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for i in 0..outer.len() {
        let a = outer[i];
        let b = outer[(i + 1) % outer.len()];
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if x > p.0 {
                let cand = if a.0 >= b.0 { i } else { (i + 1) % outer.len() };
                let d = outer[cand].0 - p.0;
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, cand));
                }
            }
        }
    }
    best.map(|(_, i)| i)
}

/// Ear clipping: repeatedly cut a convex ear no other vertex lies inside.
/// O(n^3) worst case, fine for UI-sized contours; a monotone decomposition
/// would be an optimization without a caller yet.
pub(super) fn ear_clip(contour: &[(f32, f32)], out: &mut Vec<[f32; 2]>) {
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
pub(super) fn signed_area(c: &[(f32, f32)]) -> f32 {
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
        i == prev || i == here || i == next || !strictly_inside(c[i], a, b, d)
    })
}

/// Strictly interior: a vertex merely touching the ear's boundary (the
/// keyhole bridge's own copies do) must not veto the ear.
fn strictly_inside(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let (d1, d2, d3) = (sign(p, a, b), sign(p, b, c), sign(p, c, a));
    (d1 > 0.0 && d2 > 0.0 && d3 > 0.0) || (d1 < 0.0 && d2 < 0.0 && d3 < 0.0)
}

fn sign(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (p.0 - b.0) * (a.1 - b.1) - (a.0 - b.0) * (p.1 - b.1)
}

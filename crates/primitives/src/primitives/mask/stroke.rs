// Responsibility: Stroke coverage — a pen along a path, as the distance to its segments.

use super::imports::write_lanes;
use riode_core::foundation::{Geo, Pass};
use riode_primitives_grammar::mask::{Point, MAX_POINTS};

/// The stroke's coverage, as the distance to the nearest segment, less half the pen.
///
/// A capsule per segment is the whole of it: the minimum distance to a segment is a disc at each of
/// its ends swept along it, so caps and joins are round without a second body, and a bend does not
/// need the mitre that a tessellated ribbon needs. The same loop answers a line, a polyline and a
/// curve the caller has already subdivided, because a curve is a polyline whose points are close
/// enough together to be indistinguishable from it.
///
/// Width and points arrive in percent of the box and are placed on the same axes as `uv`, so a
/// stroked mark keeps its proportions through a resize.
pub const MASK_STROKE_WGSL: &str = r#"// pass-uniforms: StrokeUniforms
struct StrokeUniforms {
    // Two points per lane, in percent of the box: `xy` is point `2n` and `zw` is point `2n + 1`.
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    c3: vec4<f32>,
    c4: vec4<f32>,
    c5: vec4<f32>,
    c6: vec4<f32>,
    c7: vec4<f32>,
    c8: vec4<f32>,
    c9: vec4<f32>,
    c10: vec4<f32>,
    c11: vec4<f32>,
    // How many points are written, the pen's width, then two spares.
    shape: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: StrokeUniforms) {
    let points = array<vec4<f32>, 12>(
        uniforms.c0, uniforms.c1, uniforms.c2, uniforms.c3,
        uniforms.c4, uniforms.c5, uniforms.c6, uniforms.c7,
        uniforms.c8, uniforms.c9, uniforms.c10, uniforms.c11,
    );
    let size = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * size;
    let count = i32(uniforms.shape.x + 0.5);
    // Half the pen, in the same device space the distance comes out in: a percentage of the box's
    // short side, so the stroke keeps its weight relative to the shape it draws.
    let half = uniforms.shape.y * 0.01 * min(size.x, size.y) * 0.5;
    var nearest = 1e20f;
    for (var i = 0; i + 1 < count; i = i + 1) {
        let a = (vec2<f32>(points[i / 2][(i % 2) * 2], points[i / 2][(i % 2) * 2 + 1]) * 0.01
            - vec2<f32>(0.5)) * size;
        let b = (vec2<f32>(points[(i + 1) / 2][((i + 1) % 2) * 2], points[(i + 1) / 2][((i + 1) % 2) * 2 + 1])
            * 0.01 - vec2<f32>(0.5)) * size;
        let edge = b - a;
        let w = p - a;
        let closest = w - edge * clamp(dot(w, edge) / max(dot(edge, edge), 1e-9), 0.0, 1.0);
        nearest = min(nearest, dot(closest, closest));
    }
    // A one-point "path" still draws its cap: the distance to the point itself, which is what the
    // loop never visits when there is no segment to visit.
    if (count == 1) {
        let only = (vec2<f32>(points[0][0], points[0][1]) * 0.01 - vec2<f32>(0.5)) * size;
        nearest = dot(p - only, p - only);
    }
    let dist = sqrt(nearest) - half;
    let cov = sdf_coverage_at(dist, sdf_footprint(dist));
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A pen of `width` percent drawn along `points`.
///
/// Open, always: a closed outline is what `MaskPolygon` is for, and asking a stroke to close would
/// double the distance at the seam unless the last point repeated the first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskStroke {
    points: [Point; MAX_POINTS],
    count: usize,
    /// Pen width, percent of the box's short side.
    width: f32,
}

impl MaskStroke {
    /// A pen `width` percent wide along `points`, in percent of the box.
    ///
    /// Two points is a line and more is a polyline; a curve is the caller's to subdivide, because
    /// the subdivision is a fact about what it draws rather than about the pen.
    pub fn new(width: f32, points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        let points: Vec<(f32, f32)> = points.into_iter().collect();
        let count = points.len();
        assert!(
            (1..=MAX_POINTS).contains(&count),
            "a stroke mask is 1 to {MAX_POINTS} points and got {count}"
        );
        let mut placed = [Point { x: 0.0, y: 0.0 }; MAX_POINTS];
        for (slot, (x, y)) in placed.iter_mut().zip(points) {
            *slot = Point { x, y };
        }
        Self {
            points: placed,
            count,
            width,
        }
    }
}

impl Pass for MaskStroke {
    fn body(&self) -> &'static str {
        MASK_STROKE_WGSL
    }

    fn param_lanes(&self) -> usize {
        // Two points per lane, then the count and the width.
        MAX_POINTS * 2 + 4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        for (index, point) in self.points[..self.count].iter().enumerate() {
            write_lanes(lanes, index * 2, &[point.x, point.y]);
        }
        write_lanes(
            lanes,
            MAX_POINTS * 2,
            &[self.count as f32, self.width, 0.0, 0.0],
        );
    }
}

#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;

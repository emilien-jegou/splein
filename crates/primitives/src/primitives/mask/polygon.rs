// Responsibility: Polygon coverage — an outline of any shape, as the signed distance to its own edges.

use super::imports::write_lanes;
use riode_core::foundation::{Geo, Pass};
use riode_primitives_grammar::mask::{Point, MAX_POINTS};

/// The polygon's coverage, as a distance to its outline.
///
/// One loop over the edges answers both questions a coverage field needs: how far the fragment is
/// from the nearest edge, and whether it is inside. The first is the usual point-to-segment
/// minimum; the second is a crossing count rather than a winding test, so a concave outline — a
/// star's arm, a bubble's tail — is inside exactly where the crossings say it is. Both are exact for
/// a straight edge, and the coverage ramp the engine already owns turns the distance into area.
///
/// The corners arrive in percent of the box and are placed on the same axes as `uv`, which is what
/// makes a polygon stretch with its box instead of keeping the size it was authored at.
pub const MASK_POLYGON_WGSL: &str = r#"// pass-uniforms: PolygonUniforms
struct PolygonUniforms {
    // Two corners per lane, in percent of the box: `xy` is corner `2n` and `zw` is corner `2n + 1`.
    // Twelve fields rather than `array<vec4<f32>, 12>`: the composer passes a struct one argument
    // per uniform lane, so a member that is an array is one argument nobody can build.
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
    // How many corners are written, then three spares.
    shape: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: PolygonUniforms) {
    let corners = array<vec4<f32>, 12>(
        uniforms.c0, uniforms.c1, uniforms.c2, uniforms.c3,
        uniforms.c4, uniforms.c5, uniforms.c6, uniforms.c7,
        uniforms.c8, uniforms.c9, uniforms.c10, uniforms.c11,
    );
    let size = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * size;
    let count = i32(uniforms.shape.x + 0.5);
    var nearest = 1e20f;
    var winding = 1.0;
    for (var i = 0; i < count; i = i + 1) {
        // The edge is `previous -> this`, so the loop closes on itself at `i == 0`.
        let j = select(count - 1, i - 1, i > 0);
        let a = (vec2<f32>(corners[i / 2][(i % 2) * 2], corners[i / 2][(i % 2) * 2 + 1]) * 0.01
            - vec2<f32>(0.5)) * size;
        let b = (vec2<f32>(corners[j / 2][(j % 2) * 2], corners[j / 2][(j % 2) * 2 + 1]) * 0.01
            - vec2<f32>(0.5)) * size;
        let edge = b - a;
        let w = p - a;
        let closest = w - edge * clamp(dot(w, edge) / max(dot(edge, edge), 1e-9), 0.0, 1.0);
        nearest = min(nearest, dot(closest, closest));
        // A crossing that runs one way and one that runs the other cancel, so the sign is the
        // parity of the crossings above the fragment — a count, not an orientation.
        let down = p.y >= a.y;
        let up = p.y < b.y;
        let right = edge.x * w.y > edge.y * w.x;
        if ((down && up && right) || (!down && !up && !right)) {
            winding = -winding;
        }
    }
    let dist = winding * sqrt(nearest);
    let cov = sdf_coverage_at(dist, sdf_footprint(dist));
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A closed outline through its corners, each in percent of the node's box.
///
/// Not `MaskBox` with a radius: a box cannot say where a star's arms point, and a polygon cannot say
/// how round a corner is, so the two stages are different questions rather than one with a flag.
///
/// The corners are percentages for the reason the grammar states: a mask cuts the box it is attached
/// to, so a corner in px would keep its size through a resize and a zoom. The count is bounded by
/// [`MAX_POINTS`] because the shader's lanes are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskPolygon {
    corners: [Point; MAX_POINTS],
    count: usize,
}

impl MaskPolygon {
    /// An outline through `corners`, in percent of the box, in the order they are joined.
    ///
    /// The last corner closes back to the first, so the list does not repeat it. Fewer than three
    /// corners is not an area and more than [`MAX_POINTS`] is more than the stage can carry: both
    /// are authoring mistakes, and the grammar refuses them before a view is built, which is why
    /// this constructor asserts rather than returning a `Result` no caller could act on.
    pub fn new(corners: impl IntoIterator<Item = (f32, f32)>) -> Self {
        let corners: Vec<(f32, f32)> = corners.into_iter().collect();
        let count = corners.len();
        assert!(
            (3..=MAX_POINTS).contains(&count),
            "a polygon mask is 3 to {MAX_POINTS} corners and got {count}"
        );
        let mut placed = [Point { x: 0.0, y: 0.0 }; MAX_POINTS];
        for (slot, (x, y)) in placed.iter_mut().zip(corners) {
            *slot = Point { x, y };
        }
        Self {
            corners: placed,
            count,
        }
    }
}

impl Pass for MaskPolygon {
    fn body(&self) -> &'static str {
        MASK_POLYGON_WGSL
    }

    fn param_lanes(&self) -> usize {
        // Two corners per lane, then the count's own lane.
        MAX_POINTS * 2 + 4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        // A corner's two numbers land in one lane's `xy` or `zw`, which is the flat order
        // `(2i, 2i + 1)` — the packing the shader reads back with `i / 2` and `(i % 2) * 2`.
        for (index, corner) in self.corners[..self.count].iter().enumerate() {
            write_lanes(lanes, index * 2, &[corner.x, corner.y]);
        }
        write_lanes(lanes, MAX_POINTS * 2, &[self.count as f32, 0.0, 0.0, 0.0]);
    }
}

#[cfg(test)]
#[path = "polygon_tests.rs"]
mod tests;

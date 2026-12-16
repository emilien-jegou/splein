// Responsibility: Inset coverage — a rounded box inside the box, for a silhouette that is a fraction of it.

use super::imports::write_lanes;
use riode_core::foundation::{Geo, Pass};

/// The inset's coverage: a rounded box whose edges are percentages of the node's own box.
///
/// `MaskBox` is the whole box, which is what a card wants. A silhouette whose *body* is a fraction of
/// the box it paints in — a speech bubble above its tail, a badge above its notch — needs a box of its
/// own, and the two are the same body with a rect that is not the node's. The edges are CSS
/// `inset()`'s four percentages, clockwise from the top, and the radius is a percentage of the box's
/// short side, like `box(30%)`'s.
pub const MASK_INSET_WGSL: &str = r#"// pass-uniforms: InsetUniforms
struct InsetUniforms {
    // How far in from each edge: top, right, bottom, left.
    edges: vec4<f32>,
    // Corner radius, percent of the box's short side, then three spares.
    shape: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: InsetUniforms) {
    let size = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * size;
    // The rect the box occupies, on the same centred axes as `p`: each edge's percentage decides
    // one side, so a body that stops at 82% of the height says `inset(0 0 18 0)`.
    let lo = (vec2<f32>(uniforms.edges.w, uniforms.edges.x) * 0.01 - vec2<f32>(0.5)) * size;
    let hi = (vec2<f32>(1.0 - uniforms.edges.y * 0.01, 1.0 - uniforms.edges.z * 0.01)
        - vec2<f32>(0.5)) * size;
    let center = (lo + hi) * 0.5;
    let half = max((hi - lo) * 0.5, vec2<f32>(0.0));
    let r = min(uniforms.shape.x * 0.01 * min(size.x, size.y), min(half.x, half.y));
    let q = abs(p - center) - half + vec2<f32>(r, r);
    let dist = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let cov = sdf_coverage_at(dist, sdf_footprint(dist));
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A rounded box inset from each edge, in percent of the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskInset {
    /// Top, right, bottom, left.
    edges: [f32; 4],
    /// Corner radius, percent of the box's short side. Zero is a square box.
    radius: f32,
}

impl MaskInset {
    /// The box left after insetting `top`, `right`, `bottom` and `left` percent.
    pub fn new(edges: [f32; 4]) -> Self {
        Self { edges, radius: 0.0 }
    }

    /// Round the corners by `percent` of the box's short side.
    pub fn radius(mut self, percent: f32) -> Self {
        self.radius = percent;
        self
    }
}

impl Pass for MaskInset {
    fn body(&self) -> &'static str {
        MASK_INSET_WGSL
    }

    fn param_lanes(&self) -> usize {
        8
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(lanes, 0, &self.edges);
        write_lanes(lanes, 4, &[self.radius, 0.0, 0.0, 0.0]);
    }
}

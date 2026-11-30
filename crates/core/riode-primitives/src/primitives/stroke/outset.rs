// Single responsibility: A stroke drawn outside the shape with a gap, so the outline floats beside the box instead of straddling its edge.

use super::imports::write_lanes;
use riode::foundation::{Chain, Color, Geo, Outsets, Pass, Reach};
use riode::reactive::prop::{IntoProp, Prop};

pub const OUTSET_STROKE_WGSL: &str = r#"// pass-uniforms: OutsetStrokeUniforms
struct OutsetStrokeUniforms {
    color: vec4<f32>,
    // width px, gap px, corner radius px, unused
    geometry: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: OutsetStrokeUniforms) {
    // The node box inside the coverage region: `geo.width/height` is the region, grown by the
    // paint's outsets, and resolving a silhouette against it would inflate the ring by that band.
    let origin = vec2<f32>(geo.content_x, geo.content_y);
    let size = vec2<f32>(geo.content_width, geo.content_height);
    let gap = uniforms.geometry.y * geo.dpr;

    // The stroked box is the node box grown by the gap on every side, so the annulus lands
    // between `gap - width/2` and `gap + width/2` outside the shape.
    let half = size * 0.5 + vec2<f32>(gap, gap);
    let p = (*payload).local - (origin + size * 0.5);

    // Radii grow with the box so a rounded ring stays concentric instead of pinching at the corners.
    var r = min(uniforms.geometry.z * geo.dpr + gap, min(half.x, half.y));
    let q = abs(p) - half + vec2<f32>(r, r);
    let shape = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;

    let d = abs(shape) - uniforms.geometry.x * geo.dpr * 0.5;
    let coverage = sdf_coverage(d);

    let src = uniforms.color;
    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

/// A stroke centred on a box grown by `gap`, i.e. an outline floating outside the shape.
///
/// [`Stroke`](super::Stroke) hugs the edge — half of it under the control's own fill. This one
/// leaves the gap browsers express as `outline-offset`, which is what makes a focus ring read as a
/// ring rather than a thicker border, and what keeps it legible over a filled control.
#[derive(Clone, Debug, PartialEq)]
pub struct OutsetStroke {
    /// Stroke width in logical px.
    pub width: f32,
    pub color: Color,
    /// Distance from the shape edge to the *near* side of the stroke, in logical px. `0` reproduces
    /// a centred stroke's outward half.
    pub gap: f32,
    /// The shape's corner radius, in logical px, so the ring follows a rounded control.
    pub radius: f32,
}

impl OutsetStroke {
    pub fn new(width: f32, color: impl Into<Color>, gap: f32) -> Self {
        Self {
            width: width.into(),
            color: color.into(),
            gap: gap.max(0.0),
            radius: 0.0,
        }
    }

    /// Follows a control rounded by `radius`.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius.max(0.0);
        self
    }
}

impl Pass for OutsetStroke {
    fn wgsl(&self) -> &'static str {
        OUTSET_STROKE_WGSL
    }

    /// The whole band lives outside the node box, so the coverage region has to grow by the gap
    /// plus the outward half of the stroke — otherwise the ring is scissored at the box edge.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::painting(Outsets::all((self.gap + self.width * 0.5).ceil()))
    }

    fn uniform_size(&self) -> usize {
        // Two vec4 lanes: the colour, then width / gap / radius / a spare.
        32
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        let lin = self.color.to_linear();
        write_lanes(buffer, 0, &[lin.r, lin.g, lin.b, lin.a]);
        write_lanes(buffer, 4, &[self.width, self.gap, self.radius, 0.0]);
    }
}

impl IntoProp<Chain> for OutsetStroke {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

// Single responsibility: A stroke drawn outside the shape with a gap, so the outline floats beside the box instead of straddling its edge.

use super::imports::write_lanes;
use riode_core::foundation::{Chain, Color, Geo, Outsets, Pass, Reach};
use riode_core::reactive::prop::{IntoProp, Prop};

pub const OUTSET_STROKE_WGSL: &str = r#"// pass-uniforms: OutsetStrokeUniforms
struct OutsetStrokeUniforms {
    color: vec4<f32>,
    // width px, gap px, corner radius px, unused
    geometry: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: OutsetStrokeUniforms) {
    // The node box inside the coverage region: `geo.width/height` is the region, grown by the
    // paint's outsets, and resolving a silhouette against it would inflate the ring by that band.
    // `local` is already the box's own space, so the box starts at zero in it.
    let size = vec2<f32>(geo.content_width, geo.content_height);
    let gap = uniforms.geometry.y * geo.dpr;

    // The stroked box is the node box grown by the gap on every side, so the annulus lands
    // between `gap - width/2` and `gap + width/2` outside the shape.
    let half = size * 0.5 + vec2<f32>(gap, gap);
    let p = (*payload).local - size * 0.5;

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
            width,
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

impl std::str::FromStr for OutsetStroke {
    type Err = String;

    /// The `outline=` grammar, read as a value — the twin of `outline="2 #6366F1 2"` and of
    /// `outline!`.
    ///
    /// The parser is `riode_primitives_grammar::stroke`'s, the same one the attribute reads: the width, the
    /// required colour and the gap — zero when it is omitted, so a ring sits on the box's edge unless
    /// the author moves it out. Both lengths are resolved at `dsf = 1` for the same reason as the
    /// inset stroke: the surface's scale reaches a band in `roadmap/units.md`'s p2.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_primitives_grammar::stroke::parse_outset(s).map_err(|error| error.to_string())?;
        Ok(OutsetStroke::new(
            spec.width.points(1.0),
            super::colour(spec.colour),
            spec.gap.points(1.0),
        ))
    }
}

impl From<&str> for OutsetStroke {
    /// A malformed outline is a dev failure, never a silent ring: it panics in debug and draws
    /// nothing in release.
    fn from(s: &str) -> Self {
        match s.parse::<OutsetStroke>() {
            Ok(outline) => outline,
            Err(message) => {
                debug_assert!(false, "invalid outline `{s}`: {message}");
                OutsetStroke::new(0.0, Color::BLACK, 0.0)
            }
        }
    }
}

riode_core::impl_from_string_via_str!(OutsetStroke);

#[cfg(test)]
mod outset_grammar_tests {
    use super::*;

    #[test]
    fn the_twin_agrees_with_the_constructor() {
        let parsed = "2 #6366F1 2".parse::<OutsetStroke>().expect("a ring");
        let built = OutsetStroke::new(2.0, Color::hex(0x6366F1), 2.0);
        assert_eq!((parsed.width, parsed.color, parsed.gap), (built.width, built.color, built.gap));
        // The gap defaults to zero: a ring on the box's edge.
        let flush = "2 #6366F1".parse::<OutsetStroke>().expect("no gap");
        assert_eq!(flush.gap, 0.0);
    }

    #[test]
    fn an_outline_needs_its_colour() {
        let error = "2".parse::<OutsetStroke>().expect_err("no colour");
        assert!(error.contains("colour"), "{error}");
    }
}

impl Pass for OutsetStroke {
    fn body(&self) -> &'static str {
        OUTSET_STROKE_WGSL
    }

    /// The whole band lives outside the node box, so the coverage region has to grow by the gap
    /// plus the outward half of the stroke — otherwise the ring is scissored at the box edge.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::painting(Outsets::all((self.gap + self.width * 0.5).ceil()))
    }

    fn param_lanes(&self) -> usize {
        // Two vec4 lanes: the colour, then width / gap / radius / a spare.
        8
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        let lin = self.color.to_linear();
        write_lanes(lanes, 0, &[lin.r, lin.g, lin.b, lin.a]);
        write_lanes(lanes, 4, &[self.width, self.gap, self.radius, 0.0]);
    }
}

impl IntoProp<Chain> for OutsetStroke {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

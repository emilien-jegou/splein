// Single responsibility: Stroke/border shader stage conforming to the Section 3 RFC contract.

mod imports {
    pub(super) use crate::foundation::uniform::{write_lane, write_lanes};
}

mod outset;

pub use outset::{OutsetStroke, OUTSET_STROKE_WGSL};

use imports::{write_lane, write_lanes};
use riode::foundation::{Chain, Color, Geo, Outsets, Pass, Reach};
use riode::reactive::prop::{IntoProp, Prop};

pub const STROKE_WGSL: &str = r#"
struct StrokeUniforms {
    color: vec4<f32>,
    width: f32,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: StrokeUniforms) {
    let half_w = uniforms.width * geo.dpr * 0.5;

    // Annulus / border distance: distance to the shape boundary (|d| - half_width)
    let d = abs((*payload).dist) - half_w;
    let coverage = sdf_coverage(d);

    let src = uniforms.color;

    // Premultiplied alpha blend over current payload color
    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    pub fn new(width: f32, color: impl Into<Color>) -> Self {
        Self {
            width: width.into(),
            color: color.into(),
        }
    }
}

impl std::str::FromStr for Stroke {
    type Err = String;

    /// The `stroke=` grammar, read as a value — the twin of `stroke="1 white"` and of `stroke!`.
    ///
    /// The parser is `riode_grammar::stroke`'s, the same one the attribute reads, so the width, the
    /// `px` suffix, the colour words and the black default are one answer for both doors.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_grammar::stroke::parse(s).map_err(|error| error.to_string())?;
        Ok(Stroke {
            width: spec.width,
            color: colour(spec.colour),
        })
    }
}

impl From<&str> for Stroke {
    /// A malformed stroke is a dev failure, never a silent hairline: it panics in debug and draws
    /// nothing in release. A border that lost its width reads as a design choice.
    fn from(s: &str) -> Self {
        match s.parse::<Stroke>() {
            Ok(stroke) => stroke,
            Err(message) => {
                debug_assert!(false, "invalid stroke `{s}`: {message}");
                Stroke::new(0.0, Color::BLACK)
            }
        }
    }
}

riode::impl_from_string_via_str!(Stroke);

/// A grammar colour as the `Color` the stages paint with.
///
/// The grammar owns the vocabulary and the arithmetic — `#f80` is expanded to `#FF8800` there — so
/// this is a spelling translation, not a second parser.
pub(in crate::primitives) fn colour(spec: riode_grammar::colour::Spec) -> Color {
    match spec {
        riode_grammar::colour::Spec::Hex(hex) => {
            let (r, g, b, a) = hex.channels();
            Color::rgba8(r, g, b, a)
        }
        riode_grammar::colour::Spec::Named(named) => named_colour(named),
    }
}

/// The `Color` a colour word means, in one table for both stroke props.
fn named_colour(named: riode_grammar::colour::Named) -> Color {
    match named {
        riode_grammar::colour::Named::Transparent => Color::rgba8(0, 0, 0, 0),
        riode_grammar::colour::Named::Black => Color::BLACK,
        riode_grammar::colour::Named::White => Color::rgba8(255, 255, 255, 255),
        riode_grammar::colour::Named::Red => Color::rgba8(255, 0, 0, 255),
        riode_grammar::colour::Named::Green => Color::rgba8(0, 255, 0, 255),
        riode_grammar::colour::Named::Blue => Color::rgba8(0, 0, 255, 255),
    }
}

#[cfg(test)]
mod stroke_grammar_tests {
    use super::*;

    #[test]
    fn the_twin_agrees_with_the_constructor() {
        assert_eq!(
            "1 #FFFFFF14".parse::<Stroke>(),
            Ok(Stroke::new(1.0, Color::rgba8(0xFF, 0xFF, 0xFF, 0x14)))
        );
        assert_eq!("1px white".parse::<Stroke>(), Ok(Stroke::new(1.0, Color::rgba8(255, 255, 255, 255))));
        // No colour is black, the default the grammar fills.
        assert_eq!("2".parse::<Stroke>(), Ok(Stroke::new(2.0, Color::BLACK)));
    }

    #[test]
    fn a_malformed_stroke_is_reported() {
        let error = "1 white 2".parse::<Stroke>().expect_err("a stroke has no gap");
        assert!(error.contains("outline"), "{error}");
    }
}

impl Pass for Stroke {
    fn stage(&self) -> riode::foundation::pass::StageId {
        riode::foundation::pass::StageId::of("stroke")
    }

    /// The annulus is centered on the shape boundary: half its width lies
    /// outside the node box. The compiler grows the coverage box by this so
    /// the outward band is never scissored or culled; the shape geometry keeps
    /// the node box, so the band stays centered on the edge it strokes.
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::painting(Outsets::all((self.width * 0.5).ceil()))
    }

    fn uniform_size(&self) -> usize {
        // WGSL 16-byte alignment: vec4<f32> (16 bytes) + f32 + 12 bytes pad = 32 bytes
        32
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        // [0..16]: color (RGBA f32) — linear RGB (see fill::write_uniforms).
        let lin = self.color.to_linear();
        write_lanes(buffer, 0, &[lin.r, lin.g, lin.b, lin.a]);

        // [16..20]: stroke width
        write_lane(buffer, 4, self.width);

        // [20..32]: zero padding for 16-byte struct alignment
        buffer[20..32].fill(0);
    }
}

impl IntoProp<Chain> for Stroke {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}



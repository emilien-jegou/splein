// Single responsibility: Stroke/border shader stage conforming to the Section 3 RFC contract.

mod imports {
    pub(super) use crate::foundation::uniform::{write_lane, write_lanes};
}

mod outset;
mod side;

pub use outset::{OutsetStroke, OUTSET_STROKE_WGSL};
pub use side::{SideStroke, Sides};

use imports::{write_lane, write_lanes};
use riode_core::foundation::{Chain, Color, Geo, Measure, Outsets, Pass, Reach};
use riode_core::reactive::prop::{IntoProp, Prop};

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
    /// The band's width **with the unit it was written in**: `1px` is one pixel of the surface this
    /// frame is drawn on and `1pt` is a point, and only the pass knows which surface that is. A
    /// computed number is points.
    pub width: Measure,
    pub color: Color,
}

impl Stroke {
    /// A band `width` points wide — the computed door. An authored `stroke="1px"` keeps its device
    /// unit through [`Stroke`]'s `FromStr`, not through this.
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
    /// The parser is `riode_primitives_grammar::stroke`'s, the same one the attribute reads, so the width,
    /// its unit, the colour words and the black default are one answer for both doors.
    ///
    /// The width keeps its unit: `params` resolves it against `Geo::density`, which is the surface
    /// the frame is drawn on, so `1px` is one device pixel at every scale and `1pt` is one pixel at
    /// `@1x` and one and a half at `@1.5`.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_primitives_grammar::stroke::parse(s).map_err(|error| error.to_string())?;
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

riode_core::impl_from_string_via_str!(Stroke);

/// A grammar colour as the `Color` the stages paint with.
///
/// The grammar owns the vocabulary and the arithmetic — `#f80` is expanded to `#FF8800` there — so
/// this is a spelling translation, not a second parser.
pub(in crate::primitives) fn colour(spec: riode_grammar::colour::Spec) -> Color {
    match spec {
        riode_grammar::colour::Spec::Hex(hex) => {
            let (r, g, b, a) = hex.channels();
            Color::rgba8().r(r).g(g).b(b).a(a).call()
        }
        riode_grammar::colour::Spec::Named(named) => named_colour(named),
    }
}

/// The `Color` a colour word means, in one table for both stroke props.
fn named_colour(named: riode_grammar::colour::Named) -> Color {
    match named {
        riode_grammar::colour::Named::Transparent => Color::rgba8().r(0).g(0).b(0).a(0).call(),
        riode_grammar::colour::Named::Black => Color::BLACK,
        riode_grammar::colour::Named::White => Color::rgba8().r(255).g(255).b(255).a(255).call(),
        riode_grammar::colour::Named::Red => Color::rgba8().r(255).g(0).b(0).a(255).call(),
        riode_grammar::colour::Named::Green => Color::rgba8().r(0).g(255).b(0).a(255).call(),
        riode_grammar::colour::Named::Blue => Color::rgba8().r(0).g(0).b(255).a(255).call(),
    }
}

#[cfg(test)]
mod stroke_grammar_tests {
    use super::*;
    use riode_core::foundation::Finite;

    #[test]
    fn the_twin_agrees_with_the_constructor() {
        // The grammar's own default for a stroke is a *device* pixel, so the twin of the
        // constructor is the `pt` spelling: `Stroke::new` speaks points.
        assert_eq!(
            "1pt #FFFFFF14".parse::<Stroke>(),
            Ok(Stroke::new(
                1.0,
                Color::rgba8().r(0xFF).g(0xFF).b(0xFF).a(0x14).call()
            ))
        );
        assert_eq!(
            "1 #FFFFFF14".parse::<Stroke>(),
            Ok(Stroke {
                width: Measure::Pixels(Finite::constant(1.0)),
                color: Color::rgba8().r(0xFF).g(0xFF).b(0xFF).a(0x14).call(),
            }),
            "a bare number on a stroke is one device pixel"
        );
        // A stated pixel is a *device* width and stays one; a bare number is points.
        assert_eq!(
            "1px white".parse::<Stroke>(),
            Ok(Stroke {
                width: Measure::Pixels(Finite::constant(1.0)),
                color: Color::rgba8().r(255).g(255).b(255).a(255).call(),
            })
        );
        // No colour is black, the default the grammar fills.
        assert_eq!(
            "2".parse::<Stroke>(),
            Ok(Stroke {
                width: Measure::Pixels(Finite::constant(2.0)),
                color: Color::BLACK,
            })
        );
    }

    /// The lane the shader reads, at a stated surface.
    ///
    /// `1px` is one pixel of the display whatever the display is, so the points it occupies shrink
    /// as the surface gets finer — and the shader multiplies by `geo.dpr`, which puts the pixel
    /// back. `1pt` is a point, so it is one pixel at `@1x` and two at `@2`. Before `Geo::density`
    /// existed both arrived as `1.0` points and a hairline grew with the display.
    #[test]
    fn a_device_width_and_a_point_width_resolve_against_the_surface() {
        let lane = |value: &str, density: f32| {
            let stroke: Stroke = value.parse().expect("a stroke");
            let mut lanes = [0.0f32; 8];
            stroke.params(&Geo::default().with_density(density), &mut lanes);
            lanes[4]
        };
        for density in [1.0_f32, 1.5, 2.0, 3.0] {
            assert!(
                (lane("1px", density) * density - 1.0).abs() < 1e-6,
                "at density {density} a 1px band is {} points",
                lane("1px", density)
            );
        }
        assert_eq!(lane("1pt", 2.0), 1.0, "a point is a point");
        assert_eq!(lane("1pt", 1.0), 1.0);
        // And the coverage box grows by the device half-width, not the point one.
        let stroke: Stroke = "1px".parse().expect("a stroke");
        let reach = stroke.reach(&Geo::default().with_density(2.0));
        assert_eq!(
            reach.outset.left, 1.0,
            "half of a half-point band rounds out to one point"
        );
    }

    #[test]
    fn a_malformed_stroke_is_reported() {
        let error = "1 white 2"
            .parse::<Stroke>()
            .expect_err("a stroke has no gap");
        assert!(error.contains("outline"), "{error}");
    }
}

impl Pass for Stroke {
    fn body(&self) -> &'static str {
        STROKE_WGSL
    }

    /// The annulus is centered on the shape boundary: half its width lies
    /// outside the node box. The compiler grows the coverage box by this so
    /// the outward band is never scissored or culled; the shape geometry keeps
    /// the node box, so the band stays centered on the edge it strokes.
    fn reach(&self, geo: &Geo) -> Reach {
        Reach::painting(Outsets::all((self.width.points(geo.density) * 0.5).ceil()))
    }

    fn param_lanes(&self) -> usize {
        8 // vec4<f32> colour, then the width in the next lane and three spent on alignment
    }

    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        // Lanes 0..4: colour — linear RGB, converted once here (see `fill`).
        let lin = self.color.to_linear();
        write_lanes(lanes, 0, &[lin.r, lin.g, lin.b, lin.a]);
        // Lane 4: stroke width, in points — the shader scales it by `geo.dpr`, so a device unit
        // arrives as `1 / density` points and stays one pixel however fine the surface is. The rest
        // of the lane is alignment, and arrives already zero.
        write_lane(lanes, 4, self.width.points(geo.density));
    }
}

impl IntoProp<Chain> for Stroke {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

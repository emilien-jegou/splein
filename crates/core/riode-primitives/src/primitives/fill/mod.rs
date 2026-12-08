// Single responsibility: The surface-slot fill stage — solid colour or gradient — and the `Paint` value its prop takes.

mod gradient;
mod gradient_wgsl;

pub use gradient::{Gradient, GradientKind, MAX_STOPS};
pub use gradient_wgsl::{GRADIENT_WGSL, RADIAL_GRADIENT_WGSL};

mod imports {
    pub(super) use crate::foundation::uniform::write_lanes;
}

use imports::write_lanes;
use riode::dsl::ApplyGroupProp;
use riode::foundation::{Color, Geo, LayerPaint, Chain, Pass};
use riode::reactive::prop::{IntoProp, IntoPropValue, Prop};
use riode_prop_macros::ViewProps;

pub const FILL_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let coverage = sdf_coverage((*payload).dist);
    let src = uniforms;
    
    // Premultiplied alpha blend over current payload color
    let out_a = src.a * coverage + (*payload).color.a * (1.0 - src.a * coverage);
    let out_rgb = src.rgb * src.a * coverage + (*payload).color.rgb * (1.0 - src.a * coverage);
    (*payload).color = vec4<f32>(out_rgb, out_a);
}
"#;

#[derive(Clone, Debug, PartialEq, ViewProps)]
#[prop(name = fill, order = 100, ctor = paint, args = Paint)]
pub struct Fill {
    pub paint: Paint,
}

impl Fill {
    pub fn new(color: impl Into<Color>) -> Self {
        Self {
            paint: Paint::Solid(color.into()),
        }
    }

    pub fn solid(color: impl Into<Color>) -> Self {
        Self::new(color)
    }

    /// The marker's constructor: any paint — a colour, a gradient, the enum.
    pub fn paint(paint: impl Into<Paint>) -> Self {
        Self {
            paint: paint.into(),
        }
    }
}

impl Pass for Fill {
    fn body(&self) -> &'static str {
        match &self.paint {
            Paint::Solid(_) | Paint::List(_) => FILL_WGSL,
            Paint::Gradient(gradient) => gradient.body(),
        }
    }

    fn param_lanes(&self) -> usize {
        match &self.paint {
            // A list is flattened at apply time and never compiles as one pass.
            Paint::Solid(_) | Paint::List(_) => 4, // vec4<f32> (RGBA)
            Paint::Gradient(gradient) => gradient.param_lanes(),
        }
    }

    fn params(&self, geo: &Geo, lanes: &mut [f32]) {
        match &self.paint {
            Paint::List(_) => {}
            Paint::Solid(color) => {
                // Linear-light contract: shader uniforms carry linear RGB (the
                // sRGB-encoded author color converts once, here, at the CPU
                // boundary); the sRGB-tagged render target re-encodes on store.
                let lin = color.to_linear();
                write_lanes(lanes, 0, &[lin.r, lin.g, lin.b, lin.a]);
            }
            Paint::Gradient(gradient) => gradient.params(geo, lanes),
        }
    }
}

impl ApplyGroupProp for Fill {
    fn apply_group(self, paint: &mut LayerPaint) {
        if let Paint::List(materials) = self.paint {
            // A material list is several stages, not one: append each in
            // order and never the wrapping Fill itself.
            for material in materials {
                material.apply_group(paint);
            }
            return;
        }
        paint.surface = Some(match paint.surface.take() {
            Some(material) => material.with_pass(self),
            None => Chain::collect([self]),
        });
    }
}

impl IntoProp<Chain> for Fill {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect([self]))
    }
}

/// What a surface slot paints: a solid colour or a gradient.
///
/// The `fill` prop takes this (`#[prop(args = Paint)]`), so both the array
/// literal form (`surface={[Gradient::linear(…)]}`) and the plain forms
/// (`fill=0x…`, `fill="#…"`) lower into one value that knows how to append
/// itself to a box's surface chain.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    Gradient(Gradient),
    /// An ordered material list (`fill="#101014, linear-gradient(...)"`): the
    /// stages append to the surface chain in order (T5.1). The list is
    /// flattened at apply time and never compiles as one pass.
    List(Vec<Paint>),
}

impl Paint {
    /// A flat colour — the value `fill=0x…` and `fill="#…"` both lower to, built by hand.
    pub fn solid(color: impl Into<Color>) -> Self {
        Self::Solid(color.into())
    }

    /// One gradient — the value `fill="linear-gradient(…)"` lowers to.
    pub fn gradient(gradient: impl Into<Gradient>) -> Self {
        Self::Gradient(gradient.into())
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

impl From<Gradient> for Paint {
    fn from(gradient: Gradient) -> Self {
        Self::Gradient(gradient)
    }
}

impl IntoPropValue<Paint> for Paint {
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(self)
    }
}

impl IntoPropValue<Paint> for Color {
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(Paint::Solid(self))
    }
}

impl IntoPropValue<Paint> for Gradient {
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(Paint::Gradient(self))
    }
}

impl IntoPropValue<Paint> for &str {
    /// The grammar string, read at the call site — `fill={"#101014, linear-gradient(…)"}` beside
    /// the literal `fill="#101014"`. A malformed paint is the dev failure `From<&str>` already is.
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(Paint::from(self))
    }
}

impl IntoPropValue<Paint> for String {
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(Paint::from(self.as_str()))
    }
}

impl IntoPropValue<Paint> for u32 {
    fn into_prop_value(self) -> Prop<Paint> {
        Prop::Static(Paint::Solid(Color::from(self)))
    }
}

impl ApplyGroupProp for Paint {
    fn apply_group(self, paint: &mut LayerPaint) {
        match self {
            Self::List(materials) => {
                for material in materials {
                    material.apply_group(paint);
                }
            }
            Self::Solid(color) => Fill::solid(color).apply_group(paint),
            Self::Gradient(gradient) => {
                paint.surface = Some(match paint.surface.take() {
                    Some(material) => material.with_pass(gradient),
                    None => Chain::collect([gradient]),
                });
            }
        }
    }
}

impl std::str::FromStr for Paint {
    type Err = String;

    /// The `fill=` grammar, read as a value — the twin of `fill="…"` and of `fill!`.
    ///
    /// The parser is `riode-grammar::paint`'s, the same one the attribute reads, so the colour
    /// spellings, the two gradient forms, the stop spread and the material list are one answer for
    /// both doors. This is the only twin that did not exist before the grammar moved: `Color` had a
    /// `FromStr`, and a gradient or a material list had nothing, so a theme file could not spell one.
    ///
    /// One material lowers to itself — `Paint::Solid`, `Paint::Gradient` — and a list to
    /// `Paint::List`, which appends its materials to the surface chain in order. A caller that wanted
    /// a gradient should not have to know it is a one-element list.
    fn from_str(s: &str) -> Result<Self, String> {
        let materials = riode_grammar::paint::parse(s).map_err(|error| error.to_string())?;
        let mut built: Vec<Paint> = materials.into_iter().map(paint_of).collect();
        Ok(match built.len() {
            1 => built.remove(0),
            _ => Paint::List(built),
        })
    }
}

impl From<&str> for Paint {
    /// A malformed paint is a dev failure, never a silent nothing: it panics in debug and paints
    /// nothing in release. A panel that lost its fill reads as a missing element, which is the
    /// reading this twin exists to prevent.
    fn from(s: &str) -> Self {
        match s.parse::<Paint>() {
            Ok(paint) => paint,
            Err(message) => {
                debug_assert!(false, "invalid paint `{s}`: {message}");
                Paint::List(Vec::new())
            }
        }
    }
}

riode::impl_from_string_via_str!(Paint);

/// One grammar material as the value it paints.
///
/// The colour comes through [`colour`](crate::primitives::stroke::colour) — the same table `stroke`
/// and `outline` use — so a word that works in one paint prop works in all of them.
fn paint_of(material: riode_grammar::paint::Material) -> Paint {
    use riode_grammar::paint::Material;
    match material {
        Material::Colour(colour) => Paint::Solid(crate::primitives::stroke::colour(colour)),
        Material::Linear { angle, stops } => Paint::Gradient(Gradient::linear(
            angle,
            stops
                .into_iter()
                .map(|stop| (stop.at, crate::primitives::stroke::colour(stop.colour))),
        )),
        Material::Radial {
            radius,
            centre,
            stops,
        } => Paint::Gradient(Gradient::radial(
            radius,
            centre,
            stops
                .into_iter()
                .map(|stop| (stop.at, crate::primitives::stroke::colour(stop.colour))),
        )),
    }
}

#[cfg(test)]
mod paint_grammar_tests {
    use super::*;

    /// The twin agrees with the constructors: a gradient built from a string is the gradient built
    /// by hand, stops and all.
    #[test]
    fn the_twin_agrees_with_the_constructors() {
        let parsed = "#101014, linear-gradient(90deg, black, white)"
            .parse::<Paint>()
            .expect("a material list");
        let by_hand = Paint::List(vec![
            Paint::Solid(Color::hex(0x101014)),
            Paint::Gradient(Gradient::linear(
                90.0,
                [(0.0, Color::BLACK), (1.0, Color::from(0xFFFFFF))],
            )),
        ]);
        assert_eq!(parsed, by_hand);
    }

    #[test]
    fn a_single_material_is_not_a_list() {
        assert!(matches!("white".parse::<Paint>(), Ok(Paint::Solid(_))));
        assert!(matches!(
            "linear-gradient(90deg, black, white)".parse::<Paint>(),
            Ok(Paint::Gradient(_))
        ));
        assert!(matches!(
            "radial-gradient(circle 64 at 0.5 0.5, black, white)".parse::<Paint>(),
            Ok(Paint::Gradient(_))
        ));
    }

    #[test]
    fn a_malformed_paint_is_reported() {
        let error = "linear-gradient(45, black, white)".parse::<Paint>().expect_err("not an angle");
        assert!(error.contains("deg"), "{error}");
    }
}

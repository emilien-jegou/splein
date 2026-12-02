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
use riode_elements_macros::ViewProps;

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
    fn wgsl(&self) -> &'static str {
        match &self.paint {
            Paint::Solid(_) | Paint::List(_) => FILL_WGSL,
            Paint::Gradient(gradient) => gradient.wgsl(),
        }
    }

    fn uniform_size(&self) -> usize {
        match &self.paint {
            // A list is flattened at apply time and never compiles as one pass.
            Paint::Solid(_) | Paint::List(_) => 16, // vec4<f32> (RGBA)
            Paint::Gradient(gradient) => gradient.uniform_size(),
        }
    }

    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) {
        match &self.paint {
            Paint::List(_) => {}
            Paint::Solid(color) => {
                // Linear-light contract: shader uniforms carry linear RGB (the
                // sRGB-encoded author color converts once, here, at the CPU
                // boundary); the sRGB-tagged render target re-encodes on store.
                let lin = color.to_linear();
                write_lanes(buffer, 0, &[lin.r, lin.g, lin.b, lin.a]);
            }
            Paint::Gradient(gradient) => gradient.write_uniforms(geo, buffer),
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

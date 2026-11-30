// Single responsibility: Solid fill shader stage conforming to the Section 3 RFC contract.

mod gradient;

pub use gradient::{Gradient, GRADIENT_WGSL, MAX_STOPS};

mod imports {
    pub(super) use crate::foundation::uniform::write_lanes;
}

use imports::write_lanes;
use riode::dsl::ApplyGroupProp;
use riode::foundation::{Color, Geo, LayerPaint, Chain, Pass};
use riode::reactive::prop::{IntoProp, Prop};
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
#[prop(name = fill, order = 100, ctor = solid, args = Color)]
pub struct Fill {
    pub color: Color,
}

impl Fill {
    pub fn new(color: impl Into<Color>) -> Self {
        Self {
            color: color.into(),
        }
    }

    pub fn solid(color: impl Into<Color>) -> Self {
        Self::new(color)
    }
}

impl Pass for Fill {
    fn wgsl(&self) -> &'static str {
        FILL_WGSL
    }

    fn uniform_size(&self) -> usize {
        16 // vec4<f32> (RGBA)
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        // Linear-light contract: shader uniforms carry linear RGB (the
        // sRGB-encoded author color converts once, here, at the CPU
        // boundary); the sRGB-tagged render target re-encodes on store.
        let lin = self.color.to_linear();
        write_lanes(buffer, 0, &[lin.r, lin.g, lin.b, lin.a]);
    }
}

impl ApplyGroupProp for Fill {
    fn apply_group(self, paint: &mut LayerPaint) {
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

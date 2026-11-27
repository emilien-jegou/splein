// Single responsibility: Solid fill shader stage conforming to the Section 3 RFC contract.

use riode::dsl::ApplyGroupProp;
use riode::foundation::{Color, Geo, LayerPaint, Chain, Pass};
use riode::reactive::prop::{IntoProp, Prop};
use riode_elements_macros::ViewProps;

pub const FILL_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let coverage = clamp(0.5 - (*payload).dist, 0.0, 1.0);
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

    pub fn linear_gradient<I, C>(_angle_deg: f32, stops: I) -> Self
    where
        I: IntoIterator<Item = (f32, C)>,
        C: Into<Color>,
    {
        let mut iter = stops.into_iter();
        let color = iter.next().map(|(_, c)| c.into()).unwrap_or(Color::WHITE);
        Self { color }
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
        let c = [lin.r, lin.g, lin.b, lin.a];
        for (i, val) in c.iter().enumerate() {
            buffer[i * 4..(i + 1) * 4].copy_from_slice(&val.to_ne_bytes());
        }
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

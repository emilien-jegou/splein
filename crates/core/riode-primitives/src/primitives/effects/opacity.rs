// Responsibility: Multiplies a completed subtree's premultiplied color and alpha.

use riode::foundation::{EffectStage, Geo};

/// Scales a composited subtree without changing its internal paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opacity(pub f32);

impl Opacity {
    pub fn new(value: f32) -> Self {
        Self(if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            1.0
        })
    }
}

impl EffectStage for Opacity {
    fn wgsl_source(&self) -> &'static str {
        r#"
fn effect_apply_color(
    src_col: vec4<f32>,
    px: vec2<f32>,
    geo: ElementGeo,
    uniforms: vec4<f32>
) -> vec4<f32> {
    return src_col * uniforms.x;
}
"#
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        buffer[0..4].copy_from_slice(&self.0.to_ne_bytes());
    }
}

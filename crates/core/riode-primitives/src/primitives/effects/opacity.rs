// Responsibility: Multiplies a completed subtree's premultiplied color and alpha.

use super::imports::*;
use riode::foundation::{Pass, Geo};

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

/// The opacity stage: the payload's colour, scaled by the layer's alpha.
pub const OPACITY_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    (*payload).color = (*payload).color * uniforms.x;
}
"#;

impl Pass for Opacity {
    fn stage(&self) -> riode::foundation::pass::StageId {
        riode::foundation::pass::StageId::of("opacity")
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        write_lane(buffer, 0, self.0);
    }
}

// Responsibility: Multiplies a completed subtree's premultiplied color and alpha.

use super::imports::*;
use riode_core::foundation::{Pass, Geo};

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
    fn body(&self) -> &'static str {
        OPACITY_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lane(lanes, 0, self.0);
    }

    /// Full alpha multiplies by one, so the stage contributes nothing and the layer it would have
    /// forced is not opened. `Opacity::new` clamps to `0.0..=1.0`, so `1.0` is the only identity
    /// value there is.
    fn identity(&self) -> bool {
        self.0 >= 1.0
    }
}

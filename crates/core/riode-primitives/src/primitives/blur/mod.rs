mod imports {
    pub(super) use crate::foundation::uniform::write_lane;
}

use imports::write_lane;
use riode::foundation::{Geo, Needs, Pass};

pub const BLUR_WGSL: &str = include_str!("blur.wgsl");

/// What is behind, blurred by `sigma` logical px, under the layer's own content.
///
/// The radius is stated in logical px, the unit every other authored length is in: the engine
/// scales it by the frame's `dpr` when it decides how deep the capture pyramid has to be
/// (`Chain::backdrop_sigma`), and the body scales it again for the level it reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    pub sigma: f32,
}

impl Blur {
    pub fn new(sigma: f32) -> Self {
        Self { sigma }
    }
}

impl Pass for Blur {
    fn stage(&self) -> riode::foundation::pass::StageId {
        riode::foundation::pass::StageId::of("blur")
    }

    fn uniform_size(&self) -> usize {
        16 // one f32 + 12 bytes WGSL uniform padding
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        write_lane(buffer, 0, self.sigma);
    }

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }

    fn backdrop_sigma(&self, _geo: &Geo) -> f32 {
        self.sigma
    }
}

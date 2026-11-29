mod imports {
    pub(super) use crate::foundation::uniform::write_lane;
}

use imports::write_lane;
use riode::foundation::{Geo, Needs, Pass};

pub const BLUR_WGSL: &str = include_str!("blur.wgsl");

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
    fn wgsl(&self) -> &'static str {
        BLUR_WGSL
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

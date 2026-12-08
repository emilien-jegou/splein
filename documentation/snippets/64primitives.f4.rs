// 64Primitives.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::foundation::{Geo, Needs, Pass};

const Pg64_F4_VIGNETTE_WGSL: &str = r#"
// pass-uniforms: Pg64_F4_VignetteUniforms
struct Pg64_F4_VignetteUniforms {
    params: vec4<f32>,
}

fn Pg64_F4_pass_apply(payload: ptr<function, FragmentPayload>, uniforms: Pg64_F4_VignetteUniforms) {
    let amount = uniforms.params.x;
    (*payload).color = (*payload).color + (*payload).backdrop * amount * (1.0 - (*payload).color.a);
}
"#;

#[derive(Clone)]
pub struct Pg64_F4_Vignette {
    pub amount: f32,
}

impl Pass for Pg64_F4_Vignette {
    fn body(&self) -> &'static str {
        Pg64_F4_VIGNETTE_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        lanes[0] = self.amount;
    }

    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
}

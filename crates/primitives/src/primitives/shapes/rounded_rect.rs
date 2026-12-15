use super::imports::*;
use riode_core::foundation::{Geo, Length, Pass};
use riode_core::impl_shape_group_prop;
use riode_primitives_macros::ViewProps;

pub const ROUNDED_RECT_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = vec2<f32>(geo.content_width, geo.content_height) * 0.5;
    let p = (*payload).local - half_dim;
    
    // Scale radii by dpr (uniforms are logical px: [tl, tr, br, bl])
    var r = uniforms.x * geo.dpr;
    if (p.x > 0.0 && p.y < 0.0) {
        r = uniforms.y * geo.dpr;
    } else if (p.x > 0.0 && p.y > 0.0) {
        r = uniforms.z * geo.dpr;
    } else if (p.x < 0.0 && p.y > 0.0) {
        r = uniforms.w * geo.dpr;
    }
    
    r = min(r, min(half_dim.x, half_dim.y));
    let q = abs(p) - half_dim + vec2<f32>(r, r);
    (*payload).dist = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, ViewProps)]
#[prop(name = rounded, order = 0, ctor = from_length, args = Length, exclusive = "shape")]
pub struct RoundedRect {
    /// The four corner radii, as written — points, or device pixels.
    ///
    /// The unit survives to [`Pass::params`], which is where the surface is known: `rounded="2px"` is
    /// two pixels of the display whatever it is, and resolving it at the door would make that a
    /// statement about the machine the view was built on.
    pub radius: [Length; 4],
}

#[bon::bon]
impl RoundedRect {
    pub fn rect() -> Self {
        Self {
            radius: [Length::ZERO; 4],
        }
    }

    /// All four corners in points — the Rust builder's door, where a computed number is a length in
    /// the layout's own space.
    pub fn rounded(r: f32) -> Self {
        Self::from_length(Length::from(r))
    }

    /// All four corners as written, which is the door `rounded="…"` lowers to.
    pub fn from_length(radius: Length) -> Self {
        Self {
            radius: [radius; 4],
        }
    }

    #[builder]
    pub fn corners(tl: f32, tr: f32, br: f32, bl: f32) -> Self {
        Self {
            radius: [tl.into(), tr.into(), br.into(), bl.into()],
        }
    }

    /// The radii in points, against the surface the shape is painted on.
    fn resolved(&self) -> [f32; 4] {
        self.radius.map(|side| side.resolve().get())
    }
}

impl Pass for RoundedRect {
    fn body(&self) -> &'static str {
        ROUNDED_RECT_WGSL
    }

    fn param_lanes(&self) -> usize {
        4 // vec4<f32>
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(lanes, 0, &self.resolved());
    }

    fn resolve_geo(&self, geo: &mut Geo) {
        geo.corners = self.resolved();
    }
}

impl_shape_group_prop!(RoundedRect);

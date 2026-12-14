use super::imports::*;
use riode_core::foundation::{Geo, Length, Pass};
use riode_core::impl_shape_group_prop;
use riode_primitives_macros::ViewProps;

pub const SQUIRCLE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = vec2<f32>(geo.content_width, geo.content_height) * 0.5;
    let p = (*payload).local - half_dim;

    // Radius in physical device pixels
    var r = uniforms.x * geo.dpr;
    r = min(r, min(half_dim.x, half_dim.y));

    // Curvature exponent (e.g. 4.0 for standard iOS-style squircle, 2.0 for standard circle)
    let n = max(uniforms.y, 1.0);
    let inv_n = 1.0 / n;

    let q = abs(p) - half_dim + vec2<f32>(r, r);
    let outside = max(q, vec2<f32>(0.0));

    // Parametric p-norm for smooth corner curvature
    let k = pow(pow(outside.x, n) + pow(outside.y, n), inv_n);
    let inside = min(max(q.x, q.y), 0.0);

    (*payload).dist = k + inside - r;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, ViewProps)]
#[prop(name = squircle, order = 0, ctor = from_length, args = Length, exclusive = "shape")]
pub struct Squircle {
    /// The corner radius as written — points, or device pixels.
    ///
    /// Kept as a length for the same reason [`RoundedRect`](super::RoundedRect) keeps one: the
    /// exponent is a number, but the radius is a distance, and a distance that named a device pixel
    /// is only a number of points once the surface is known.
    pub radius: Length,
    /// Curvature exponent ($p$-norm): 4.0 is standard squircle, 2.0 is circular
    pub exponent: f32,
}

impl Squircle {
    pub const DEFAULT_EXPONENT: f32 = 4.0;

    /// Standard squircle with the given radius and default $n = 4.0$ curvature.
    pub fn new(radius: f32) -> Self {
        Self::with_exponent(radius, Self::DEFAULT_EXPONENT)
    }

    /// Squircle with explicit radius and curvature exponent $n$.
    pub fn with_exponent(radius: f32, exponent: f32) -> Self {
        Self {
            radius: radius.into(),
            exponent,
        }
    }

    /// The door `squircle="…"` lowers to: the radius as written, the default curvature.
    pub fn from_length(radius: Length) -> Self {
        Self {
            radius,
            exponent: Self::DEFAULT_EXPONENT,
        }
    }
}

impl Pass for Squircle {
    fn body(&self) -> &'static str {
        SQUIRCLE_WGSL
    }

    fn param_lanes(&self) -> usize {
        4 // vec4<f32>: [radius, exponent, 0.0, 0.0]
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(
            lanes,
            0,
            &[self.radius.resolve().get(), self.exponent, 0.0, 0.0],
        );
    }

    fn resolve_geo(&self, geo: &mut Geo) {
        geo.corners = [self.radius.resolve().get(); 4];
        geo.exponent = self.exponent;
    }
}

impl_shape_group_prop!(Squircle);

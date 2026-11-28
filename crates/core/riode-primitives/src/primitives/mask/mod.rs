// Responsibility: The coverage stages a mask is built from.

use riode::foundation::{Approximation, Geo, Pass};

/// A rounded-box coverage mask: covers inside its node's box, feathering inward.
///
/// The box is the node's own: a mask does not carry a rect, because it cuts the paint it is
/// attached to and nothing else. `radius` and `feather` are logical px, scaled by the frame's
/// density like every other authored length.
pub const MASK_BOX_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = vec2<f32>(geo.width, geo.height) * 0.5;
    // `uv` is the box's own normalized coordinate in every phase, which is what makes one mask
    // stage usable from a surface pass and from a layer composite without a second body.
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    let r = min(uniforms.x * geo.dpr, min(half_dim.x, half_dim.y));
    let q = abs(p) - half_dim + vec2<f32>(r, r);
    let dist = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let feather = uniforms.y * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A rounded box, feathered by `feather` logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskBox {
    pub radius: f32,
    pub feather: f32,
}

impl MaskBox {
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            feather: 0.0,
        }
    }

    /// Feather the edge across `feather` logical px instead of one device pixel.
    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Pass for MaskBox {
    fn wgsl(&self) -> &'static str {
        MASK_BOX_WGSL
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        for (i, lane) in [self.radius, self.feather, 0.0, 0.0].iter().enumerate() {
            buffer[i * 4..(i + 1) * 4].copy_from_slice(&lane.to_ne_bytes());
        }
    }
}

/// An elliptical coverage mask, inscribed in the node's box.
///
/// The distance is the normalised radial field scaled by the box's minor half-extent, so the
/// feather is honest along the minor axis and wider along the major one. Naming that is the point
/// of [`Approximation::AnisotropicEllipse`]: an exact ellipse distance costs a quartic and buys
/// nothing a mask edge can show.
pub const MASK_ELLIPSE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = max(vec2<f32>(geo.width, geo.height) * 0.5, vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    let dist = (length(p / half_dim) - 1.0) * min(half_dim.x, half_dim.y);
    let feather = uniforms.x * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// An ellipse, feathered by `feather` logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskEllipse {
    pub feather: f32,
}

impl MaskEllipse {
    pub fn new() -> Self {
        Self { feather: 0.0 }
    }

    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Default for MaskEllipse {
    fn default() -> Self {
        Self::new()
    }
}

impl Pass for MaskEllipse {
    fn wgsl(&self) -> &'static str {
        MASK_ELLIPSE_WGSL
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        for (i, lane) in [self.feather, 0.0, 0.0, 0.0].iter().enumerate() {
            buffer[i * 4..(i + 1) * 4].copy_from_slice(&lane.to_ne_bytes());
        }
    }

    fn approximations(&self) -> &'static [Approximation] {
        &[Approximation::AnisotropicEllipse]
    }
}

/// A diagonal band across the node's box, measured in logical px.
///
/// Not a shape: a band is what a mask needs to cut a stripe out of another mask, and it is cheaper
/// to say `angle` and `width` than to build a rotated rect and carry its transform into the mask.
pub const MASK_BAND_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let half_dim = max(vec2<f32>(geo.width, geo.height) * 0.5, vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * half_dim * 2.0;
    let dir = vec2<f32>(cos(uniforms.x), sin(uniforms.x));
    // Distance across the band, in device px: the projection onto the band's normal, less half
    // its width.
    let across = dot(p, vec2<f32>(-dir.y, dir.x));
    let dist = abs(across) - uniforms.y * geo.dpr * 0.5;
    let feather = uniforms.z * geo.dpr;
    let width = select(sdf_footprint(dist), max(feather, 1e-5), feather > 0.0);
    let cov = sdf_coverage_at(dist, width);
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A band `width` logical px wide at `angle` radians, feathered by `feather`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskBand {
    pub angle: f32,
    pub width: f32,
    pub feather: f32,
}

impl MaskBand {
    pub fn new(angle: f32, width: f32) -> Self {
        Self {
            angle,
            width,
            feather: 0.0,
        }
    }

    pub fn feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }
}

impl Pass for MaskBand {
    fn wgsl(&self) -> &'static str {
        MASK_BAND_WGSL
    }

    fn uniform_size(&self) -> usize {
        16
    }

    fn write_uniforms(&self, _geo: &Geo, buffer: &mut [u8]) {
        for (i, lane) in [self.angle, self.width, self.feather, 0.0].iter().enumerate() {
            buffer[i * 4..(i + 1) * 4].copy_from_slice(&lane.to_ne_bytes());
        }
    }
}

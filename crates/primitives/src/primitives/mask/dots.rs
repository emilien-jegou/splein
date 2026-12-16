// Responsibility: Dot coverage — a lattice of discs, from a pitch, a radius and a phase.

use super::imports::write_lanes;
use riode_core::foundation::{Geo, Pass};

/// The lattice's coverage, as the distance to the nearest disc, minus its radius.
///
/// A square lattice is separable, so the nearest centre is one rounding per axis: rounding `x` and
/// `y` independently lands on the closest lattice point, and the distance to it is the exact distance
/// to the union of discs — `min` over centres commutes with `- radius`, which is why a lattice of
/// discs needs no loop and no texture.
///
/// Everything here is a screen distance in logical px, scaled by the frame's density like every other
/// authored length. That is the point of the stage: a dot grid whose pitch followed its box would
/// scatter as the box grew, and the pitch a camera drives is a number of pixels, not a fraction of
/// anything. The phase is where the lattice's origin sits relative to the box's centre, so a caller
/// that projects a world point hands the projection over as it stands.
pub const MASK_DOTS_WGSL: &str = r#"// pass-uniforms: DotsUniforms
struct DotsUniforms {
    // Pitch, radius, then the lattice's phase: all logical px.
    shape: vec4<f32>,
}

fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: DotsUniforms) {
    // Centred axes, like every other mask stage: one body works in a surface pass and in a layer
    // composite without a second spelling of the box.
    let size = max(vec2<f32>(geo.content_width, geo.content_height), vec2<f32>(1.0));
    let p = ((*payload).uv - vec2<f32>(0.5)) * size;
    let pitch = max(uniforms.shape.x * geo.dpr, 1.0);
    let radius = max(uniforms.shape.y * geo.dpr, 0.0);
    let phase = p - vec2<f32>(uniforms.shape.z, uniforms.shape.w) * geo.dpr;
    // The nearest lattice point, then the disc around it. Exact, not sampled: the union's distance
    // is the nearest centre's distance less the radius, so the ramp below is the only softness.
    let nearest = round(phase / pitch) * pitch;
    let dist = length(phase - nearest) - radius;
    let cov = sdf_coverage_at(dist, sdf_footprint(dist));
    (*payload).color = vec4<f32>(cov, cov, cov, cov);
}
"#;

/// A lattice of discs: `pitch` logical px apart, each `radius` logical px across.
///
/// The lattice's origin is the box's centre until [`MaskDots::offset`] moves it. A dot grid is the
/// case this exists for: the pitch is the camera's step in screen px and the phase is a projected
/// world point, so a pan changes two uniforms instead of a thousand subpaths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskDots {
    /// Spacing between dots, logical px.
    pitch: f32,
    /// Each dot's radius, logical px.
    radius: f32,
    /// Where the lattice's origin sits, logical px from the box's centre.
    offset: (f32, f32),
}

impl MaskDots {
    /// A lattice `pitch` logical px apart whose dots have `radius` logical px.
    pub fn new(pitch: f32, radius: f32) -> Self {
        assert!(
            pitch.is_finite() && pitch > 0.0,
            "a dot grid's pitch is a positive length and this one is {pitch}"
        );
        assert!(
            radius.is_finite() && radius >= 0.0,
            "a dot grid's radius is a length and this one is {radius}"
        );
        Self {
            pitch,
            radius,
            offset: (0.0, 0.0),
        }
    }

    /// Move the lattice so its origin sits `x`, `y` logical px from the box's centre.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = (x, y);
        self
    }
}

impl Pass for MaskDots {
    fn body(&self) -> &'static str {
        MASK_DOTS_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        write_lanes(
            lanes,
            0,
            &[self.pitch, self.radius, self.offset.0, self.offset.1],
        );
    }
}

#[cfg(test)]
#[path = "dots_tests.rs"]
mod tests;

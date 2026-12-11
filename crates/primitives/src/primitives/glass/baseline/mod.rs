// Responsibility: The baseline glass backend: uniforms and shader wiring for the
// Flutter `figma_glass` 0.1.3 port.

mod imports {
    pub(super) use crate::foundation::uniform::write_lanes;
}

use imports::write_lanes;
use riode_core::foundation::Geo;

use super::Glass;

pub const WGSL: &str = include_str!("figma_glass.wgsl");

/// `controls_a`, `controls_b`, `radii`, `gauge`, in lanes.
pub const PARAM_LANES: usize = 16;

/// `splay`'s top of range, as a fraction of the distance along the edge from its
/// own midpoint. Shared with the host so that the backdrop the stage samples and
/// the displacement it writes agree on how far a splay can reach.
pub const SPLAY_SPAN: f32 = 0.2;

pub fn write(glass: &Glass, geo: &Geo, lanes: &mut [f32]) {
    let values = [
        glass.light_angle,
        glass.light_intensity.clamp(0.0, 1.0),
        glass.refraction.clamp(0.0, 100.0) / 100.0,
        glass.band(geo),
        glass.dispersion.clamp(0.0, 100.0) / 100.0,
        glass.frost.clamp(0.0, 100.0),
        glass.splay.clamp(0.0, 100.0) / 100.0,
        geo.exponent,
        geo.corners[0],
        geo.corners[1],
        geo.corners[2],
        geo.corners[3],
        // The peak displacement `refraction` asks for, logical px: the stage's own
        // `depth * refraction * 0.6` was a third of it. Then `splay`'s span.
        glass.peak_displacement(geo),
        SPLAY_SPAN,
        0.0,
        0.0,
    ];
    write_lanes(lanes, 0, &values);
}

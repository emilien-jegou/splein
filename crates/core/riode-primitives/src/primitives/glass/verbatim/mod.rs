// Responsibility: The verbatim glass backend: one exponential-decay lens, its own
// superellipse field and normal, and nothing else.

use riode::foundation::Geo;

use super::Glass;

pub const WGSL: &str = include_str!("verbatim_glass.wgsl");

/// `optics`, `edge`.
pub const UNIFORM_SIZE: usize = 32;

// The reference's constants, verbatim (`shaders/glass/refract.wgsl` and its
// caller). Lengths are the reference's device px; the shader treats them as
// logical and scales by the scale factor so the profile survives it.
const DECAY: f32 = 6.8073;
/// The lens' displacement rate: `|LENS_STRENGTH| * band` just inside the outline.
/// Read by `Glass::peak_displacement`, which is defined in this reference's terms.
pub(super) const LENS_STRENGTH: f32 = -2.49;
/// The outward pull on the outline itself, which survives at zero depth.
pub(super) const LENS_EDGE: f32 = 10.0;
const LENS_EDGE_DECAY: f32 = 0.6;
/// The radius the *normal* is evaluated at, as a multiple of the shape's own
/// (`normal_radius_scale`): a wider field turns the normal smoothly through the
/// corner instead of kinking where the arc meets the straight run.
const NORMAL_RADIUS_SCALE: f32 = 1.55;

pub fn write(glass: &Glass, geo: &Geo, buffer: &mut [u8]) {
    // The reference models one corner radius; take the tightest, so an
    // asymmetric panel is bounded by its sharpest corner rather than a mean.
    let radius = geo.corners.iter().copied().fold(f32::INFINITY, f32::min);
    let vec4s = [
        [
            glass.band(geo),
            DECAY,
            LENS_STRENGTH,
            glass.refraction.clamp(0.0, 100.0) / 100.0,
        ],
        [LENS_EDGE, LENS_EDGE_DECAY, radius, NORMAL_RADIUS_SCALE],
    ];
    for (slot, values) in vec4s.iter().enumerate() {
        for (axis, value) in values.iter().enumerate() {
            let at = (slot * 4 + axis) * 4;
            buffer[at..at + 4].copy_from_slice(&value.to_ne_bytes());
        }
    }
}

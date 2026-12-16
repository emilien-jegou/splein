// Responsibility: Dot coverage's tests — the lane packing the shader reads back, and its arity.

use super::MaskDots;
use riode_core::foundation::{Geo, Pass};

/// The pitch, the radius and the phase land in the lanes the body names.
///
/// The body reads `shape.x` as the pitch, `shape.y` as the radius and `shape.zw` as the phase, while
/// the host writes them from a different expression of the same block. A swap is silent in the type
/// system: it shows as a lattice at the dot's radius that no longer pans with the camera.
#[test]
fn the_pitch_the_radius_and_the_phase_land_in_their_lanes() {
    let dots = MaskDots::new(26.0, 1.1).offset(-13.0, 7.5);
    let mut lanes = vec![f32::NAN; dots.param_lanes()];
    dots.params(&Geo::default(), &mut lanes);

    assert_eq!(lanes, vec![26.0, 1.1, -13.0, 7.5]);
    assert_eq!(dots.body(), super::MASK_DOTS_WGSL);
    assert!(dots.body().contains("// pass-uniforms: DotsUniforms"));
    // One lane is one `vec4`, which is what the composer hands a stage per argument.
    assert_eq!(dots.param_lanes() * 4, 16);
}

/// A lattice with no phase starts at the box's centre, which is where the body's `round` expects it.
#[test]
fn a_lattice_without_an_offset_is_centred() {
    let dots = MaskDots::new(8.0, 1.0);
    let mut lanes = [0.0f32; 4];
    dots.params(&Geo::default(), &mut lanes);
    assert_eq!(&lanes[2..4], &[0.0, 0.0], "no offset is the box's centre");
    assert!(dots.body().contains("round(phase / pitch) * pitch"));
}

/// A pitch of zero would put every dot on top of the next and divide by zero in the body.
#[test]
#[should_panic(expected = "pitch is a positive length")]
fn a_zero_pitch_is_refused() {
    let _ = MaskDots::new(0.0, 1.0);
}

/// A negative radius is not a dot, and the body's `max` would silently hide it.
#[test]
#[should_panic(expected = "radius is a length")]
fn a_negative_radius_is_refused() {
    let _ = MaskDots::new(8.0, -1.0);
}

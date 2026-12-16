// Responsibility: Inset coverage's tests — the four edges, the radius lane, and the struct's size.

use super::MaskInset;
use riode_core::foundation::{Geo, Pass};

/// The edges and the radius are written where the body reads them.
///
/// The body takes the inset as `top/right/bottom/left` and the radius in the lane after, so a radius
/// written into an edge's lane is a box with a corner where the author asked for a curve — a shape
/// that is *nearly* right, which is the kind of bug only a byte check catches.
#[test]
fn the_edges_and_the_radius_land_in_their_lanes() {
    let body = MaskInset::new([0.0, 0.0, 18.0, 0.0]).radius(15.0);
    let mut lanes = [0.0f32; 8];
    body.params(&Geo::default(), &mut lanes);

    assert_eq!(&lanes[0..4], &[0.0, 0.0, 18.0, 0.0], "top / right / bottom / left");
    assert_eq!(&lanes[4..8], &[15.0, 0.0, 0.0, 0.0], "the radius, then spares");
    assert_eq!(body.param_lanes(), 8);
    assert_eq!(body.param_lanes() * 4, 2 * 16, "two lanes of a uniform block");
    assert!(body.body().contains("// pass-uniforms: InsetUniforms"));
}

/// An inset with no radius is a rectangle: the body's own `r = 0` case, and the tail a bubble hangs
/// from is exactly that.
#[test]
fn no_radius_is_a_rectangle() {
    let square = MaskInset::new([50.0, 50.0, 0.0, 0.0]);
    let mut lanes = [0.0f32; 8];
    square.params(&Geo::default(), &mut lanes);
    assert_eq!(lanes[4], 0.0);
}

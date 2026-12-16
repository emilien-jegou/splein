// Responsibility: Stroke coverage's tests — the lane packing the shader reads back, and its arity.

use super::MaskStroke;
use riode_core::foundation::{Geo, Pass};
use riode_primitives_grammar::mask::MAX_POINTS;

/// A stroke's points land where the shader looks for them, and its width rides the count's lane.
///
/// The body reads point `i` from `points[i / 2][(i % 2) * 2]` — flat lane `2i` — while the host
/// writes it from a different expression of the same packing. A disagreement is silent in the type
/// system and shows as a pen drawn along a path nobody wrote.
#[test]
fn a_point_and_the_width_land_in_the_lanes_the_shader_reads() {
    let line = MaskStroke::new(1.5, [(0.0, 100.0), (100.0, 0.0)]);
    let mut lanes = vec![f32::NAN; line.param_lanes()];
    line.params(&Geo::default(), &mut lanes);

    assert_eq!(&lanes[0..4], &[0.0, 100.0, 100.0, 0.0], "two points, one lane");
    assert_eq!(
        lanes[MAX_POINTS * 2], 2.0,
        "the count rides its own lane"
    );
    assert_eq!(
        lanes[MAX_POINTS * 2 + 1],
        1.5,
        "and so does the width, right after it"
    );
    assert_eq!(lanes.len(), MAX_POINTS * 2 + 4);
    assert!(line.body().contains("array<vec4<f32>, 12>"));
    assert!(line.body().contains("// pass-uniforms: StrokeUniforms"));
}

/// One point is a cap, which the body draws without a segment to measure.
#[test]
fn a_single_point_is_a_dot() {
    let dot = MaskStroke::new(4.0, [(50.0, 50.0)]);
    assert_eq!(dot.param_lanes(), MAX_POINTS * 2 + 4);
    assert!(dot.body().contains("count == 1"));
}

/// An empty path is not a pen.
#[test]
#[should_panic(expected = "1 to 24 points")]
fn no_points_are_refused() {
    let _ = MaskStroke::new(1.0, []);
}

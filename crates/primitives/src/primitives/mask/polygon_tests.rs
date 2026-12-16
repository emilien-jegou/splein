// Responsibility: Polygon coverage's tests — the lane packing the shader reads back, and the arity.

use super::{MaskPolygon, MAX_POINTS};
use riode_core::foundation::{Geo, Pass};

/// A corner lands where the shader looks for it.
///
/// The shader reads corner `i` from `corners[i / 2][(i % 2) * 2]`, which is flat lane `2i`; the
/// host writes it through `params`, whose offsets are a different expression of the same packing. A
/// mismatch is silent in the type system and shows as a shape that is subtly not the one authored,
/// so the two are checked against the bytes rather than against each other.
#[test]
fn a_corner_lands_in_the_lane_the_shader_reads() {
    let star = MaskPolygon::new([
        (50.0, 0.0),
        (64.0, 35.0),
        (100.0, 38.0),
        (72.0, 62.0),
        (80.0, 100.0),
        (50.0, 78.0),
        (20.0, 100.0),
        (28.0, 62.0),
        (0.0, 38.0),
        (36.0, 35.0),
    ]);
    let mut lanes = vec![f32::NAN; star.param_lanes()];
    star.params(&Geo::default(), &mut lanes);

    // Every corner in order, then the count in its own lane and nothing else.
    let written = &lanes[..20];
    assert_eq!(
        &lanes[0..4],
        &[50.0, 0.0, 64.0, 35.0],
        "the first two corners share one lane"
    );
    assert_eq!(&lanes[18..20], &[36.0, 35.0], "the last corner");
    assert_eq!(
        written.iter().filter(|value| value.is_nan()).count(),
        0,
        "every corner's lane was written"
    );
    assert_eq!(lanes[MAX_POINTS * 2], 10.0, "the count rides its own lane");
    assert_eq!(
        lanes.len(),
        MAX_POINTS * 2 + 4,
        "the block is the corners' lanes plus the count's"
    );
}

/// The stage declares exactly the lanes its uniform struct takes up.
///
/// The composer derives the uniform block from `param_lanes`, so a stage that reports fewer lanes
/// than its struct declares reads whatever the next pass wrote — thirteen lanes is twelve of corners
/// (two per lane) and one for the count.
#[test]
fn the_stage_asks_for_the_lanes_its_struct_holds() {
    let triangle = MaskPolygon::new([(50.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
    assert_eq!(triangle.param_lanes(), 52);
    assert_eq!(triangle.param_lanes() * 4, 13 * 16);
    assert!(triangle.body().contains("c11: vec4<f32>"));
    assert!(triangle.body().contains("// pass-uniforms: PolygonUniforms"));
}

/// Fewer than three corners is not an area, and the grammar refuses it before a view is built.
#[test]
#[should_panic(expected = "3 to 24 corners")]
fn two_corners_are_refused() {
    let _ = MaskPolygon::new([(0.0, 0.0), (100.0, 100.0)]);
}

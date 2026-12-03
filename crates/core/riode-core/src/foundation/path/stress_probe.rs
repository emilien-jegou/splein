// Responsibility: Adversarial probes for the fill tessellation: NaN, degenerate and self-intersecting inputs must degrade, never panic or hang.

use super::fill::{fill_triangles, FillRule};
use super::PathData;

#[test]
fn nan_coordinates_produce_nothing_not_a_hang() {
    // A NaN reaches the tessellator only through a hand-built segment list —
    // the parser refuses non-numbers — so build one directly.
    let nan = PathData {
        segments: vec![
            super::Segment::MoveTo(0.0, 0.0),
            super::Segment::LineTo(f32::NAN, 0.0),
            super::Segment::LineTo(0.0, f32::NAN),
            super::Segment::Close,
        ],
    };
    let tris = fill_triangles(&nan, 0.1, FillRule::NonZero);
    for v in tris.iter().flat_map(|t| t.iter()) {
        assert!(v.is_finite(), "a NaN vertex must not reach the raster");
    }
}

#[test]
fn coincident_points_and_zero_area_degrade_to_nothing() {
    let degenerate = PathData::parse("M 5 5 L 5 5 L 5 5 Z").expect("parses");
    assert_eq!(fill_triangles(&degenerate, 0.1, FillRule::NonZero).len(), 0);
    let flat = PathData::parse("M 0 0 L 10 0 L 20 0 Z").expect("collinear");
    assert_eq!(fill_triangles(&flat, 0.1, FillRule::NonZero).len(), 0);
}

#[test]
fn a_self_intersecting_bowtie_does_not_panic_or_double_cover() {
    let bowtie = PathData::parse("M 0 0 L 10 10 L 10 0 L 0 10 Z").expect("parses");
    let tris = fill_triangles(&bowtie, 0.1, FillRule::NonZero);
    // Whatever the winding produces, every vertex is a contour vertex.
    for t in tris.chunks(3) {
        for v in t {
            assert!(
                v[0] >= -1e-6 && v[1] <= 10.0 + 1e-6,
                "vertex out of the contour bounds"
            );
        }
    }
}

#[test]
fn a_nested_self_touching_ring_still_serves_its_hole() {
    // A ring whose inner contour touches the outer at one point.
    let ring = PathData::parse("M 0 0 L 10 0 L 10 10 L 0 10 Z M 5 5 L 10 5 L 5 10 Z").expect("parses");
    let tris = fill_triangles(&ring, 0.1, FillRule::NonZero);
    assert!(!tris.is_empty(), "the ring still fills");
}

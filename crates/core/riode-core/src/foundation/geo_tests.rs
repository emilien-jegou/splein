// Responsibility: Proof that `Geo::contains_point` answers the silhouette the shaders draw — the
// rectangle, rounded corners, the half-side cap and the superellipse exponent.

use super::Geo;
use crate::foundation::geometry::Point;

/// The degenerate case every caller assumes: an empty box contains nothing, not everything.
#[test]
fn an_empty_box_contains_no_point() {
    let geo = Geo::new([0.0, 40.0], [8.0; 4], 0.0);
    assert!(!geo.contains_point(Point::ZERO));
}

/// A box with no radius is the plain rectangle hit testing has always done — including the corner a
/// rounded box would cut off.
#[test]
fn a_flat_box_is_its_whole_rectangle() {
    let geo = Geo::new([100.0, 100.0], [0.0; 4], 0.0);
    assert!(
        geo.contains_point(Point::new(0.5, 0.5)),
        "the corner is painted"
    );
    assert!(geo.contains_point(Point::new(50.0, 50.0)));
    assert!(
        !geo.contains_point(Point::new(100.5, 50.0)),
        "outside is outside"
    );
}

/// A rounded box is hit only where it is drawn. This is the change the painter already made: the
/// corner pixels of a card belong to whatever the corner reveals.
#[test]
fn a_rounded_corner_is_not_hit() {
    let geo = Geo::new([100.0, 100.0], [24.0; 4], 0.0);
    assert!(
        !geo.contains_point(Point::new(2.0, 2.0)),
        "the cut corner is not painted, so it is not clickable"
    );
    assert!(
        geo.contains_point(Point::new(24.0, 24.0)),
        "the arc's own centre is well inside"
    );
    assert!(geo.contains_point(Point::new(50.0, 50.0)));
}

/// A radius larger than half the shorter side is drawn as a capsule, so the hit region caps it the
/// same way: a declared 100 on a 40-tall box still admits the middle of its leading edge.
#[test]
fn an_oversized_radius_becomes_the_capsule_that_is_painted() {
    let geo = Geo::new([100.0, 40.0], [100.0; 4], 0.0);
    assert!(
        geo.contains_point(Point::new(2.0, 20.0)),
        "the capsule's leading edge is painted at its mid-height"
    );
    assert!(
        !geo.contains_point(Point::new(2.0, 2.0)),
        "but its top-left corner is not"
    );
}

/// The exponent is not decoration: the same radius with `n = 4` reaches into a corner that a circle
/// cuts away. A hit test that ignored it would disagree with the paint at every squircle.
#[test]
fn the_superellipse_exponent_reaches_further_into_a_corner_than_a_circle() {
    let circle = Geo::new([100.0, 100.0], [24.0; 4], 2.0);
    let squircle = Geo::new([100.0, 100.0], [24.0; 4], 4.0);
    let near_corner = Point::new(6.0, 6.0);
    assert!(
        !circle.contains_point(near_corner),
        "a circle cuts this away"
    );
    assert!(
        squircle.contains_point(near_corner),
        "the same radius with n = 4 fills it"
    );
}

/// Four different corners mean four different decisions, and the quadrant picks which one — the same
/// rule the shader applies. A box rounded only at its top-left is square at the other three.
#[test]
fn a_per_corner_radius_picks_the_quadrant() {
    let geo = Geo::new([100.0, 100.0], [40.0, 0.0, 0.0, 0.0], 0.0);
    assert!(!geo.contains_point(Point::new(1.0, 1.0)), "top-left is cut");
    assert!(
        geo.contains_point(Point::new(99.0, 1.0)),
        "top-right states no radius, so it is painted to the edge"
    );
    assert!(geo.contains_point(Point::new(99.0, 99.0)));
    assert!(geo.contains_point(Point::new(1.0, 99.0)));
}

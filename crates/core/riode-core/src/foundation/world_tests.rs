// Responsibility: Pins world-rect arithmetic — the four operations a window and an extent depend on.

use super::world::{WorldPoint, WorldRect};

fn rect(x: f64, y: f64, width: f64, height: f64) -> WorldRect {
    WorldRect::new(x, y, width, height)
}

#[test]
fn a_collapsed_rect_still_meets_a_rect_it_touches() {
    // The same rule `ResolvedRect` uses, so a window test and a paint test cannot disagree about a
    // zero-sized item sitting on the viewport's edge.
    let empty = rect(10.0, 10.0, 0.0, 0.0);
    assert!(empty.intersects(&rect(0.0, 0.0, 20.0, 20.0)));
    assert!(empty.is_empty());
    assert!(empty.contains(WorldPoint::new(10.0, 10.0)));
}

#[test]
fn a_rect_that_misses_does_not_meet() {
    let a = rect(0.0, 0.0, 10.0, 10.0);
    assert!(!a.intersects(&rect(20.0, 20.0, 5.0, 5.0)));
    assert!(a.intersection(&rect(20.0, 20.0, 5.0, 5.0)).is_empty());
}

#[test]
fn the_union_is_the_extent_a_fit_reads() {
    let a = rect(100.0, 200.0, 400.0, 300.0);
    let b = rect(-500.0, 50.0, 100.0, 100.0);
    let union = a.union(&b);

    assert_eq!(union.x, -500.0);
    assert_eq!(union.y, 50.0);
    assert_eq!(union.right(), 500.0);
    assert_eq!(union.bottom(), 500.0);
    // The union's top edge is `b`'s, not `a`'s: a point at y = 0 is outside both and must stay out.
    assert!(union.contains(WorldPoint::new(0.0, 300.0)));
    assert!(union.contains(WorldPoint::new(-450.0, 100.0)));
    assert!(!union.contains(WorldPoint::new(0.0, 0.0)));
}

#[test]
fn an_overscan_grows_every_side_and_a_negative_one_shrinks() {
    let grown = rect(0.0, 0.0, 100.0, 100.0).outset(256.0);
    assert_eq!((grown.x, grown.y), (-256.0, -256.0));
    assert_eq!((grown.width, grown.height), (612.0, 612.0));

    let shrunk = grown.outset(-256.0);
    assert_eq!((shrunk.x, shrunk.y, shrunk.width, shrunk.height), (0.0, 0.0, 100.0, 100.0));
}

#[test]
fn a_translate_moves_the_corner_and_keeps_the_extent() {
    let moved = rect(10.0, 20.0, 30.0, 40.0).translate(WorldPoint::new(-5.0, 7.0));
    assert_eq!((moved.x, moved.y), (5.0, 27.0));
    assert_eq!((moved.width, moved.height), (30.0, 40.0));
    assert_eq!(moved.center(), WorldPoint::new(20.0, 47.0));
}

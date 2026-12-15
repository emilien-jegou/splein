// Responsibility: The nine anchor words and the inset ladder, proven to be one algorithm.

//! The collapse this pins: `anchor` is not a second placement path. It answers an axis the
//! coordinates leave empty, with a *single coordinate* — the edge it positions — and one ladder
//! decides what any set of coordinates means. So the nine words have to keep landing exactly where
//! they landed before, which is what the first test asks, using `Anchor::offset_in` as the independent
//! answer (`offset_in` is the client-side helper, written from the four-rows-by-three-columns grid and
//! not from the ladder).
//!
//! The rest is the precedence: a stated coordinate wins its axis, and the anchor keeps the other.

use super::*;

const PARENT: [f32; 2] = [100.0, 100.0];
const BOX: [f32; 2] = [30.0, 40.0];

/// The leading edge `anchor` alone puts a `BOX` inside a `PARENT`, margins included.
fn anchored(anchor: Anchor, margins: (f32, f32, f32, f32)) -> (f32, f32) {
    let (left, right, top, bottom) = margins;
    let anchors = Anchors::default();
    let (x, _) = anchors.across(anchor, AxisMetrics::new(PARENT[0], BOX[0], (left, right)));
    let (y, _) = anchors.down(anchor, AxisMetrics::new(PARENT[1], BOX[1], (top, bottom)));
    (x, y)
}

#[test]
fn every_anchor_word_agrees_with_the_client_side_helper() {
    // A box smaller than its parent needs no clamp, so the two must agree to the pixel: a
    // disagreement means one of them reads the grid differently from the other.
    for anchor in [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Center,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ] {
        let expected = anchor.offset_in(PARENT, BOX);
        assert_eq!(
            anchored(anchor, (0.0, 0.0, 0.0, 0.0)),
            expected,
            "{anchor:?} lands where the helper says"
        );
    }
}

#[test]
fn a_stated_coordinate_wins_its_axis_and_the_anchor_keeps_the_other() {
    // The precedence that removes the need for a conflict rule: `bottom-right` across, ten from the
    // top down.
    let anchors = Anchors {
        top: Some(10.0),
        ..Anchors::default()
    };
    let (x, width) = anchors.across(
        Anchor::BottomRight,
        AxisMetrics::new(PARENT[0], BOX[0], (0.0, 0.0)),
    );
    let (y, height) = anchors.down(
        Anchor::BottomRight,
        AxisMetrics::new(PARENT[1], BOX[1], (0.0, 0.0)),
    );
    assert_eq!((x, width), (70.0, 30.0), "the anchor still answers across");
    assert_eq!((y, height), (10.0, 40.0), "the stated `top` answers down");
}

#[test]
fn two_coordinates_derive_the_extent_between_them() {
    // A coordinate is a statement in the parent's frame, so the two edges' distance is the extent and
    // the anchor has nothing left to say on that axis.
    let anchors = Anchors {
        left: Some(10.0),
        right: Some(90.0),
        ..Anchors::default()
    };
    assert_eq!(
        anchors.across(
            Anchor::Center,
            AxisMetrics::new(PARENT[0], BOX[0], (0.0, 0.0))
        ),
        (10.0, 80.0)
    );
}

#[test]
fn a_box_too_big_for_its_parent_keeps_its_leading_edge() {
    // The clamp the collapse had to keep: centred or trailing, a box that cannot fit starts at the
    // start margin rather than half off both sides. 120 wide in 100.
    let oversized = [120.0, 40.0];
    let centred = Anchors::default().across(
        Anchor::Center,
        AxisMetrics::new(PARENT[0], oversized[0], (0.0, 0.0)),
    );
    let trailing = Anchors::default().across(
        Anchor::BottomRight,
        AxisMetrics::new(PARENT[0], oversized[0], (0.0, 0.0)),
    );
    assert_eq!(
        centred.0, 0.0,
        "a centred box wider than its parent starts at 0"
    );
    assert_eq!(trailing.0, 0.0, "a trailing one does the same");

    // With a leading margin, that margin is the answer — the box does not cross it.
    let margined = Anchors::default().across(
        Anchor::Center,
        AxisMetrics::new(PARENT[0], oversized[0], (10.0, 0.0)),
    );
    assert_eq!(margined.0, 10.0);
}

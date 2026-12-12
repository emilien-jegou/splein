// Responsibility: Proof that only a viewport loses its content floor — cropping keeps it.

//! The last of the four overflow facts, and the only one that was still leaking into allocation.
//!
//! `clip` crops paint. It used to answer `min-content` with the box's own padding on a clipped axis,
//! so writing `clip` to stop a shadow spilling out of a box *also* allowed the box to be crushed to
//! nothing, with no word in the view saying that had happened.
//!
//! The exception is a **viewport**, and it is an exception to the reason rather than to the rule:
//! scrolled content stays reachable, so a viewport is allowed to be smaller than what it holds. That
//! is CSS's automatic minimum size for a scroll container, and the split is what keeps every scroller
//! in the tree working while a cropped box stops resizing.

use super::*;
use crate::foundation::ClipAxes;

/// A style that crops both axes, and the same one on a viewport.
fn cropping(scrollable: bool) -> NodeStyle {
    NodeStyle {
        clip: ClipAxes { x: true, y: true },
        scrollable,
        ..NodeStyle::default()
    }
}

/// The rule: a crop is a paint decision, so the floor stays.
#[test]
fn a_cropped_box_keeps_its_content_floor() {
    let style = cropping(false);
    for axis in [Direction::Horizontal, Direction::Vertical] {
        assert!(
            !floor_is_reachable(&style, axis),
            "a cropped box still has a floor on {axis:?}: the content is cropped, not resized"
        );
    }
}

/// The exception: a viewport's content is reachable by scrolling, so it may be smaller than it.
#[test]
fn only_a_viewport_may_be_smaller_than_its_content() {
    let style = cropping(true);
    for axis in [Direction::Horizontal, Direction::Vertical] {
        assert!(
            floor_is_reachable(&style, axis),
            "a viewport has no floor on {axis:?}"
        );
    }
}

/// The axis matters, and so does the scroll: a box that scrolls one way and is not clipped the other
/// keeps the floor on the axis it does not cut, and a box that states neither keeps both.
#[test]
fn the_answer_is_per_axis_and_needs_both_halves() {
    let one_axis = NodeStyle {
        clip: ClipAxes { x: true, y: false },
        scrollable: true,
        ..NodeStyle::default()
    };
    assert!(floor_is_reachable(&one_axis, Direction::Horizontal));
    assert!(
        !floor_is_reachable(&one_axis, Direction::Vertical),
        "an axis the box does not cut keeps its floor"
    );
    assert!(
        !floor_is_reachable(&cropping(false), Direction::Horizontal),
        "a scroll marker without a clip has nothing to cut"
    );
}

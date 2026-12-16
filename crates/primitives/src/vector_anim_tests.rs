// Responsibility: The <vec> animation wiring: what reveal, morph, and motion store.

use crate::vector as vec;
use crate::vec::{VectorElement, VectorConfig};
use riode_core::dsl::PrimitiveBuilder as _;
use riode_core::foundation::Color;
use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;

fn element() -> VectorElement {
    vec::build().d("M 0 0 L 100 0").stroke((2.0, Color::BLACK))
}

#[test]
fn a_reveal_cut_the_stroke_to_progress_of_length() {
    let full = element().reveal(1.0);
    let stroke = full.stroke.expect("a stroke exists");
    assert_eq!(stroke.pattern(), &[100.0, 100.0], "progress 1: the whole outline on");

    let half = element().reveal(0.5);
    assert_eq!(
        half.stroke.expect("a stroke").pattern(),
        &[50.0, 100.0],
        "halfway: 50 units painted, the rest skipped"
    );

    let none = element().reveal(0.0);
    assert_eq!(none.stroke.expect("a stroke").pattern()[0], 0.0, "progress 0: nothing painted");
}

#[test]
fn a_reveal_without_a_path_or_stroke_degrades_to_a_no_op() {
    let bare = vec::build().reveal(0.5);
    assert!(bare.stroke.is_none());
    assert!(bare.path.is_none());
    let stroked = vec::build().stroke((2.0, Color::BLACK)).reveal(0.5);
    assert!(stroked.path.is_none());
}

#[test]
fn a_morph_evaluates_to_the_interpolated_path() {
    let from = riode_core::foundation::path::PathData::parse("M 0 0 L 10 0").expect("from");
    let to = riode_core::foundation::path::PathData::parse("M 20 20 L 30 20").expect("to");
    let element = vec::build().morph(from, to, 0.5);
    let path = element.path.expect("a morphed path");
    let mid = riode_core::foundation::path::PathData::parse("M 10 10 L 20 10").expect("mid");
    assert_eq!(*path, mid);
}

#[test]
fn a_motion_positions_the_element_on_the_track() {
    use riode_core::foundation::path::PathData;
    let track = std::sync::Arc::new(PathData::parse("M 0 0 L 40 0").expect("track"));
    let element = vec::build().motion(&track, 0.25);
    assert_eq!(element.props.x, Some(10.0));
    assert_eq!(element.props.y, Some(0.0));
}

#[test]
fn a_signal_progress_evaluates_at_build_time() {
    // The reactive contract: the setter evaluates the binding in the view's
    // tracked scope, so a signal re-runs the view as it moves. Here: the
    // same read against a bare runtime yields the current value.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let progress = Signal::new(Rc::clone(&runtime), 0.25);
    let revealed = element().reveal(progress);
    assert_eq!(revealed.stroke.expect("stroke").pattern()[0], 25.0);
    progress.set(0.75);
    let revealed = element().reveal(progress);
    assert_eq!(revealed.stroke.expect("stroke").pattern()[0], 75.0);
}

#[test]
fn the_config_round_trips_through_the_shape() {
    // A revealed element paints a DrawPath carrying the dashed stroke.
    let revealed = element().reveal(0.5);
    let config = VectorConfig {
        path: revealed.path.clone().expect("path"),
        fill: Some(revealed.fill),
        stroke: revealed.stroke,
    };
    assert_eq!(config.stroke.expect("stroke").pattern(), &[50.0, 100.0]);
}

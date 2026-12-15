// Single responsibility: The reveal arithmetic and the handle's own intent-vs-state contract.

use super::super::motion::ScrollMotion;
use super::*;
use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;

/// A handle at offset 0 with `max` 400, on a runtime the caller keeps alive — a `Signal` is a copy
/// handle and does not hold its engine.
fn channel(runtime: &Rc<RefCell<ReactiveRuntime>>, direction: Direction) -> ScrollAxisChannel {
    ScrollAxisChannel {
        direction,
        offset: Signal::new(Rc::clone(runtime), 0.0),
        max: Signal::new(Rc::clone(runtime), 400.0),
        velocity: Signal::new(Rc::clone(runtime), 0.0),
        motion: Rc::new(RefCell::new(ScrollMotion::new(0.0))),
    }
}

/// A vertical viewport at offset 0 with `max` 400: both channels exist, the leading one is `y`.
fn setup(runtime: &Rc<RefCell<ReactiveRuntime>>) -> ScrollHandle {
    ScrollHandle {
        x: channel(runtime, Direction::Horizontal),
        y: channel(runtime, Direction::Vertical),
        axes: Rc::new(Cell::new(ScrollAxes::Y)),
        viewport: Rc::new(RefCell::new(None)),
        reported_shared: Rc::new(Cell::new(false)),
    }
}

const VIEW: ResolvedRect = ResolvedRect {
    x: 0.0,
    y: 100.0,
    width: 400.0,
    height: 400.0,
};

fn row(y: f32, height: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(y)
        .width(400.0)
        .height(height)
        .build()
}

/// A handle that was never mounted has no viewport, so a reveal cannot measure and must not move
/// anything. The controller relies on this: it retries next frame instead of scrolling against a guess.
#[test]
fn reveal_without_a_published_viewport_is_a_no_op() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = setup(&runtime);
    assert!(!handle.reveal(row(900.0, 20.0), 8.0, true));
    assert_eq!(handle.offset().get(), 0.0);
    assert!(!handle.is_animating());
}

/// A stop below the fold pushes the offset by exactly the overshoot past the trailing margin.
#[test]
fn a_stop_below_the_band_scrolls_down_by_its_overshoot() {
    // Band is 108..492 in window space. A 20px row at y=600 overshoots by 128.
    let goal = reveal_goal(row(600.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0);
    assert_eq!(goal, Some(128.0));
}

/// Above the fold is the mirror: the row's top becomes the leading margin.
#[test]
fn a_stop_above_the_band_scrolls_up_to_the_leading_margin() {
    // Row top at y=60 is 48 above the leading margin at 108.
    let goal = reveal_goal(
        row(60.0, 20.0),
        VIEW,
        Direction::Vertical,
        100.0,
        400.0,
        8.0,
    );
    assert_eq!(goal, Some(52.0));
}

/// Inside the band is nothing to do — including a stop that is visible but only just.
#[test]
fn a_stop_inside_the_band_is_left_alone() {
    assert_eq!(
        reveal_goal(row(200.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
        None
    );
}

#[test]
fn the_goal_never_leaves_the_scrollable_range() {
    // Far past the end clamps to max rather than asking for a negative offset.
    assert_eq!(
        reveal_goal(
            row(5_000.0, 20.0),
            VIEW,
            Direction::Vertical,
            0.0,
            400.0,
            8.0
        ),
        Some(400.0)
    );
    // A row above the content start clamps at 0.
    assert_eq!(
        reveal_goal(row(0.0, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
        None
    );
}

/// Half a pixel is where the move stops being worth a spring: 0.2px of overshoot is left
/// alone, 0.6px is not.
#[test]
fn a_sub_pixel_move_is_not_worth_starting() {
    assert_eq!(
        reveal_goal(row(472.2, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0),
        None
    );
    let goal = reveal_goal(row(472.6, 20.0), VIEW, Direction::Vertical, 0.0, 400.0, 8.0);
    assert!((goal.unwrap() - 0.6).abs() < 0.001, "goal was {goal:?}");
}

/// The horizontal axis reads x/width and ignores y entirely.
#[test]
fn the_horizontal_axis_measures_widths() {
    let view = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(300.0)
        .height(100.0)
        .build();
    let wide = ResolvedRect::builder()
        .x(400.0)
        .y(0.0)
        .width(50.0)
        .height(20.0)
        .build();
    assert_eq!(
        reveal_goal(wide, view, Direction::Horizontal, 0.0, 500.0, 8.0),
        Some(158.0)
    );
}

#[test]
fn animate_to_clamps_and_stop_cancels() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = setup(&runtime);
    handle.animate_to(2_000.0);
    assert_eq!(handle.y.motion().borrow().target, 400.0);
    assert!(handle.is_animating());
    handle.stop();
    assert!(!handle.is_animating());
}

/// A jump is a placement, not an aim: it lands in the same frame and leaves nothing in flight, so an
/// app that scrolls to a row before measuring does not get a glide nobody asked for.
#[test]
fn scroll_to_places_immediately_and_publishes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = setup(&runtime);
    handle.scroll_to(150.0);
    assert_eq!(handle.offset().get(), 150.0);
    assert_eq!(handle.y.motion().borrow().x, 150.0);
    assert!(!handle.is_animating());
    // Out of range is clamped against the handle's max, not stored as asked.
    handle.scroll_to(9_000.0);
    assert_eq!(handle.offset().get(), 400.0);
}

/// A stop with momentum in flight brakes instead of freezing: freezing a 3000 px/s fling reads as a
/// dropped frame, which is what the brake regime exists to avoid.
#[test]
fn stop_brakes_a_moving_view() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let handle = setup(&runtime);
    handle.y.motion().borrow_mut().fling(3_000.0);
    handle.stop();
    let steered = handle.y.motion();
    let motion = steered.borrow();
    assert_eq!(motion.v, 3_000.0, "the brake must keep the velocity");
    assert!(motion.v_target == 0.0);
    assert!(motion.lambda > super::super::motion::LAMBDA_FLING);
}

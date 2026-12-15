// Responsibility: Proof that one gesture steers both channels — dual-delta wheels, diagonal drags,
// per-axis arrows — and that the axis set, not a direction, decides what answers.

use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::{Direction, Point};
use riode_core::input::{DragInfo, GesturePhase, KeyCode, KeyEvent, WheelInfo};
use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// A channel at offset 0 with `max` 400 and a live motion that knows its bound.
fn channel(rt: &Rc<RefCell<ReactiveRuntime>>, direction: Direction) -> ScrollAxisChannel {
    let motion = Rc::new(RefCell::new(ScrollMotion::new(100.0)));
    motion.borrow_mut().max = 400.0;
    ScrollAxisChannel {
        direction,
        offset: Signal::new(Rc::clone(rt), 0.0),
        max: Signal::new(Rc::clone(rt), 400.0),
        velocity: Signal::new(Rc::clone(rt), 0.0),
        motion,
    }
}

fn bindings(axes: ScrollAxes) -> (ScrollBindings, ScrollAxisChannel, ScrollAxisChannel) {
    let rt = runtime();
    let x = channel(&rt, Direction::Horizontal);
    let y = channel(&rt, Direction::Vertical);
    let b = ScrollBindings {
        axes,
        x: x.clone(),
        y: y.clone(),
        bounce: false,
        gesture: Rc::new(ScrollGesture::new()),
        key_view: ElementRef::new(Rc::clone(&rt)),
        content: ElementRef::new(Rc::clone(&rt)),
        snap: ScrollSnap::None,
        snap_offset: 0.0,
        track_click: TrackClick::Page,
        thumbs: ScrollThumbs::new(
            (
                Signal::new(Rc::clone(&rt), 0.0),
                Signal::new(Rc::clone(&rt), 0.0),
            ),
            (
                Signal::new(Rc::clone(&rt), 0.0),
                Signal::new(Rc::clone(&rt), 0.0),
            ),
        ),
        track: true,
    };
    (b, x, y)
}

fn drag(dx: f32, dy: f32) -> DragInfo {
    DragInfo {
        position: Point::new(0.0, 0.0),
        delta: Point::new(dx, dy),
        velocity: Point::new(0.0, 0.0),
        held: true,
    }
}

fn wheel(dx: f32, dy: f32) -> WheelInfo {
    WheelInfo {
        position: Point::new(10.0, 10.0),
        delta_x: dx,
        delta_y: dy,
        phase: GesturePhase::Moved,
        precise: false,
        release: None,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// The same event from a trackpad: a precise delta, which is the finger's own distance.
/// The lift, carrying the speed the finger was still travelling at.
fn wheel_with(dx: f32, dy: f32, phase: GesturePhase) -> WheelInfo {
    WheelInfo {
        phase,
        ..wheel(dx, dy)
    }
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        pressed: true,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
        repeat: false,
    }
}

#[test]
fn a_diagonal_drag_pans_both_channels() {
    // A trackpad pans both ways in one gesture. The old viewport had one direction, and on a
    // cross-axis-dominant sample it set a sticky `locked_out` that abandoned the gesture entirely.
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    b.drag_start(&drag(0.0, 0.0));
    b.drag_step(&drag(-10.0, -40.0));
    assert_eq!(y.offset.get(), 40.0, "the finger moved 40px down");
    assert_eq!(x.offset.get(), 10.0, "and 10px left, in the same gesture");
}

#[test]
fn a_diagonal_drag_on_a_page_still_scrolls_it() {
    // The regression: `cross > main` used to veto the whole gesture, so a page stopped scrolling
    // the moment a finger slipped sideways more than it moved down.
    let (b, _, y) = bindings(ScrollAxes::Y);
    b.drag_start(&drag(0.0, 0.0));
    b.drag_step(&drag(-80.0, -20.0));
    assert_eq!(y.offset.get(), 20.0, "the projection onto the axis it owns");
}

#[test]
fn a_two_axis_wheel_uses_both_deltas() {
    // `delta_x` was documented "reserved (v1 viewports ignore it)" and dropped outright on a
    // vertical viewport: a two-finger pan could only ever move one axis.
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    assert_eq!(b.wheel(&wheel(-30.0, -60.0)), Propagation::Stop);
    assert!(
        x.motion.borrow().target > 0.0,
        "the horizontal component lands"
    );
    assert!(y.motion.borrow().target > 0.0, "and the vertical one");
}

#[test]
fn a_pinned_channel_lets_the_wheel_through() {
    let (b, x, _) = bindings(ScrollAxes::BOTH);
    // Nothing may move horizontally: the bound is zero.
    x.motion.borrow_mut().max = 0.0;
    assert_eq!(b.wheel(&wheel(-30.0, 0.0)), Propagation::Bubble);
}

#[test]
fn a_vertical_wheel_turns_a_sideways_strip() {
    let (b, x, _) = bindings(ScrollAxes::X);
    assert_eq!(b.wheel(&wheel(0.0, -40.0)), Propagation::Stop);
    assert!(
        x.motion.borrow().target > 0.0,
        "a wheel-only mouse cannot express delta_x, so delta_y drives the strip"
    );
}

#[test]
fn the_arrows_are_per_channel() {
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    assert_eq!(b.key(&press(KeyCode::Down)), Propagation::Stop);
    assert!(y.motion.borrow().target > 0.0);
    assert_eq!(b.key(&press(KeyCode::Right)), Propagation::Stop);
    assert!(
        x.motion.borrow().target > 0.0,
        "Right moves the horizontal channel"
    );
}

#[test]
fn an_arrow_with_no_channel_bubbles() {
    // A page does not own Left/Right, so an app may bind them.
    let (b, _, _) = bindings(ScrollAxes::Y);
    assert_eq!(b.key(&press(KeyCode::Left)), Propagation::Bubble);
    assert_eq!(b.key(&press(KeyCode::Char('c'))), Propagation::Bubble);
}

#[test]
fn a_page_key_with_no_measured_viewport_pages_nothing() {
    // A page is a fraction of a viewport. Before layout has published one, there is
    // no page to move by: the key bubbles instead of travelling a fabricated
    // 0.9 × 600 px that ignores the pane's real height. `page_keys_move_the_leading_channel`
    // covers the measured case, which is the only one input dispatch can reach.
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    let before = (x.motion.borrow().target, y.motion.borrow().target);
    assert_eq!(b.key(&press(KeyCode::PageDown)), Propagation::Bubble);
    assert_eq!((x.motion.borrow().target, y.motion.borrow().target), before);
}

#[test]
fn an_ended_gesture_carries_no_intent() {
    // The lift is the only word that says a touchpad streak is over. It arrives with no delta, so
    // treating it as a notch would either do nothing (delta 0) or, worse, keep aiming; it must move
    // nothing and let the wheel go to whatever encloses this viewport.
    let (b, x, y) = bindings(ScrollAxes::BOTH);
    let before = (x.motion.borrow().target, y.motion.borrow().target);
    assert_eq!(
        b.wheel(&wheel_with(0.0, 0.0, GesturePhase::Ended)),
        Propagation::Bubble
    );
    assert_eq!((x.motion.borrow().target, y.motion.borrow().target), before);
}

#[test]
fn a_new_streak_rebases_the_aim() {
    // A stale target from the previous streak must not swallow the first notch of the next one.
    let (b, _, y) = bindings(ScrollAxes::Y);
    {
        let mut motion = y.motion.borrow_mut();
        motion.target = 5_000.0;
        motion.regime = Regime::Smooth;
    }
    assert_eq!(
        b.wheel(&wheel_with(0.0, -5.0, GesturePhase::Started)),
        Propagation::Stop
    );
    assert_eq!(
        y.motion.borrow().target,
        5.0,
        "a started streak aims from the live offset, not from the old target"
    );
}

#[test]
fn a_wheel_at_the_top_pulls_the_band_and_the_lift_returns_it() {
    // The mouse's whole path: a wheel notch at offset 0 asking for content *above* the top (a
    // positive `delta_y`, which is scroll-up intent), which on a
    // bouncing viewport is a *pull*, not a stop — and then the band has to come back. A trackpad
    // reports the lift; a mouse wheel never does, which is why the motion returns a quiet band on its
    // own (`a_wheel_band_returns_once_the_roll_goes_quiet`). Both ends are asserted here because the
    // bindings are what decide which of the two a given platform gets.
    let (mut b, _, y) = bindings(ScrollAxes::Y);
    b.bounce = true;
    y.motion.borrow_mut().bounce = true;

    assert_eq!(
        b.wheel(&wheel(0.0, 5.0)),
        Propagation::Stop,
        "a bounce-enabled viewport at the top must take the notch and pull, not pass it on"
    );
    let mut motion = y.motion.borrow_mut();
    assert!(
        motion.target < 0.0,
        "the notch aimed at {} — the aim has to leave the bounds for a band to exist",
        motion.target
    );
    motion.x = -20.0;
    drop(motion);
    for _ in 0..6 {
        y.motion.borrow_mut().step(1.0 / 60.0, 400.0, 100.0);
    }
    assert_eq!(
        y.motion.borrow().regime,
        Regime::Rubber,
        "a band the wheel pulled was not returned after it went quiet"
    );

    // And the explicit lift a trackpad does send springs it in the same frame, without waiting.
    y.motion.borrow_mut().x = -20.0;
    {
        let mut motion = y.motion.borrow_mut();
        motion.regime = Regime::Smooth;
    }
    assert_eq!(
        b.wheel(&wheel_with(0.0, 0.0, GesturePhase::Ended)),
        Propagation::Stop,
        "an ended gesture that returned a band belongs to this viewport, not to its parent"
    );
    assert_eq!(y.motion.borrow().regime, Regime::Rubber);
}

#[test]
fn a_wheel_at_the_top_passes_through_when_the_viewport_does_not_bounce() {
    // The other arm of the same decision: a viewport that does not bounce has no band to show, so a
    // notch with nowhere to go belongs to whatever encloses it.
    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.wheel(&wheel(0.0, 5.0)), Propagation::Bubble);
    assert_eq!(y.motion.borrow().regime, Regime::Idle);
}

#[path = "bindings_precise_tests.rs"]
mod bindings_precise_tests;

#[path = "bindings_keys_tests.rs"]
mod bindings_keys_tests;

/// A click pages the channel whose bar it landed on, not the leading one.
///
/// The regression this pins: `click` read the *leading* channel and the viewport's own thumb, so in a
/// two-axis pane the bottom bar paged `y` — a control that moves something else. The band is the
/// only thing that can name the channel, and the corner belongs to the horizontal bar.
#[test]
fn the_band_a_click_lands_in_decides_the_channel() {
    let rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(400.0)
        .height(300.0)
        .build();
    let bottom = Point::new(200.0, 300.0 - TRACK_ZONE * 0.5);
    let right = Point::new(400.0 - TRACK_ZONE * 0.5, 150.0);
    let corner = Point::new(400.0 - TRACK_ZONE * 0.5, 300.0 - TRACK_ZONE * 0.5);
    let content = Point::new(200.0, 150.0);

    let (both, _, _) = bindings(ScrollAxes::BOTH);
    let horizontal = |bindings: &ScrollBindings, at: Point| {
        bindings
            .clicked_channel(at, rect)
            .map(ScrollAxisChannel::is_horizontal)
    };
    assert_eq!(
        horizontal(&both, bottom),
        Some(true),
        "the bottom bar is the x lane"
    );
    assert_eq!(
        horizontal(&both, right),
        Some(false),
        "the right bar is the y lane"
    );
    assert_eq!(
        horizontal(&both, corner),
        Some(true),
        "a corner belongs to one of them"
    );
    assert_eq!(horizontal(&both, content), None, "the content is not a bar");

    let (vertical, _, _) = bindings(ScrollAxes::Y);
    assert_eq!(
        horizontal(&vertical, bottom),
        None,
        "a vertical viewport has no bottom bar, so its bottom band is not a pager"
    );
    assert_eq!(horizontal(&vertical, right), Some(false));

    let (horizontal_only, _, _) = bindings(ScrollAxes::X);
    assert_eq!(horizontal(&horizontal_only, bottom), Some(true));
    assert_eq!(
        horizontal(&horizontal_only, right),
        None,
        "nor has a horizontal one a right-hand bar"
    );
}

/// A viewport already at the end of its travel declines the gesture: the wheel belongs to whatever
/// encloses it, which is what lets a page scroll under a gallery that has reached its last item.
#[test]
fn a_pinned_viewport_declines_the_gesture() {
    let (b, _, y) = bindings(ScrollAxes::Y);
    y.scroll_to(400.0);
    assert_eq!(b.wheel(&wheel(0.0, -30.0)), Propagation::Bubble);
    // And the same on the near edge, pushing the other way.
    y.scroll_to(0.0);
    assert_eq!(b.wheel(&wheel(0.0, 30.0)), Propagation::Bubble);
}

/// Once the gesture is this viewport's, reaching the end mid-fling does not hand the rest of it
/// outward: the tail of a gesture is the owner's, or the inner viewport is left mid-coast while the
/// outer accelerates from deltas the inner was still using.
#[test]
fn a_claimed_gesture_stays_with_its_viewport() {
    let (b, _, y) = bindings(ScrollAxes::Y);
    // It moves on the first notch, so it takes the gesture.
    assert_eq!(b.wheel(&wheel(0.0, -300.0)), Propagation::Stop);
    // Reaching the end mid-fling changes nothing: `bounce` is off, so the content stops at the bound
    // and the event still does not travel outward.
    y.scroll_to(400.0);
    assert_eq!(b.wheel(&wheel(0.0, -300.0)), Propagation::Stop);
    assert_eq!(
        y.motion.borrow().x,
        400.0,
        "a pinned channel does not overrun"
    );
}

/// A gesture ends, and the next one is the innermost viewport's to claim again — the claim is not a
/// permanent title.
#[test]
fn a_new_gesture_is_claimed_again() {
    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.wheel(&wheel(0.0, -300.0)), Propagation::Stop);
    // A cancelled gesture and a fresh streak both release the claim.
    b.wheel(&wheel_with(0.0, 0.0, GesturePhase::Cancelled));
    y.scroll_to(400.0);
    assert_eq!(b.wheel(&wheel(0.0, -30.0)), Propagation::Bubble);
    assert_eq!(
        b.wheel(&wheel_with(0.0, -30.0, GesturePhase::Started)),
        Propagation::Bubble
    );
}

/// A bouncing viewport keeps the gesture at its edge instead of handing it outward: the band that
/// stretches is how it says it has nothing left, and the page must not move out from under it.
#[test]
fn a_bouncing_viewport_keeps_the_gesture_at_its_edge() {
    let (mut b, _, y) = bindings(ScrollAxes::Y);
    b.bounce = true;
    y.scroll_to(400.0);
    assert_eq!(b.wheel(&wheel(0.0, -30.0)), Propagation::Stop);
}

/// A viewport that scrolls neither axis of the event declines it, and one that scrolls only the other
/// still answers a plain vertical wheel — the two halves of the sideways-strip rule.
#[test]
fn the_claim_follows_the_channel_an_event_speaks_to() {
    let (strip, x, _) = bindings(ScrollAxes::X);
    assert_eq!(strip.wheel(&wheel(0.0, -30.0)), Propagation::Stop);
    assert!(
        x.motion.borrow().target > 0.0,
        "a strip answers a vertical wheel"
    );

    let (horizontal, _, _) = bindings(ScrollAxes { x: false, y: false });
    assert_eq!(horizontal.wheel(&wheel(0.0, -30.0)), Propagation::Bubble);
}

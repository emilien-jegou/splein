// Responsibility: Proof that a precise delta is placed where the hand went and a wheel notch is
// amortised, and that a lifted finger coasts from the speed the platform measured.

use super::*;

fn precise(dx: f32, dy: f32) -> WheelInfo {
    WheelInfo {
        precise: true,
        ..wheel(dx, dy)
    }
}

fn lift(dx: f32, dy: f32) -> WheelInfo {
    WheelInfo {
        phase: GesturePhase::Ended,
        delta_x: 0.0,
        delta_y: 0.0,
        precise: true,
        release: Some(Point::new(dx, dy)),
        ..wheel(0.0, 0.0)
    }
}

#[test]
fn a_precise_delta_is_placed_and_a_notch_is_amortised() {
    // The whole difference between the two inputs, in one frame. A notch asks for a place and is
    // smoothed into a gesture (`LAMBDA_WHEEL`, 100 ms); a precise delta *is* the finger's distance,
    // so the content goes where the hand went on arrival — which is what macOS does and what makes
    // a trackpad feel attached rather than trailing.
    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.wheel(&wheel(0.0, -10.0)), Propagation::Stop);
    y.motion.borrow_mut().step(1.0 / 60.0, 400.0, 100.0);
    let notched = y.motion.borrow().x;

    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.wheel(&precise(0.0, -10.0)), Propagation::Stop);
    assert_eq!(
        y.motion.borrow().x,
        10.0,
        "a precise delta did not land on the spot it named"
    );
    y.motion.borrow_mut().step(1.0 / 60.0, 400.0, 100.0);
    assert_eq!(
        y.motion.borrow().x,
        10.0,
        "a placed offset drifted after the frame"
    );
    assert!(
        notched < 5.0,
        "one frame of a notch reached {notched}, so the wheel is no longer amortised"
    );
}

#[test]
fn a_lifted_finger_coasts_and_a_notch_does_not() {
    // Inertia is what macOS sends as further events after the fingers lift, and what a Wayland
    // client never sees. The bridge measures the speed and the lift carries it.
    let (b, _, y) = bindings(ScrollAxes::Y);
    assert_eq!(b.wheel(&precise(0.0, -10.0)), Propagation::Stop);
    assert_eq!(b.wheel(&lift(0.0, -900.0)), Propagation::Stop);
    assert_eq!(
        y.motion.borrow().regime,
        Regime::Drive,
        "a lift in motion did not coast"
    );
    let mut landed = y.motion.borrow().x;
    for _ in 0..20 {
        y.motion.borrow_mut().step(1.0 / 60.0, 400.0, 100.0);
        landed = y.motion.borrow().x;
    }
    assert!(
        landed > 60.0,
        "a coast from 900 px/s landed at {landed} after 20 frames — it is not travelling"
    );

    // A notch has no lift at all, so nothing coasts and the aim just settles.
    let (b, _, y) = bindings(ScrollAxes::Y);
    b.wheel(&wheel(0.0, -10.0));
    assert_eq!(
        b.wheel(&wheel_with(0.0, 0.0, GesturePhase::Ended)),
        Propagation::Bubble,
        "an ended wheel roll claimed the viewport"
    );
    assert_ne!(y.motion.borrow().regime, Regime::Drive);
}

#[test]
fn a_slow_lift_does_not_invent_a_coast() {
    // A finger that stopped before letting go ended at rest. Coasting from the last few pixels would
    // be motion nobody asked for.
    let (b, _, y) = bindings(ScrollAxes::Y);
    b.wheel(&precise(0.0, -10.0));
    assert_eq!(b.wheel(&lift(0.0, -40.0)), Propagation::Bubble);
    assert_eq!(y.motion.borrow().regime, Regime::Smooth);
}

#[test]
fn a_lift_past_the_end_still_springs_instead_of_coasting() {
    // The band wins: an axis that pulled past its end has something to return, and a coast would
    // send it further out.
    let (mut b, _, y) = bindings(ScrollAxes::Y);
    b.bounce = true;
    y.motion.borrow_mut().bounce = true;
    b.wheel(&precise(0.0, 30.0));
    assert!(
        y.motion.borrow().x < 0.0,
        "the pull did not leave the bounds"
    );
    assert_eq!(b.wheel(&lift(0.0, -900.0)), Propagation::Stop);
    assert_eq!(
        y.motion.borrow().regime,
        Regime::Rubber,
        "a banded axis coasted instead of springing home"
    );
}

#[test]
fn a_sideways_strip_coasts_from_the_wheel_that_moved_it() {
    // A strip has one channel and answers a vertical wheel there, so the lift has to be read through
    // the same mapping the deltas went through. Reading `release.x` would find the zero this axis
    // never received and the strip would never coast.
    let (b, x, _) = bindings(ScrollAxes::X);
    assert_eq!(b.wheel(&precise(0.0, -10.0)), Propagation::Stop);
    assert_eq!(b.wheel(&lift(0.0, -900.0)), Propagation::Stop);
    assert_eq!(x.motion.borrow().regime, Regime::Drive);
}

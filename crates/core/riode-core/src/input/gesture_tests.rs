// Responsibility: The two-contact recogniser — spread, pan, twist, and the life
// of a gesture made of two fingers.

use super::super::event::{GesturePhase, PointerButton, PointerEvent, PointerId, PointerPhase};
use super::GestureTracker;
use super::super::super::foundation::Point;

fn event(id: u32, phase: PointerPhase, x: f32, y: f32) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Touch,
        force: None,
        position: Point::new(x, y),
        button: PointerButton::Primary,
        phase,
        id: PointerId(id),
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

/// Three stages a gesture passes through: both down, a sample, one lifted.
#[test]
fn a_gesture_opens_when_the_second_contact_lands() {
    let mut tracker = GestureTracker::new();
    assert!(tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0).is_none());
    assert_eq!(tracker.contacts(), 1, "one finger is the primary's business");

    let started = tracker
        .feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0)
        .expect("the second contact starts the gesture");
    assert_eq!(started.phase, GesturePhase::Started);
    assert_eq!(started.scale, 1.0, "a gesture starts at its own size");
    assert_eq!(started.rotation, 0.0);
    assert_eq!(started.delta, Point::ZERO, "the centroid has not moved yet");
    assert_eq!(started.position, Point::new(20.0, 10.0));
    assert_eq!(started.contacts, 2);
    assert!(tracker.is_active());
}

#[test]
fn spreading_the_contacts_scales_the_gesture() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0); // 20px apart
    let info = tracker
        .feed(&event(1, PointerPhase::Drag, 50.0, 10.0), 0.0) // 40px apart
        .expect("a move samples");
    assert_eq!(info.phase, GesturePhase::Moved);
    assert!((info.scale - 2.0).abs() < 1e-5, "scale {}", info.scale);
    assert_eq!(info.rotation, 0.0);
    assert_eq!(info.position, Point::new(30.0, 10.0), "the centroid followed");
    assert_eq!(info.delta, Point::new(10.0, 0.0), "and moved 10px with it");
}

#[test]
fn moving_both_contacts_together_is_a_pan_not_a_scale() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0);
    tracker.feed(&event(0, PointerPhase::Drag, 20.0, 40.0), 0.0);
    let info = tracker
        .feed(&event(1, PointerPhase::Drag, 40.0, 40.0), 0.0)
        .expect("a move samples");
    assert!((info.scale - 1.0).abs() < 1e-5, "the span did not change");
    assert_eq!(info.rotation, 0.0);
    assert_eq!(info.position, Point::new(30.0, 40.0));
}

#[test]
fn twisting_the_contacts_rotates_the_gesture() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0);
    // A quarter turn about the centroid: (10,10) → (20,0), (30,10) → (20,20).
    tracker.feed(&event(0, PointerPhase::Drag, 20.0, 0.0), 0.0);
    let info = tracker
        .feed(&event(1, PointerPhase::Drag, 20.0, 20.0), 0.0)
        .expect("a move samples");
    assert!(
        (info.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-4,
        "rotation {}",
        info.rotation
    );
    assert!((info.scale - 1.0).abs() < 1e-5);
}

#[test]
fn a_third_contact_changes_nothing_and_the_second_lift_ends_it() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0);
    assert!(
        tracker.feed(&event(2, PointerPhase::Down, 90.0, 90.0), 0.0).is_none(),
        "a third finger is not part of the geometry"
    );
    assert_eq!(tracker.contacts(), 2);

    let ended = tracker
        .feed(&event(1, PointerPhase::Up, 30.0, 10.0), 0.0)
        .expect("the second lift closes the gesture");
    assert_eq!(ended.phase, GesturePhase::Ended);
    assert_eq!(ended.scale, 1.0, "the end reports where the gesture got to");
    assert_eq!(ended.delta, Point::ZERO);
    assert!(!tracker.is_active());
    assert_eq!(
        tracker.feed(&event(0, PointerPhase::Up, 10.0, 10.0), 0.0),
        None,
        "the last contact is the primary's release, not a gesture sample"
    );
}

#[test]
fn contacts_that_start_on_one_point_hold_the_scale_at_one() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 10.0, 10.0), 0.0);
    let info = tracker
        .feed(&event(1, PointerPhase::Drag, 110.0, 10.0), 0.0)
        .expect("a move samples");
    assert_eq!(info.scale, 1.0, "no divide by a zero span");
}

#[test]
fn a_cancelled_gesture_reports_where_it_was() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Drag, 50.0, 10.0), 0.0);
    let cancelled = tracker.cancel().expect("a live gesture cancels");
    assert_eq!(cancelled.phase, GesturePhase::Cancelled);
    assert!((cancelled.scale - 2.0).abs() < 1e-5, "reports its last reading");
    assert_eq!(tracker.contacts(), 0);
    assert_eq!(tracker.cancel(), None, "and only once");
}

#[test]
fn a_flick_is_a_swipe_and_a_slow_drag_is_not() {
    // 200 px in 0.1 s is 2000 px/s: a throw.
    let thrown = super::swipe(Point::new(-2000.0, 40.0), 200.0, 1).expect("a flick is a swipe");
    assert_eq!(thrown.direction, super::SwipeDirection::Left, "the dominant axis decides");
    assert_eq!(thrown.contacts, 1);

    assert_eq!(
        super::swipe(Point::new(-120.0, 0.0), 200.0, 1),
        None,
        "slow: the value lands where it was put, nothing was thrown"
    );
    assert_eq!(
        super::swipe(Point::new(-2000.0, 0.0), 3.0, 1),
        None,
        "4 px of travel is a jitter, not a flick"
    );
    assert_eq!(
        super::swipe(Point::new(f32::NAN, 0.0), 200.0, 1),
        None,
        "garbage in, nothing out"
    );
}

#[test]
fn a_two_contact_gesture_reports_its_centroid_velocity() {
    let mut tracker = GestureTracker::new();
    tracker.feed(&event(0, PointerPhase::Down, 10.0, 10.0), 0.0);
    tracker.feed(&event(1, PointerPhase::Down, 30.0, 10.0), 0.0);
    // Both fingers move 100 px in 0.1 s: a 1000 px/s pan of the centroid.
    tracker.feed(&event(0, PointerPhase::Drag, 110.0, 10.0), 0.05);
    let info = tracker
        .feed(&event(1, PointerPhase::Drag, 130.0, 10.0), 0.1)
        .expect("a move samples");
    assert!(info.velocity.x > 900.0, "centroid velocity {}", info.velocity.x);
    assert!(tracker.distance() > 90.0, "travel {}", tracker.distance());
}

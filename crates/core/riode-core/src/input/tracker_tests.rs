// Responsibility: Regression tests for pointer click-burst timing.

use super::{PointerTracker, TrackerChange};
use super::super::imports::Point;
use super::super::event::{PointerButton, PointerEvent, PointerId, PointerPhase};

fn event(phase: PointerPhase) -> PointerEvent {
    event_for(PointerButton::Primary, phase, Point::ZERO)
}

fn event_for(button: PointerButton, phase: PointerPhase, position: Point) -> PointerEvent {
    PointerEvent {
        kind: crate::input::PointerKind::Mouse,
        force: None,
        position,
        button,
        phase,
        id: PointerId::PRIMARY,
        click_count: 0,
        shift: false,
        alt: false,
        ctrl: false,
        meta: false,
    }
}

#[test]
fn pointer_motion_does_not_extend_a_click_burst() {
    let mut tracker = PointerTracker::new();
    assert_eq!(
        tracker.feed(&event(PointerPhase::Down), 0.0, 0.0),
        TrackerChange::Pressed
    );
    assert_eq!(
        tracker.feed(&event(PointerPhase::Up), 0.0, 0.0),
        TrackerChange::Released { click: 1, contacts: 1 }
    );
    tracker.feed(&event(PointerPhase::Move), 0.3, 0.3);
    tracker.feed(&event(PointerPhase::Down), 0.6, 0.6);

    assert_eq!(
        tracker.feed(&event(PointerPhase::Up), 0.6, 0.6),
        TrackerChange::Released { click: 1, contacts: 1 }
    );
}

#[test]
fn a_foreign_button_release_does_not_end_the_active_drag() {
    let mut tracker = PointerTracker::new();
    tracker.feed(&event(PointerPhase::Down), 0.0, 0.0);
    assert_eq!(
        tracker.feed(
            &event_for(PointerButton::Primary, PointerPhase::Drag, Point::new(5.0, 0.0)),
            0.1,
            0.1
        ),
        TrackerChange::DragStarted
    );
    assert_eq!(
        tracker.feed(
            &event_for(PointerButton::Secondary, PointerPhase::Up, Point::new(5.0, 0.0)),
            0.2,
            0.2
        ),
        TrackerChange::Moved
    );
    assert_eq!(
        tracker.feed(&event(PointerPhase::Up), 0.3, 0.3),
        TrackerChange::DragEnded
    );
}

#[test]
fn secondary_click_does_not_advance_the_primary_click_burst() {
    let mut tracker = PointerTracker::new();
    tracker.feed(
        &event_for(PointerButton::Secondary, PointerPhase::Down, Point::ZERO),
        0.0,
        0.0,
    );
    assert_eq!(
        tracker.feed(
            &event_for(PointerButton::Secondary, PointerPhase::Up, Point::ZERO),
            0.0,
            0.0
        ),
        TrackerChange::Released { click: 0, contacts: 1 }
    );
    tracker.feed(&event(PointerPhase::Down), 0.1, 0.1);
    assert_eq!(
        tracker.feed(&event(PointerPhase::Up), 0.1, 0.1),
        TrackerChange::Released { click: 1, contacts: 1 }
    );
}

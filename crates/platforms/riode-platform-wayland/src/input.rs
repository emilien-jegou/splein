// Responsibility: The pointer as riode's events — one protocol frame, translated, in the units the seam states.

//! Two rules, and both of them are the seam's, not this crate's.
//!
//! **Positions are physical.** A compositor reports the pointer in surface coordinates, and a surface
//! here is a logical one — its buffer is `scale`× its size. So a position becomes device px before it
//! leaves this module; the loop divides by the scale it knows about, and that is the only place the
//! display enters.
//!
//! **A wheel has two units.** A notched wheel reports steps and riode accelerates them itself; a
//! touch surface reports a distance the finger actually moved, which is passed through. Flattening
//! both into one number would delete the difference between a mouse and a trackpad, which is a
//! difference every scroll rule downstream depends on.

use smithay_client_toolkit::seat::pointer::{AxisScroll, PointerEventKind};
use wayland_client::protocol::wl_pointer;

use riode_core::app::input::{Button, InputEvent, WheelDelta};
use riode_core::foundation::Point;
use riode_core::input::GesturePhase;

use super::px::scalar;

/// The Linux button codes this crate answers, mapped into the engine's three.
///
/// `BTN_LEFT`, `BTN_RIGHT` and `BTN_MIDDLE` are the only ones a riode view can react to today; the
/// side buttons are dropped rather than folded into one of the three, because reporting a
/// back-button as a middle click is worse than reporting nothing.
fn button(code: u32) -> Option<Button> {
    match code {
        0x110 => Some(Button::Primary),
        0x111 => Some(Button::Secondary),
        0x112 => Some(Button::Middle),
        _ => None,
    }
}

/// One pointer event, as the loop's vocabulary — or nothing, when the event is not riode's business.
///
/// `position` is the protocol's, in surface coordinates; `scale` is device px per surface px.
pub(crate) fn translate(kind: &PointerEventKind, position: (f64, f64), scale: f64) -> Vec<InputEvent> {
    match kind {
        PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
            vec![InputEvent::PointerMoved(physical(position, scale))]
        }
        PointerEventKind::Leave { .. } => vec![InputEvent::PointerLeft],
        PointerEventKind::Press { button: code, .. } => button(*code)
            .map(|button| InputEvent::PointerButton { button, down: true })
            .into_iter()
            .collect(),
        PointerEventKind::Release { button: code, .. } => button(*code)
            .map(|button| InputEvent::PointerButton { button, down: false })
            .into_iter()
            .collect(),
        PointerEventKind::Axis {
            horizontal,
            vertical,
            source,
            ..
        } => wheel(*horizontal, *vertical, *source),
    }
}

/// A position in device px.
fn physical(position: (f64, f64), scale: f64) -> Point {
    let factor = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    Point::new(
        scalar(position.0 * factor),
        scalar(position.1 * factor),
    )
}

/// One axis pair as the wheel event it is.
///
/// A mouse wheel is a *step* device and a touch surface is a *distance* device, and the protocol says
/// which through the source. A gesture with both axes reported arrives as one event per axis only
/// when they are not both present, so this answers at most two.
fn wheel(
    horizontal: AxisScroll,
    vertical: AxisScroll,
    source: Option<wl_pointer::AxisSource>,
) -> Vec<InputEvent> {
    // A stop ends the gesture even with no distance on it: a finger that lifts reports where it was,
    // and a scroll rule that dropped that would keep a fling alive after the hand let go.
    if horizontal.stop || vertical.stop {
        return vec![InputEvent::Wheel {
            delta: WheelDelta::Pixels(scalar(horizontal.absolute), scalar(vertical.absolute)),
            phase: GesturePhase::Ended,
        }];
    }
    let steps = matches!(source, Some(wl_pointer::AxisSource::Wheel))
        && (horizontal.discrete != 0 || vertical.discrete != 0);
    if steps {
        return vec![InputEvent::Wheel {
            delta: WheelDelta::Lines(
                scalar(f64::from(horizontal.discrete)),
                scalar(f64::from(vertical.discrete)),
            ),
            phase: GesturePhase::Moved,
        }];
    }
    if horizontal.absolute != 0.0 || vertical.absolute != 0.0 {
        return vec![InputEvent::Wheel {
            // The protocol reports surface px, and the seam states physical ones.
            delta: WheelDelta::Pixels(scalar(horizontal.absolute), scalar(vertical.absolute)),
            phase: GesturePhase::Moved,
        }];
    }
    Vec::new()
}

#[cfg(test)]
mod input_tests {
    use super::translate;
    use riode_core::app::input::{Button, InputEvent, WheelDelta};
    use riode_core::input::GesturePhase;
    use smithay_client_toolkit::seat::pointer::{AxisScroll, PointerEventKind};
    use wayland_client::protocol::wl_pointer;

    /// A position leaves this module in device px: the loop divides by the scale, so this is the only
    /// place a logical coordinate exists.
    #[test]
    fn a_pointer_position_is_reported_in_device_px() {
        let events = translate(&PointerEventKind::Motion { time: 0 }, (10.0, 20.0), 2.0);
        match events.as_slice() {
            [InputEvent::PointerMoved(point)] => {
                assert_eq!((point.x, point.y), (20.0, 40.0));
            }
            _ => panic!("a motion is one move"),
        }
    }

    /// The three buttons riode knows map to the engine's three, and the rest are dropped rather than
    /// folded into a neighbouring button.
    #[test]
    fn only_the_three_buttons_riode_has_are_reported() {
        let press = |code| translate(&PointerEventKind::Press { time: 0, button: code, serial: 1 }, (0.0, 0.0), 1.0);
        assert!(matches!(
            press(0x110).as_slice(),
            [InputEvent::PointerButton { button: Button::Primary, down: true }]
        ));
        assert!(matches!(
            press(0x111).as_slice(),
            [InputEvent::PointerButton { button: Button::Secondary, down: true }]
        ));
        assert!(matches!(
            press(0x112).as_slice(),
            [InputEvent::PointerButton { button: Button::Middle, down: true }]
        ));
        assert!(press(0x113).is_empty(), "a side button is not a middle click");
    }

    /// A notched wheel reports steps, which riode accelerates itself.
    #[test]
    fn a_wheel_reports_steps() {
        let step = AxisScroll {
            absolute: 15.0,
            discrete: 1,
            stop: false,
        };
        let events = translate(
            &PointerEventKind::Axis {
                time: 0,
                horizontal: AxisScroll::default(),
                vertical: step,
                source: Some(wl_pointer::AxisSource::Wheel),
            },
            (0.0, 0.0),
            1.0,
        );
        assert!(matches!(
            events.as_slice(),
            [InputEvent::Wheel { delta: WheelDelta::Lines(0.0, 1.0), phase: GesturePhase::Moved }]
        ));
    }

    /// A touch surface reports a distance, passed through untouched.
    #[test]
    fn a_touch_surface_reports_a_distance() {
        let scroll = AxisScroll {
            absolute: -12.5,
            discrete: 0,
            stop: false,
        };
        let events = translate(
            &PointerEventKind::Axis {
                time: 0,
                horizontal: AxisScroll::default(),
                vertical: scroll,
                source: Some(wl_pointer::AxisSource::Finger),
            },
            (0.0, 0.0),
            1.0,
        );
        assert!(matches!(
            events.as_slice(),
            [InputEvent::Wheel { delta: WheelDelta::Pixels(0.0, -12.5), .. }]
        ));
    }

    /// An axis pair that states a stop ends the gesture rather than moving it.
    #[test]
    fn a_stopped_gesture_ends() {
        let scroll = AxisScroll {
            absolute: 0.0,
            discrete: 0,
            stop: true,
        };
        let events = translate(
            &PointerEventKind::Axis {
                time: 0,
                horizontal: AxisScroll::default(),
                vertical: scroll,
                source: Some(wl_pointer::AxisSource::Finger),
            },
            (0.0, 0.0),
            1.0,
        );
        assert!(matches!(
            events.as_slice(),
            [InputEvent::Wheel {
                phase: GesturePhase::Ended,
                ..
            }]
        ));
    }
}

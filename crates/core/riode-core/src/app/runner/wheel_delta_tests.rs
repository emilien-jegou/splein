// Responsibility: Proof that both wheel deltas reach the engine in logical px, the space it lays out
// in — which one needs a conversion, and which needs the roll's rate on top of it.

use super::super::wheel_accel::MAX_GAIN;
use super::{PointerBridge, LINES_TO_PX};
use winit::dpi::PhysicalPosition;
use winit::event::MouseScrollDelta;

/// A trackpad reports *physical* pixels — winit's own type is `PhysicalPosition`, and both backends
/// build it by scaling a logical delta up. The engine lays out in logical px, so this divides, exactly
/// as every cursor position in this file does. Invisible at 1×, which is why it survived uncaught; at
/// 2× the content was moving twice the distance of the finger.
#[test]
fn a_precise_delta_is_physical_and_converted() {
    let mut bridge = PointerBridge::new();
    let (dx, dy) = bridge.wheel_px(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(14.0, -46.0)),
        2.0,
        None,
    );
    assert_eq!((dx, dy), (7.0, -23.0));
    // At 1× the two readings are the same, which is the only case a plain unit test can see.
    let mut bridge = PointerBridge::new();
    let (dx, dy) = bridge.wheel_px(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(7.0, -23.0)),
        1.0,
        None,
    );
    assert_eq!((dx, dy), (7.0, -23.0));
}

/// A notched wheel reports lines, and a macOS notch is three of a 16 px line.
#[test]
fn a_line_delta_becomes_three_sixteen_px_lines() {
    let (dx, dy) =
        PointerBridge::new().wheel_px(MouseScrollDelta::LineDelta(1.0, -2.0), 1.0, None);
    assert_eq!((dx, dy), (LINES_TO_PX, -2.0 * LINES_TO_PX));
    assert_eq!(LINES_TO_PX, 48.0);
}

/// The gain is the wheel's alone: a precise delta arrives at the finger's distance and is never
/// multiplied by anything, however hard the roll that preceded it — and it clears the roll, so the
/// next notch is not amplified either.
#[test]
fn the_gain_reaches_lines_only() {
    let mut bridge = PointerBridge::new();
    let mut fast = 0.0;
    for _ in 0..3 {
        fast = bridge
            .wheel_px(MouseScrollDelta::LineDelta(1.0, 0.0), 1.0, Some(0.02))
            .0;
    }
    assert_eq!(fast, LINES_TO_PX * MAX_GAIN, "a fast roll was not accelerated");
    let (dx, _) = bridge.wheel_px(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(5.0, 0.0)),
        1.0,
        None,
    );
    assert_eq!(dx, 5.0, "a precise delta was amplified by the wheel's gain");
    // The bridge passes `None` for the notch that follows a precise delta, because the arm above
    // cleared the clock: one notch, worth itself, whatever the wheel was doing before.
    let (dx, _) = bridge.wheel_px(MouseScrollDelta::LineDelta(1.0, 0.0), 1.0, None);
    assert_eq!(
        dx, LINES_TO_PX,
        "a notch after a trackpad gesture inherited a rate"
    );
}

/// An ended gesture carries no delta, and that is not a bug to be papered over: the phase is the
/// message. A zero delta has to survive the conversion so the phase can still be delivered.
#[test]
fn an_empty_delta_is_still_a_delta() {
    let (dx, dy) =
        PointerBridge::new().wheel_px(MouseScrollDelta::LineDelta(0.0, 0.0), 1.0, None);
    assert_eq!((dx, dy), (0.0, 0.0));
}

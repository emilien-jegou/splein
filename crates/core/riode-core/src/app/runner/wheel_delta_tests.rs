// Responsibility: Proof that both wheel deltas reach the engine in logical px, the space it lays out
// in — which one needs a conversion, and which needs the roll's rate on top of it.

use super::super::wheel_accel::MAX_GAIN;
use super::{
    precise_gain, PointerBridge, GAIN_CEIL, GAIN_FLOOR, GAIN_MAX, LINES_TO_PX,
};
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
fn the_wheel_gain_reaches_lines_only() {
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

/// The gain is exactly 1 while the hand is tracking content, full once it is throwing it, and a
/// smoothstep between the two: value and slope are continuous at both ends, so there is no step for a
/// hand to feel as it crosses either speed.
#[test]
fn the_precise_gain_ramps_without_a_step() {
    assert_eq!(precise_gain(0.0), 1.0);
    assert_eq!(precise_gain(GAIN_FLOOR), 1.0);
    assert_eq!(precise_gain(GAIN_CEIL), GAIN_MAX);
    assert_eq!(precise_gain(GAIN_CEIL * 4.0), GAIN_MAX);
    // Halfway across is half the gain, and the ends are flat to a rate of travel a hand cannot see.
    assert!((precise_gain((GAIN_FLOOR + GAIN_CEIL) * 0.5) - (1.0 + GAIN_MAX) * 0.5).abs() < 1e-5);
    let near_floor = precise_gain(GAIN_FLOOR + 1.0) - precise_gain(GAIN_FLOOR);
    let near_ceil = precise_gain(GAIN_CEIL) - precise_gain(GAIN_CEIL - 1.0);
    assert!(near_floor < 1e-3, "a step at the floor: {near_floor}");
    assert!(near_ceil < 1e-3, "a step at the ceiling: {near_ceil}");
    // Monotone: no speed is slower than a slower one.
    let mut previous = 0.0;
    for step in 0..=240 {
        let gain = precise_gain(step as f32 * 10.0);
        assert!(gain >= previous, "the gain fell at {} px/s", step * 10);
        previous = gain;
    }
}

/// A slow two-finger scroll is passed through untouched — the content sits under the finger — and a
/// fast one carries the full gain. The same conversion, decided by the speed the deltas measured.
#[test]
fn a_slow_precise_delta_is_passed_through_and_a_fast_one_is_gained() {
    let page = |bridge: &mut PointerBridge, px: f32| {
        let (dx, dy) = bridge.wheel_px(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, f64::from(px))),
            1.0,
            Some(0.008),
        );
        (dx, dy)
    };
    // 2 px every 8 ms is 250 px/s — a careful scroll, below the floor.
    let mut slow = PointerBridge::new();
    for _ in 0..40 {
        assert_eq!(page(&mut slow, -2.0), (0.0, -2.0));
    }
    // 20 px every 8 ms is 2500 px/s — a flick, past the ceiling.
    let mut fast = PointerBridge::new();
    let mut last = (0.0, 0.0);
    for _ in 0..40 {
        last = page(&mut fast, -20.0);
    }
    assert!(
        (last.1 + 20.0 * GAIN_MAX).abs() < 0.1,
        "a flick of 20 px arrived as {} px",
        last.1
    );
    // Below the floor the gain is exactly one, so a slow scroll is bit-for-bit the finger's distance.
    assert_eq!(page(&mut slow, -2.0), (0.0, -2.0));
}

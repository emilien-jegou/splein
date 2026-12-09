// Responsibility: Proof that both wheel deltas reach the engine in logical px, the space it lays out
// in — which one of them needs no conversion at all is the whole fact.

use super::{wheel_delta, LINES_TO_PX};
use winit::event::MouseScrollDelta;
use winit::dpi::PhysicalPosition;

/// A trackpad reports precise deltas that are already logical points. Dividing them by the display
/// factor is invisible at 1× and halves every scroll on a Retina display, which is why this is
/// asserted rather than assumed.
#[test]
fn a_precise_delta_passes_through() {
    let (dx, dy) = wheel_delta(MouseScrollDelta::PixelDelta(PhysicalPosition::new(7.0, -23.0)));
    assert_eq!((dx, dy), (7.0, -23.0));
}

/// A notched wheel reports lines, and a macOS notch is three of a 16 px line.
#[test]
fn a_line_delta_becomes_three_sixteen_px_lines() {
    let (dx, dy) = wheel_delta(MouseScrollDelta::LineDelta(1.0, -2.0));
    assert_eq!((dx, dy), (LINES_TO_PX, -2.0 * LINES_TO_PX));
    assert_eq!(LINES_TO_PX, 48.0);
}

/// An ended gesture carries no delta, and that is not a bug to be papered over: the phase is the
/// message. A zero delta has to survive the conversion so the phase can still be delivered.
#[test]
fn an_empty_delta_is_still_a_delta() {
    let (dx, dy) = wheel_delta(MouseScrollDelta::LineDelta(0.0, 0.0));
    assert_eq!((dx, dy), (0.0, 0.0));
}

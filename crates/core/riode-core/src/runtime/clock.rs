// Responsibility: The engine's one monotonically increasing notion of "now", for paint that is driven by time.

//! Time-driven *paint* — a caret's blink, and nothing else today — needs a clock that does not belong
//! to any component. A component could own an `Instant`, but then every leaf that paints a caret would
//! carry its own origin and two carets on screen would blink out of phase for no reason.
//!
//! So there is one process-wide origin and one accessor. It is monotonic, it never goes backwards, and
//! it is deliberately *not* the frame clock: a frame's `dt` is clamped and smoothed for motion, while
//! a blink has to be honest about wall time even across a stalled frame.

use std::sync::OnceLock;
use std::time::Instant;

/// Seconds elapsed since the process took its first reading.
///
/// The reading is taken lazily, so a headless test that never asks pays nothing. Frames are what make
/// these readings visible: a caret that must blink has to keep the pacer awake, which it does by
/// marking the scene unsettled (`PaintContext::and_settled(false)`).
pub fn now_secs() -> f32 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f32()
}

// Responsibility: How the draw probe drives the pointer — a click, a drag and a hover, in frames the
// engine actually runs.

//! The input half of the probe. Every gesture here is queued as a device would queue it and then
//! flushed by running real frames, because the thing under test *is* the frame that dispatches it: an
//! interaction asserted before its frame has run is a claim about nothing.
//!
//! Four steps to a drag, deliberately. A drag is a gesture, not a jump: the router recognises one when
//! the pointer has travelled past its slop, so a single move is a drag with one step and half the
//! ladder untested.

use riode::foundation::Point;
use riode::runtime::Engine;

/// How long to settle after a click: an event lands on the frame it is queued for, and the shape it
/// creates mounts on the drain after that.
pub const SETTLE: usize = 3;

/// Runs frames until the tree has settled.
pub fn settle(engine: &mut Engine) {
    for _ in 0..SETTLE {
        frame(engine);
    }
}

/// Runs exactly one frame, with a 60 Hz delta.
///
/// One at a time is the unit a question about *time* is asked in — "what does a hand held still at
/// the edge do between two pointer samples" is a question about frames, not about events.
pub fn frame(engine: &mut Engine) {
    engine.advance(1.0 / 60.0);
    engine.frame();
}

/// Clicks the centre of the box carrying `key`.
pub fn click(engine: &mut Engine, key: &str) {
    let rect = engine
        .absolute_rect(key)
        .unwrap_or_else(|| panic!("`{key}` is on screen"));
    let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    engine.queue_pointer_move(x, y);
    engine.queue_pointer_down(x, y);
    engine.queue_pointer_up(x, y);
    settle(engine);
}

/// Drags from `from` by `by`, in window pixels, in four steps — a drag is a gesture, not a jump.
pub fn drag(engine: &mut Engine, from: Point, by: (f32, f32)) {
    engine.queue_pointer_move(from.x, from.y);
    engine.queue_pointer_down(from.x, from.y);
    engine.advance(1.0 / 60.0);
    engine.frame();
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        engine.queue_pointer_move(from.x + by.0 * t, from.y + by.1 * t);
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    engine.queue_pointer_up(from.x + by.0, from.y + by.1);
    settle(engine);
}

/// Moves the pointer onto the centre of the box carrying `key`.
pub fn hover(engine: &mut Engine, key: &str) {
    let rect = engine
        .absolute_rect(key)
        .unwrap_or_else(|| panic!("`{key}` is on screen"));
    engine.queue_pointer_move(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    engine.advance(1.0 / 60.0);
    engine.frame();
}

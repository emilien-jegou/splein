// Responsibility: Tests for the input queue's wait — how long the oldest event sat before a frame took it.

use super::super::Engine;
use std::time::Duration;

/// An event queued before a frame and dispatched by it reports the time it waited.
///
/// This is the counter a click that "takes a second to register" is decided by, and the reason it
/// cannot be derived from `timings.input`: that span starts when the queue is already full, so a
/// click that waited for the frame to exist costs nothing inside it.
#[test]
#[ntest::timeout(30_000)]
fn a_queued_event_reports_how_long_it_waited() {
    let mut engine = Engine::headless(400, 300);
    engine.queue_pointer_down(50.0, 50.0);
    std::thread::sleep(Duration::from_millis(25));
    engine.advance(1.0 / 60.0);
    let report = engine.frame();
    let waited = report
        .diagnostics
        .input_wait
        .expect("a frame that dispatched a press waited for it");
    assert!(
        waited >= Duration::from_millis(20),
        "the press waited {waited:?}, and it sat at least 25 ms"
    );
}

/// The wait is the *oldest* pending event's, not the last one's.
///
/// A burst is one arrival as far as the user is concerned — the first move of sixty is what was
/// late — so a stamp taken from the newest event would understate every burst.
#[test]
#[ntest::timeout(30_000)]
fn a_burst_reports_its_oldest_arrival() {
    let mut engine = Engine::headless(400, 300);
    engine.queue_pointer_move(10.0, 10.0);
    std::thread::sleep(Duration::from_millis(25));
    for step in 0..8 {
        engine.queue_pointer_move(20.0 + step as f32, 10.0);
    }
    engine.advance(1.0 / 60.0);
    let report = engine.frame();
    let waited = report
        .diagnostics
        .input_wait
        .expect("the burst was dispatched");
    assert!(
        waited >= Duration::from_millis(20),
        "the burst reported {waited:?}; its oldest move sat 25 ms"
    );
}

/// A frame that dispatched nothing has no wait, and says so rather than reporting zero.
#[test]
#[ntest::timeout(30_000)]
fn a_settled_frame_has_no_wait() {
    let mut engine = Engine::headless(400, 300);
    engine.advance(1.0 / 60.0);
    let report = engine.frame();
    assert_eq!(
        report.diagnostics.input_wait, None,
        "nothing was queued, so there is no wait to report"
    );
}

/// The stamp is spent by the dispatch: the next frame does not inherit it.
///
/// A wait that was not cleared would be reported by every later frame, which turns one late click
/// into a permanent claim that input is late.
#[test]
#[ntest::timeout(30_000)]
fn a_wait_is_reported_once() {
    let mut engine = Engine::headless(400, 300);
    engine.queue_pointer_down(50.0, 50.0);
    std::thread::sleep(Duration::from_millis(10));
    engine.advance(1.0 / 60.0);
    let first = engine.frame();
    assert!(first.diagnostics.input_wait.is_some(), "the press waited");
    engine.advance(1.0 / 60.0);
    let second = engine.frame();
    assert_eq!(
        second.diagnostics.input_wait, None,
        "the second frame dispatched nothing"
    );
}

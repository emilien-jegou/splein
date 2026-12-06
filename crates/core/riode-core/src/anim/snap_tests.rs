// Responsibility: Tests — a declared label is a fraction, and a stopped wheel
// lands on the nearer one.

use std::cell::RefCell;
use std::rc::Rc;

use super::imports::*;
use super::ease::Ease;
use super::snap::nearest_label;
use super::timeline::TimelineHandle;
use super::timeline_seq::timeline;
use super::transition::Transition;

/// A one-second, two-beat timeline: `start` at 0.0 and `middle` at 0.5. Each
/// segment writes its own signal, so a test can say which segment spoke.
fn two_beats() -> (
    Rc<RefCell<ReactiveRuntime>>,
    TimelineHandle,
    Signal<f32>,
    Signal<f32>,
) {
    let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
    let cx = Cx::new(Rc::clone(&rt));
    let _guard = ambient_guard(&rt);
    let (handle, head, tail) = cx.enter_keyed("beat", || {
        let head = use_signal(0.0);
        let tail = use_signal(0.0);
        let write_head = head.clone();
        let write_tail = tail.clone();
        let handle = timeline()
            .label("start")
            .then(0.0, 50.0, Transition::ease(0.5, Ease::Linear), move |v| {
                write_head.set(v)
            })
            .label("middle")
            .then(50.0, 100.0, Transition::ease(0.5, Ease::Linear), move |v| {
                write_tail.set(v)
            })
            .play();
        (handle, head, tail)
    });
    (rt, handle, head, tail)
}

/// Ticks until the landing comes to rest, or fails the test with where it
/// stopped — a snap that never lands is the bug this file exists for.
fn settle(rt: &Rc<RefCell<ReactiveRuntime>>, handle: &TimelineHandle) -> f32 {
    let mut last = handle.progress();
    for _ in 0..600 {
        tick(rt, 1.0 / 60.0);
        let now = handle.progress();
        if now == last {
            return now;
        }
        last = now;
    }
    panic!("the landing never came to rest: {}", handle.progress());
}

#[test]
fn a_label_is_recorded_at_the_cursor_where_the_next_entry_would_start() {
    let (_rt, handle, _head, _tail) = two_beats();
    assert_eq!(
        handle.labels(),
        vec![("start".to_string(), 0.0), ("middle".to_string(), 0.5)],
        "labels are fractions of the total, not seconds"
    );
}

#[test]
fn a_stop_short_of_the_middle_lands_home() {
    let (rt, handle, head, _tail) = two_beats();
    handle.seek(0.2);
    handle.snap_to_nearest_label(0.25);
    assert_eq!(settle(&rt, &handle), 0.0, "0.2 is nearer `start` than `middle`");
    assert_eq!(head.get(), 0.0, "the landing commits the values it sought");
}

#[test]
fn a_stop_past_the_middle_lands_on_the_next_beat() {
    let (rt, handle, head, tail) = two_beats();
    handle.seek(0.4);
    handle.snap_to_nearest_label(0.25);
    assert_eq!(settle(&rt, &handle), 0.5, "0.4 is nearer `middle`");
    assert_eq!(head.get(), 50.0, "the first segment finished");
    assert_eq!(tail.get(), 50.0, "the second segment is just starting");
}

#[test]
fn a_named_beat_moves_and_an_unnamed_one_does_not() {
    let (_rt, handle, _head, _tail) = two_beats();
    handle.seek(0.1);
    assert!(!handle.snap_to_label("nope", 0.0), "no such label");
    assert_eq!(handle.progress(), 0.1, "a typo moves nothing");
    assert!(handle.snap_to_label("middle", 0.0), "`middle` exists");
    assert_eq!(handle.progress(), 0.5, "zero seconds jumps");
}

#[test]
fn the_nearest_label_is_the_shorter_distance() {
    let labels = vec![("a".to_string(), 0.0), ("b".to_string(), 0.5)];
    assert_eq!(nearest_label(&labels, 0.24), Some(0.0));
    assert_eq!(nearest_label(&labels, 0.26), Some(0.5));
    assert_eq!(nearest_label(&[], 0.5), None, "nothing to land on");
}

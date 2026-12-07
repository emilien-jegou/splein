// Responsibility: Tests for the target-first segment — the `from` it defers, and that the playhead
// it produces is the one the explicit `then` spelling produces.

mod target_tests {
    use super::super::imports::*;
    use super::super::segment::Segment;
    use super::super::timeline_seq::timeline;
    use super::super::transition::Transition;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    /// The target's `from` is read when the timeline *plays*, not when the segment is declared: a
    /// body that declares a segment and settles its value later still starts from where it is.
    #[test]
    #[ntest::timeout(30_000)]
    fn the_start_value_is_read_at_play_time() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let value = Signal::new(Rc::clone(&rt), 20.0);
        let builder = timeline().to(&value, 100.0, Transition::ease(0.1));
        // Declared already; the value moves before the clock starts.
        value.set(60.0);
        let handle = cx.enter_keyed("t", move || builder.play());
        handle.seek(0.5);
        // The midpoint of 60 → 100, not of 20 → 100.
        assert!(
            (value.get() - 80.0).abs() < 0.01,
            "play read the start from the target: {}",
            value.get()
        );
        handle.seek(1.0);
        assert!(
            (value.get() - 100.0).abs() < 0.01,
            "and lands on the target value"
        );
    }

    /// The target-first spelling and the explicit one put the playhead in the same place: `to` is a
    /// shorthand, not a second schedule.
    #[test]
    #[ntest::timeout(30_000)]
    fn the_target_first_playhead_matches_the_explicit_segment() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let shorthand_value = Signal::new(Rc::clone(&rt), 10.0);
        let explicit_value = Signal::new(Rc::clone(&rt), 10.0);
        let (shorthand, explicit) = cx.enter_keyed("t", move || {
            let shorthand = timeline()
                .to(&shorthand_value, 50.0, Transition::ease(0.4))
                .play();
            let explicit = timeline()
                .then(Segment::new(10.0, 50.0).ease(0.4), move |v| {
                    explicit_value.set(v);
                })
                .play();
            (shorthand, explicit)
        });
        for fraction in [0.25, 0.5, 0.75, 1.0] {
            shorthand.seek(fraction);
            explicit.seek(fraction);
            let a = shorthand_value.get();
            let b = explicit_value.get();
            assert!(
                (a - b).abs() < 0.05,
                "at {fraction}: target-first {a} against explicit {b}"
            );
        }
    }
}

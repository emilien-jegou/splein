// Responsibility: Tests for repeat-on-timeline — whole-timeline replays, endless loops, terminal seeks.

mod timeline_repeat_tests {
    use super::super::super::imports::*;
    use super::super::super::{Segment, TimelineHandle};
    use super::super::{animate, animate_with};
    use std::cell::RefCell;
    use std::rc::Rc;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    /// Frames of `dt` until the timeline reports finished (bounded).
    fn run(handle: &TimelineHandle, rt: &Rc<RefCell<ReactiveRuntime>>, dt: f32) {
        for _ in 0..600 {
            tick(rt, dt);
            if handle.is_finished() {
                return;
            }
        }
        panic!("timeline never finished");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_repeated_timeline_replays_whole_and_finishes_only_after_the_last_pass() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.enter_keyed("tl", || {
            animate_with(Segment::new(0.0, 1.0).ease(0.1), {
                let seen = Rc::clone(&seen);
                move |v| seen.borrow_mut().push(v)
            })
            .repeat(2)
        });
        run(&handle, &rt, 1.0 / 60.0);
        // Three passes = two wraps: each wrap drops the value from ~1 back
        // toward 0 mid-playback (a pass's first frame already advances past
        // 0, so the start value itself is never written).
        let seen = seen.borrow();
        let drops = seen
            .iter()
            .zip(seen.iter().skip(1))
            .filter(|(a, b)| **b < **a - 0.5)
            .count();
        assert_eq!(drops, 2, "repeat(2) wraps twice: {seen:?}");
        assert_eq!(*seen.last().expect("frames ran"), 1.0, "the last pass lands on the end");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn an_endless_repeat_keeps_playing_until_paused() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let handle = cx.enter_keyed("tl", || animate(0.0, 1.0, |_| {}).repeat_forever());
        for _ in 0..200 {
            tick(&rt, 1.0 / 60.0);
            assert!(!handle.is_finished(), "an endless repeat never reports finished");
        }
        handle.pause();
        assert!(handle.progress() < 1.0, "paused mid-loop, not at the end");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_manual_seek_to_the_end_never_spends_a_repeat() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let handle = cx.enter_keyed("tl", || animate(0.0, 1.0, |_| {}).repeat(5));
        handle.seek(1.0);
        assert!(handle.is_finished(), "seek(1.0) is terminal");
        assert_eq!(handle.progress(), 1.0);
    }

    /// A repeat delay holds the last frame between passes, so `repeat(2)` with a 200 ms gap is
    /// three 100 ms passes and two 200 ms holds — 700 ms, not 300 ms — and the hold is *between*
    /// passes: the value rests on 1.0 while the clock runs.
    #[test]
    #[ntest::timeout(30_000)]
    fn a_repeat_delay_rests_on_the_last_frame_between_passes() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.enter_keyed("tl", || {
            animate_with(Segment::new(0.0, 1.0).ease(0.1), {
                let seen = Rc::clone(&seen);
                move |v| seen.borrow_mut().push(v)
            })
            .repeat(2)
            .repeat_delay(0.2)
        });
        let mut elapsed = 0.0f32;
        for _ in 0..600 {
            tick(&rt, 1.0 / 60.0);
            elapsed += 1.0 / 60.0;
            if handle.is_finished() {
                break;
            }
        }
        assert!(handle.is_finished(), "the timeline finished");
        // 3 passes × 0.1 s + 2 holds × 0.2 s = 0.7 s, within a frame of the tick grid.
        assert!(
            (elapsed - 0.7).abs() < 0.05,
            "the gap is spent between passes, not inside one: finished at {elapsed}"
        );
        // The hold rests on the end value, so the frames parked at 1.0 are the gaps: two 200 ms
        // holds are ~24 frames at 60 Hz, where three 100 ms passes contribute one each.
        let seen = seen.borrow();
        let rested = seen.iter().filter(|value| **value > 0.999).count();
        assert!(
            rested >= 15,
            "the gaps hold the last frame, {rested} frames rested: {seen:?}"
        );
    }
}

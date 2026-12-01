// Single responsibility: Tests for the timeline object.

mod timeline_tests {
    use super::super::super::imports::*;
    use super::super::super::{Ease, TimelineHandle, Transition};
    use super::super::{animate, animate_with, scrub, timeline};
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
    fn then_chains_back_to_back_and_settles_on_the_last_target() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cells = Rc::new(RefCell::new((0.0, 0.0)));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .then(
                    0.0,
                    10.0,
                    Transition::ease(0.1, Ease::OutCubic),
                    {
                        let cells = Rc::clone(&cells);
                        move |v| cells.borrow_mut().0 = v
                    },
                )
                .then(
                    10.0,
                    0.0,
                    Transition::ease(0.1, Ease::OutCubic),
                    {
                        let cells = Rc::clone(&cells);
                        move |v| cells.borrow_mut().1 = v
                    },
                )
                .play()
        });
        run(&handle, &rt, 1.0 / 60.0);
        let (first, second) = *cells.borrow();
        assert_eq!(first, 10.0, "the first segment must have landed");
        assert_eq!(second, 0.0, "the second segment must have landed");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn seek_scrubs_deterministically_from_either_direction() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .at() .position(0.0)
                .from(0.0) .to(100.0)
                .transition(Transition::ease(1.0, Ease::Linear)) .write({
                        let cell = Rc::clone(&cell);
                        move |v| *cell.borrow_mut() = v
                    })
                .call() .play()
        });
        handle.pause();
        handle.seek(0.25);
        assert_eq!(*cell.borrow(), 25.0);
        handle.seek(0.5);
        assert_eq!(*cell.borrow(), 50.0);
    }

    #[test]
    fn seeking_to_end_marks_finished_and_seeking_back_clears_it() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let handle = cx.enter_keyed("seek-finish", || {
            animate_with(0.0, 1.0, Transition::ease(1.0, Ease::Linear), |_| {})
        });
        handle.pause();
        handle.seek(1.0);
        assert!(handle.is_finished());
        handle.seek(0.5);
        assert!(!handle.is_finished());
    }

    #[test]
    fn timeline_writes_can_read_the_handle_without_reentrant_borrow_panics() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let handle_slot: Rc<RefCell<Option<TimelineHandle>>> =
            Rc::new(RefCell::new(None));
        let handle = cx.enter_keyed("reentrant-write", || {
            timeline()
                .then(0.0, 1.0, Transition::ease(1.0, Ease::Linear), {
                    let handle_slot = Rc::clone(&handle_slot);
                    move |_| {
                        if let Some(handle) = handle_slot.borrow().as_ref() {
                            let _ = handle.progress();
                        }
                    }
                })
                .play()
        });
        *handle_slot.borrow_mut() = Some(handle.clone());
        handle.pause();
        handle.seek(0.5);
        assert_eq!(handle.progress(), 0.5);
    }

    #[test]
    fn total_time_preserves_reverse_rate_and_zero_pauses() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle = cx.enter_keyed("rate", || {
            timeline()
                .at() .position(0.0)
                .from(0.0) .to(1.0)
                .transition(Transition::ease(1.0, Ease::Linear)) .write({
                    let cell = Rc::clone(&cell);
                    move |value| *cell.borrow_mut() = value
                })
                .call() .play()
        });
        handle.seek(0.5);
        handle.total_time(-1.0);
        tick(&rt, 0.1);
        assert!((*cell.borrow() - 0.4).abs() < 0.001);

        handle.total_time(0.0);
        let held = *cell.borrow();
        tick(&rt, 0.1);
        assert_eq!(*cell.borrow(), held);
    }

    #[test]
    fn spring_keeps_advancing_after_its_sequencing_slot() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle = cx.enter_keyed("slow-spring", || {
            timeline()
                .at() .position(0.0)
                .from(0.0) .to(1.0)
                .transition(Transition::spring(crate::anim::Spring::new(4.0, 1.0, 1.0))) .write({
                        let cell = Rc::clone(&cell);
                        move |value| *cell.borrow_mut() = value
                    })
                .call() .play()
        });

        for _ in 0..60 {
            tick(&rt, 1.0 / 60.0);
        }
        assert!(!handle.is_finished());
        let after_slot = *cell.borrow();
        for _ in 0..60 {
            tick(&rt, 1.0 / 60.0);
        }
        assert!(*cell.borrow() > after_slot);
        run(&handle, &rt, 1.0 / 60.0);
        assert!((*cell.borrow() - 1.0).abs() < 0.002);
    }

    #[test]
    fn finished_timeline_can_reverse_after_its_ticker_retires() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle = cx.enter_keyed("reverse-after-finish", || {
            timeline()
                .at() .position(0.0)
                .from(0.0) .to(1.0)
                .transition(Transition::ease(0.1, Ease::Linear)) .write({
                    let cell = Rc::clone(&cell);
                    move |value| *cell.borrow_mut() = value
                })
                .call() .play()
        });
        run(&handle, &rt, 0.02);
        assert!(handle.is_finished());
        assert_eq!(*cell.borrow(), 1.0);

        handle.reverse();
        run(&handle, &rt, 0.02);
        assert!(handle.is_finished());
        assert_eq!(*cell.borrow(), 0.0);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn animate_is_a_one_step_timeline_awaitable_as_finished() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let handle = cx.enter_keyed("tl", || {
            animate(0.0, 42.0, {
                let cell = Rc::clone(&cell);
                move |v| *cell.borrow_mut() = v
            })
        });
        run(&handle, &rt, 1.0 / 60.0);
        assert_eq!(*cell.borrow(), 42.0);
        assert_eq!(handle.progress(), 1.0);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn scrub_seeks_the_timeline_to_the_progress_signal() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let (handle, progress, _binding) = cx.enter_keyed("tl", || {
            let handle = animate_with(0.0, 100.0, Transition::ease(0.3, Ease::Linear), {
                let cell = Rc::clone(&cell);
                move |v| *cell.borrow_mut() = v
            });
            let progress = use_signal(0.0);
            let binding = scrub(handle.clone(), progress);
            (handle, progress, binding)
        });
        assert_eq!(handle.progress(), 0.0, "scrub pauses the playhead");
        progress.set(0.5);
        tick(&rt, 1.0 / 60.0);
        assert_eq!(*cell.borrow(), 50.0, "the scroll fraction owns the cursor");
        progress.set(2.0);
        tick(&rt, 1.0 / 60.0);
        assert_eq!(*cell.borrow(), 100.0, "clamped at the end");
        progress.set(-1.0);
        tick(&rt, 1.0 / 60.0);
        assert_eq!(*cell.borrow(), 0.0, "clamped at the start");
    }
}

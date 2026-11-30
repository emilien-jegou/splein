// Single responsibility: Tests for the timeline object.

mod timeline_tests {
    use crate::anim::timeline::TimelineHandle;
    use crate::anim::ease::Ease;
    use crate::anim::timeline_seq::{animate, animate_with, scrub, timeline};
    use crate::reactive::use_signal;
    use crate::anim::transition::Transition;
    use crate::reactive::ambient_guard;
    use crate::reactive::hooks::Cx;
    use crate::reactive::runtime::tick;
    use crate::reactive::ReactiveRuntime;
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
                .at(
                    0.0,
                    0.0,
                    100.0,
                    Transition::ease(1.0, Ease::Linear),
                    {
                        let cell = Rc::clone(&cell);
                        move |v| *cell.borrow_mut() = v
                    },
                )
                .play()
        });
        handle.pause();
        handle.seek(0.25);
        assert_eq!(*cell.borrow(), 25.0);
        handle.seek(0.5);
        assert_eq!(*cell.borrow(), 50.0);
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

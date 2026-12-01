// Single responsibility: Tests for the stagger value and its placement in the timeline builder.

mod stagger_tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::super::super::imports::*;
    use super::super::super::{Ease, Stagger, StaggerFrom, Transition};
    use super::super::timeline;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn offsets_count_from_the_chosen_end() {
        let forward = Stagger::new(3, 0.1);
        assert_close(forward.offset(0), 0.0);
        assert_close(forward.offset(1), 0.1);
        assert_close(forward.offset(2), 0.2);

        let backward = Stagger::new(3, 0.1).starting_from(StaggerFrom::Last);
        assert_close(backward.offset(0), 0.2);
        assert_close(backward.offset(2), 0.0);

        let centred = Stagger::new(3, 0.1).starting_from(StaggerFrom::Center);
        assert_close(centred.offset(0), 0.1);
        assert_close(centred.offset(1), 0.0);
        assert_close(centred.offset(2), 0.1);
    }

    #[test]
    fn a_run_of_no_items_has_no_offsets() {
        assert_close(Stagger::new(0, 0.1).offset(0), 0.0);
    }

    #[test]
    fn even_centering_starts_at_a_real_item_and_bad_delays_are_zeroed() {
        let centred = Stagger::new(2, 0.2).starting_from(StaggerFrom::Center);
        assert_close(centred.offset(0), 0.0);
        assert_close(centred.offset(1), 0.2);
        assert_close(Stagger::new(3, -1.0).offset(2), 0.0);
        assert_close(Stagger::new(3, f32::NAN).offset(2), 0.0);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn entries_are_spaced_by_the_delay_and_land_in_order() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let values = Rc::new(RefCell::new([0.0; 3]));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .stagger()
                .stagger(Stagger::new(3, 0.5))
                .from(0.0)
                .to(1.0)
                .transition(Transition::ease(0.5, Ease::Linear))
                .write({
                        let values = Rc::clone(&values);
                        move |index, v| values.borrow_mut()[index] = v
                    })
                .call()
                .play()
        });
        handle.pause();
        // Three 0.5 s entries half a second apart total 1.5 s. At 0.5 s the
        // first has landed and the other two have not started.
        handle.seek(0.5 / 1.5);
        let now = *values.borrow();
        assert_close(now[0], 1.0);
        assert_close(now[1], 0.0);
        assert_close(now[2], 0.0);
        handle.seek(1.0 / 1.5);
        let now = *values.borrow();
        assert_close(now[0], 1.0);
        assert_close(now[1], 1.0);
        assert_close(now[2], 0.0);
        handle.seek(1.0);
        let now = *values.borrow();
        assert_close(now[0], 1.0);
        assert_close(now[1], 1.0);
        assert_close(now[2], 1.0);
    }
}

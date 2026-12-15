// Single responsibility: Tests for the stagger value and its placement in the timeline builder.

mod stagger_tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::super::super::imports::*;
    use super::super::super::{Segment, Stagger, StaggerFrom};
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
                .segment(Segment::new(0.0, 1.0).ease(0.5))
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

    #[test]
    fn a_grid_measures_rings_not_indices() {
        let grid = Stagger::grid()
            .rows(3)
            .cols(4)
            .delay(0.05)
            .from(StaggerFrom::First)
            .call();
        assert_eq!(grid.count(), 12);
        assert_close(grid.offset(0), 0.0);
        assert_close(grid.offset(1), 0.05);
        assert_close(grid.offset(3), 0.15);
        // The second row starts under the first: a ring, not a running index.
        assert_close(grid.offset(4), 0.05);
        assert_close(grid.offset(5), 0.05);
        assert_close(grid.offset(8), 0.10);
        // (2, 3) is three rings out on the column axis, which is the larger.
        assert_close(grid.offset(11), 0.15);
    }

    #[test]
    fn a_grid_counts_from_the_centre_or_the_far_corner() {
        let centred = Stagger::grid()
            .rows(3)
            .cols(4)
            .delay(0.05)
            .from(StaggerFrom::Center)
            .call();
        // Anchor cell (1, 1).
        assert_close(centred.offset(5), 0.0);
        assert_close(centred.offset(0), 0.05);
        assert_close(centred.offset(11), 0.10);
        assert_close(centred.offset(2), 0.05);

        let backwards = Stagger::grid()
            .rows(3)
            .cols(4)
            .delay(0.05)
            .from(StaggerFrom::Last)
            .call();
        assert_close(backwards.offset(11), 0.0);
        assert_close(backwards.offset(10), 0.05);
        assert_close(backwards.offset(0), 0.15);
    }

    #[test]
    fn a_grid_with_one_side_is_a_run() {
        let row = Stagger::grid()
            .rows(0)
            .cols(4)
            .delay(0.1)
            .from(StaggerFrom::First)
            .call();
        assert_eq!(row.count(), 4);
        assert_close(row.offset(3), 0.3);
        let column = Stagger::grid()
            .rows(3)
            .cols(0)
            .delay(0.1)
            .from(StaggerFrom::First)
            .call();
        assert_eq!(column.count(), 3);
        assert_close(column.offset(2), 0.2);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_per_item_target_is_computed_when_the_timeline_plays() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let values = Rc::new(RefCell::new([0.0; 3]));
        let calls = Rc::new(RefCell::new(0usize));
        let handle = cx.enter_keyed("tl", || {
            let counted = Rc::clone(&calls);
            let declared = timeline()
                .stagger()
                .stagger(Stagger::new(3, 0.0))
                .segment(
                    Segment::each(0.0, move |index| {
                        *counted.borrow_mut() += 1;
                        (index as f32 + 1.0) * 10.0
                    })
                    .ease(0.5),
                )
                .write({
                    let values = Rc::clone(&values);
                    move |index, v| values.borrow_mut()[index] = v
                });
            assert_eq!(*calls.borrow(), 0, "declaring a run computes nothing");
            declared.call().play()
        });
        assert_eq!(*calls.borrow(), 3, "playing computes one target per item");
        handle.pause();
        handle.seek(1.0);
        let now = *values.borrow();
        assert_close(now[0], 10.0);
        assert_close(now[1], 20.0);
        assert_close(now[2], 30.0);
    }
}

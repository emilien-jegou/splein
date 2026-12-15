// Responsibility: Tests for keyframes — segment layout, per-leg easing, refusal by name.

mod keyframes_tests {
    use super::super::imports::*;
    use super::super::timeline;
    use super::super::Ease;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    #[test]
    fn a_keyframe_list_lands_one_segment_per_leg() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .keyframes()
                .position(0.0)
                .span(0.3)
                .write({
                    let seen = Rc::clone(&seen);
                    move |v| seen.borrow_mut().push(v)
                })
                .points(&[
                    (0.0, 0.0, Ease::Linear),
                    (0.5, 0.8, Ease::OutCubic),
                    (1.0, 1.0, Ease::Linear),
                ])
                .call()
                .play()
        });
        handle.seek(1.0);
        let seen = seen.borrow();
        assert_eq!(
            *seen.last().expect("the seek committed"),
            1.0,
            "the landing value wins"
        );
        // A seek commits each leg AT the cursor: leg one at its landing
        // value, leg two at the final one.
        assert_eq!(seen.len(), 2, "one commit per leg at the end");
        assert!(
            seen.iter().any(|v| (*v - 0.8).abs() < 0.01),
            "the mid keyframe's value landed: {seen:?}"
        );
    }

    #[test]
    fn a_mid_keyframe_value_is_visited_in_order() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.enter_keyed("tl", || {
            timeline()
                .keyframes()
                .position(0.0)
                .span(0.3)
                .write({
                    let seen = Rc::clone(&seen);
                    move |v| seen.borrow_mut().push(v)
                })
                .points(&[
                    (0.0, 0.0, Ease::Linear),
                    (0.5, 2.0, Ease::Linear),
                    (1.0, 1.0, Ease::Linear),
                ])
                .call()
                .play()
        });
        handle.seek(0.5);
        assert!(
            seen.borrow().iter().any(|v| (*v - 2.0).abs() < 0.01),
            "the middle keyframe's value is visited: {seen:?}"
        );
        handle.seek(1.0);
        assert_eq!(*seen.borrow().last().expect("committed"), 1.0);
    }

    #[test]
    #[should_panic(expected = "at or before the previous point")]
    fn a_backwards_leg_is_refused_by_name() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        cx.enter_keyed("tl", || {
            timeline()
                .keyframes()
                .position(0.0)
                .span(0.3)
                .write(|_| {})
                .points(&[
                    (0.0, 0.0, Ease::Linear),
                    (0.6, 1.0, Ease::Linear),
                    (0.6, 2.0, Ease::Linear),
                ])
                .call()
        });
    }
}

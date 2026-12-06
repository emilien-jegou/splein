// Responsibility: Tests for the gated follower — which gate wins, where a deactivated chain rests,
// and that `bind` animates rather than snapping.

#[cfg(test)]
mod gate_tests {
    use super::super::imports::{Cx, ReactiveRuntime, Signal, tick};
    use super::super::imports::ambient_guard;
    use super::super::Transition;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The resolution rule, read straight off the prop: gates are tried last-first, and with
    /// none active the chain rests on the value it was opened with.
    #[test]
    fn the_last_active_gate_wins_and_nothing_active_rests_on_the_fallback() {
        let first = Rc::new(std::cell::Cell::new(false));
        let second = Rc::new(std::cell::Cell::new(false));

        let (a, b) = (Rc::clone(&first), Rc::clone(&second));
        let value = Transition::snappy()
            .gates(1.0)
            .gate(move || a.get(), 2.0)
            .gate(move || b.get(), 3.0)
            // Outside a component body there is no slot to recall, so the chain degrades to
            // the plain resolved target — no animation, which is what a bare value would be.
            .bind();

        assert_eq!(value.evaluate(), 1.0);
        first.set(true);
        assert_eq!(value.evaluate(), 2.0);
        second.set(true);
        assert_eq!(value.evaluate(), 3.0);
        second.set(false);
        assert_eq!(value.evaluate(), 2.0);
        first.set(false);
        assert_eq!(value.evaluate(), 1.0);
    }

    /// The fallback may itself be live: a chain opened on a signal's value is what a box that
    /// has an ordinary `x` *and* conditional assignments needs.
    #[test]
    fn the_fallback_reads_the_prop_it_was_opened_with() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let resting = Signal::new(Rc::clone(&runtime), 12.0);
        let open = Rc::new(std::cell::Cell::new(true));

        let flag = Rc::clone(&open);
        let value = Transition::snappy()
            .gates(resting)
            .gate(move || flag.get(), 40.0)
            .bind();

        assert_eq!(value.evaluate(), 40.0);
        open.set(false);
        assert_eq!(value.evaluate(), 12.0);
        resting.set(24.0);
        assert_eq!(value.evaluate(), 24.0);
    }

    /// Inside a hook scope the chain claims a slot and animates: the first frame after a gate
    /// opens is a value on its way, not the target.
    #[test]
    fn a_gated_follower_glides_toward_the_gate_it_binds() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let _ambient = ambient_guard(&runtime);
        let active = Signal::new(Rc::clone(&runtime), false);
        let cx = Cx::new(Rc::clone(&runtime));

        let x = cx.enter_keyed("gated-follower", || {
            Transition::snappy()
                .gates(0.0)
                .gate(move || active.get(), 100.0)
                .bind()
        });

        for _ in 0..120 {
            tick(&runtime, 1.0 / 120.0);
        }
        assert!(x.evaluate() < 1.0, "rests on the fallback: {}", x.evaluate());

        active.set(true);
        tick(&runtime, 1.0 / 120.0);
        let first = x.evaluate();
        assert!(
            first > 0.0 && first < 100.0,
            "the first frame is in flight, not the target: {first}"
        );

        for _ in 0..240 {
            tick(&runtime, 1.0 / 120.0);
        }
        assert!((x.evaluate() - 100.0).abs() < 0.5, "settles: {}", x.evaluate());
    }
}

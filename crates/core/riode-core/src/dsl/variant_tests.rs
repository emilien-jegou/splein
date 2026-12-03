// Single responsibility: Tests for the `use_variants` hook — a named-state
// machine recalled across rebuilds, bound to a state signal.

#[cfg(test)]
mod variant_tests {
    use super::super::variant::use_variants;
    use super::super::imports::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    #[ntest::timeout(30_000)]
    fn a_state_signal_switch_activates_the_named_variant() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _guard = ambient_guard(&rt);
        let x = Rc::new(RefCell::new(0.0));
        let (state, _machine) = cx.enter_keyed("chip", || {
            let state = use_signal("rest");
            let x = Rc::clone(&x);
            let machine = use_variants(state.clone(), [(
                "go",
                move || {
                    timeline()
                        .then(0.0, 12.0, Transition::ease(0.1, Ease::Linear), {
                            let x = Rc::clone(&x);
                            move |v| *x.borrow_mut() = v
                        })
                        }
            )]);
            (state, machine)
        });

        state.set("go");
        crate::reactive::tick(&rt, 1.0 / 60.0);
        for _ in 0..30 {
            crate::reactive::tick(&rt, 1.0 / 60.0);
        }
        assert_eq!(*x.borrow(), 12.0, "the variant played through");

        // Back to a name with no entry: the machine deactivates.
        state.set("rest");
        assert!(!_machine.is_active(), "the unknown name deactivates");
    }
}

// Single responsibility: Tests for the use_observer hook — one channel over global input.

#[cfg(test)]
mod observer_tests {
    use crate::dsl::observer::use_observer;
    use crate::reactive::ambient_guard;
    use crate::reactive::hooks::Cx;
    use crate::reactive::ReactiveRuntime;
    use crate::runtime::Engine;
    use std::rc::Rc;

    #[test]
    #[ntest::timeout(30_000)]
    fn a_pointer_press_reaches_the_observer() {
        // Engine FIRST: it records itself as the ambient runtime, and the
        // hook below resolves that same runtime to register on.
        let mut engine = Engine::headless(400, 300);
        let rt = engine.runtime();
        let _ambient = ambient_guard(&rt);
        let cx = Cx::new(Rc::clone(&rt));
        let downs = Rc::new(std::cell::Cell::new(0u32));
        let counter = Rc::clone(&downs);
        let _handle = cx.enter_keyed("obs", move || {
            use_observer(move |o| o.on_down(move || counter.set(counter.get() + 1)))
        });
        engine.queue_pointer_down(50.0, 50.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(downs.get(), 1, "the press reached the global observer");
    }
}

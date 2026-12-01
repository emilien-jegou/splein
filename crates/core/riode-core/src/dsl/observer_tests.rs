// Single responsibility: Tests for the use_observer hook — one channel over global input.

#[cfg(test)]
mod observer_tests {
    use super::super::observer::use_observer;
    use super::super::imports::ambient_guard;
    use super::super::imports::Cx;
    
    use super::super::imports::Engine;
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

    #[test]
    #[ntest::timeout(30_000)]
    fn observer_can_write_a_signal_during_pointer_dispatch() {
        let mut engine = Engine::headless(400, 300);
        let runtime = engine.runtime();
        let _ambient = ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));
        let value = crate::reactive::Signal::new(Rc::clone(&runtime), 0);
        let callback_value = value;
        let _handle = cx.enter_keyed("signal-observer", move || {
            use_observer(move |observer| {
                observer.on_down(move || callback_value.set(callback_value.get() + 1))
            })
        });

        engine.queue_pointer_down(50.0, 50.0);
        engine.advance(1.0 / 60.0);
        engine.frame();

        assert_eq!(value.get(), 1);
    }

    #[test]
    fn observer_handles_can_be_stopped_out_of_registration_order() {
        let engine = Engine::headless(400, 300);
        let rt = engine.runtime();
        let _ambient = ambient_guard(&rt);
        let cx = Cx::new(Rc::clone(&rt));
        let first = cx.enter_keyed("first-observer", || use_observer(|o| o.on_down(|| {})));
        let second = cx.enter_keyed("second-observer", || use_observer(|o| o.on_down(|| {})));

        first.stop();
        second.stop();
        assert!(rt.borrow().global_observers.is_empty());
    }
}

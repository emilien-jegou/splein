// Responsibility: One `on:` prop per event, and the handler's return type deciding whether the
// event reaches the ancestor that also listens.

//! The `_handled` twins are gone: `on:pointer-down` takes any closure whose return type converts
//! into `Propagation`, so `move |e| { log(e); }` bubbles (a `()` return is `Bubble`) and
//! `move |e| Propagation::Stop` stops the walk. This probe pins both halves at the real router:
//! the two handlers are the same attribute, and the only difference is what the closure returns.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::input::{PointerEvent, Propagation};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Mounts `build`, then presses once inside the innermost box.
    fn mounted(build: impl FnOnce() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("probe", build);
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_move(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_down(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine
    }

    /// A handler that returns nothing is the ordinary case: both boxes see the press.
    #[test]
    fn a_handler_that_returns_nothing_bubbles() {
        let outer = Rc::new(std::cell::Cell::new(0));
        let inner = Rc::new(std::cell::Cell::new(0));
        let (a, b) = (Rc::clone(&outer), Rc::clone(&inner));
        let _engine = mounted(move || {
            view! {
                <g w=180.0 h=80.0 on:pointer-down={move |_: &PointerEvent| a.set(a.get() + 1)}>
                    <g w=120.0 h=60.0 on:pointer-down={move |_: &PointerEvent| b.set(b.get() + 1)} />
                </g>
            }
            .into_element()
        });

        assert_eq!(inner.get(), 1, "the inner handler ran");
        assert_eq!(outer.get(), 1, "and the press reached its ancestor");
    }

    /// The same prop, one word different in the closure: `Stop` ends the walk.
    #[test]
    fn a_handler_that_returns_stop_keeps_the_event_from_its_ancestor() {
        let outer = Rc::new(std::cell::Cell::new(0));
        let inner = Rc::new(std::cell::Cell::new(0));
        let (a, b) = (Rc::clone(&outer), Rc::clone(&inner));
        let _engine = mounted(move || {
            view! {
                <g w=180.0 h=80.0 on:pointer-down={move |_: &PointerEvent| a.set(a.get() + 1)}>
                    <g
                        w=120.0
                        h=60.0
                        on:pointer-down={move |_: &PointerEvent| {
                            b.set(b.get() + 1);
                            Propagation::Stop
                        }}
                    />
                </g>
            }
            .into_element()
        });

        assert_eq!(inner.get(), 1, "the inner handler ran");
        assert_eq!(outer.get(), 0, "and the press stopped there");
    }
}

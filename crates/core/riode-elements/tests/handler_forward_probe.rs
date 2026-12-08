// Responsibility: A stored handler reaches an `on:` slot as the closure `callback()` makes, on an
// element and across a component boundary — and an absent member forwards a closure that bubbles.

//! An `on:` slot takes a closure, so a `Handler` is forwarded by calling it. `Callback::callback` is
//! that call: it covers one handler and an `Option` of one, it keeps the stored handler's own
//! `Propagation`, and — because it borrows — the record can still be read afterwards.
//!
//! The second promise is the one a forwarding component depends on: a member the caller left empty
//! must not become a swallowed event. Absent forwards `Handler::default()`, whose answer is
//! `Bubble`, so the press keeps walking to whoever does listen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::input::event::PointerEvent;
use riode_core::input::Callback;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_elements_macros::{view, Props};
use riode_macros::component;

mod probe {
    use super::*;

    /// The record a component takes whole: one member per event it forwards.
    #[derive(Props)]
    #[props(default_namespace = "on")]
    pub struct Listener {
        pub pointer_down: Option<riode_core::input::Handler<PointerEvent>>,
    }

    /// Forwards whatever the caller declared, and nothing when it declared nothing.
    #[component]
    pub fn Chip(#[expand] on: Listener) -> impl IntoElement {
        view! { <g w=180.0 h=80.0 on:pointer-down={on.pointer_down.callback()} /> }
    }

    /// Presses at one point and steps the engine so the router runs.
    fn press(engine: &mut Engine, x: f32, y: f32) {
        engine.queue_pointer_move(x, y);
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.queue_pointer_down(x, y);
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    fn mounted(build: impl FnOnce() -> Element) -> Engine {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("probe", build);
        let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 100);
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        press(&mut engine, 10.0, 10.0);
        engine
    }

    /// A handler the caller declared arrives at the element the component forwarded it to.
    #[test]
    fn a_forwarded_handler_fires() {
        let presses = Rc::new(Cell::new(0));
        let counter = Rc::clone(&presses);
        let _engine = mounted(move || {
            let counter = Rc::clone(&counter);
            view! {
                <Chip on:pointer-down={move |_e: &PointerEvent| counter.set(counter.get() + 1)} />
            }
            .into_element()
        });

        assert_eq!(presses.get(), 1, "`callback()` carried the caller's handler");
    }

    /// A member the caller left empty forwards a closure that bubbles: the press keeps walking.
    #[test]
    fn an_absent_member_bubbles() {
        let presses = Rc::new(Cell::new(0));
        let outer = Rc::clone(&presses);
        let _engine = mounted(move || {
            let outer = Rc::clone(&outer);
            view! {
                <g on:pointer-down={move |_e: &PointerEvent| outer.set(outer.get() + 1)}>
                    <Chip />
                </g>
            }
            .into_element()
        });

        assert_eq!(presses.get(), 1, "an empty member did not stop the walk");
    }

    /// The stored handler's own answer survives the forward: it stops the walk it was called from.
    #[test]
    fn a_stopping_handler_still_stops() {
        let outer_presses = Rc::new(Cell::new(0));
        let outer = Rc::clone(&outer_presses);
        let _engine = mounted(move || {
            let outer = Rc::clone(&outer);
            let stopper = riode_core::input::Handler::new(|_e: &PointerEvent| {
                riode_core::input::Propagation::Stop
            });
            view! {
                <g on:pointer-down={move |_e: &PointerEvent| outer.set(outer.get() + 1)}>
                    <Chip on:pointer-down={stopper.callback()} />
                </g>
            }
            .into_element()
        });

        assert_eq!(outer_presses.get(), 0, "`Propagation::Stop` survived `callback()`");
    }
}

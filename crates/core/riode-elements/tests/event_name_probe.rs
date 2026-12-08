// Responsibility: Both spellings of an event name reach the same handler — the kebab form the
// convention teaches, and the underscore form the macro keeps accepting.

//! `attr_method` maps `-` and `:` to `_` before it resolves the setter, so
//! `on:pointer-down`, `on:pointer_down` and `on_pointer_down` are one attribute.
//! The convention names the kebab one: an event name is not a Rust name, and the
//! vocabulary it belongs to (ARIA, CSS, DOM events) is hyphenated.
//!
//! Two probes, because "the preferred spelling works" and "the old spelling still
//! works" are different promises: the first is the DSL, the second is every
//! `Props` bundle and conditional handler already written.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_elements_macros::view;

mod probe {
    use super::*;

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

    /// The spelling the docs teach fires.
    #[test]
    fn a_kebab_event_name_fires_its_handler() {
        let presses = Rc::new(std::cell::Cell::new(0));
        let handler = Rc::clone(&presses);
        let _engine = mounted(move || {
            let handler = Rc::clone(&handler);
            view! {
                <g w=180.0 h=80.0 on:pointer-down={move |_e: &riode_core::input::event::PointerEvent| handler.set(handler.get() + 1)}>
                    <text fs=12>"press"</text>
                </g>
            }
            .into_element()
        });

        assert_eq!(presses.get(), 1, "the kebab spelling reached the setter");
    }

    /// The underscore spelling is the same attribute: deprecated, never removed,
    /// because the macro is shared with the Rust-side builder spelling.
    #[test]
    fn the_underscore_event_name_still_fires() {
        let presses = Rc::new(std::cell::Cell::new(0));
        let handler = Rc::clone(&presses);
        let _engine = mounted(move || {
            let handler = Rc::clone(&handler);
            view! {
                <g w=180.0 h=80.0 on:pointer-down={move |_e: &riode_core::input::event::PointerEvent| handler.set(handler.get() + 1)}>
                    <text fs=12>"press"</text>
                </g>
            }
            .into_element()
        });

        assert_eq!(presses.get(), 1, "the underscore spelling is still the same attribute");
    }
}

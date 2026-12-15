// Responsibility: An event name is written kebab and only kebab — `on:pointer-down` reaches its
// handler, and the three other spellings are refused by name, at compile time, with the fix in the
// message.

//! `attr_method` maps `-` and `:` to `_` before it resolves the setter, so the *builder* spelling
//! (`element.on_pointer_down(…)`) is Rust's own and needs no rule. The `view!` grammar is stricter,
//! because an attribute name a reader can misspell is a name with two spellings: an event is a member
//! of the `on` namespace, written kebab, and each other form is refused with the spelling to use —
//!
//! ```text
//! view!: `on:pointer_down` is not a member spelling: a namespace member is kebab — write `on:pointer-down`
//! view!: `on-pointer-down` is not an attribute spelling: an event is a member of the `on` namespace — write `on:pointer-down`
//! view!: `on_pointer_down` is not an attribute spelling: an attribute is kebab — write `on:pointer-down`
//! ```
//!
//! Those three are compile errors, so they cannot be asserted from inside a passing test — this file
//! pins the half that can run (the accepted form fires) and states the other half as the rule above.
//! A later pass that keeps an old spelling alive would have to delete the refusals, and the three
//! messages are here to be checked against.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives_macros::view;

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
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        press(&mut engine, 10.0, 10.0);
        engine
    }

    /// The spelling the grammar accepts fires its handler.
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
}

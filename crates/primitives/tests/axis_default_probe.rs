// Responsibility: Proof that a declared axis can state the value it reads before a body publishes one.

//! `Axis::get` refuses an unbound axis by name, its type and the `expose!` line to add — an honest
//! refusal, but a component that cannot publish in every path had no way to answer at all. A
//! declaration can now state it: `#[axe(default = …)]` on the group field, which is where the axis
//! is declared, so the fallback lives with the type instead of at every read site (`get_or`).

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct PanelAxes {
        /// Nothing publishes it in the built list, so the declaration is the only answer.
        #[axe(default = 0.25)]
        progress: f32,
        open: bool,
    }

    /// The body reads what it declared: no `get_or`, no branch that has to invent a fallback.
    #[component]
    fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
        let height = axes.progress().get() * 100.0 + 10.0;
        view! {
            <g key={"panel"} @=axes w=100.0 h={height} />
        }
    }

    #[component]
    fn Sheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Panel />
            </g>
        }
    }

    #[test]
    fn a_declaration_can_state_the_value_it_reads() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("sheet", || SheetProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            engine
                .rect("panel")
                .expect("the panel box is laid out")
                .height,
            35.0,
            "`0.25 * 100 + 10` from the declaration's own default"
        );
    }

    #[test]
    fn the_default_is_what_the_accessor_reads() {
        assert_eq!(PanelAxes::default().progress().get(), 0.25);
    }

    /// The other half of the contract: no default and no source still fails, and the message names
    /// the line that would fix it — a `false` here would be a plausible lie.
    #[axes]
    pub struct BareAxes {
        progress: f32,
    }

    /// Asserted on the accessor rather than through a body: a component body runs inside the panic
    /// boundary, which files the incident and builds a blank element, so the refusal would never be
    /// visible as a panic from there.
    #[test]
    #[should_panic(expected = "has no value of type")]
    fn an_axis_with_no_source_and_no_default_still_refuses() {
        let _ = BareAxes::default().progress().get();
    }
}

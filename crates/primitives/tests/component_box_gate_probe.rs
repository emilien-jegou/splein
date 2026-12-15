// Responsibility: Proof that `if @axis { w=… }` on a component tag reaches the component's box.

//! A component tag's arms are applied *on top of* the box the body built, which is why the arm
//! cannot be a `Prop::when` over the surface slot: an inactive branch still has to produce a width,
//! and that width would silently override the `w` the body wrote. The arm instead carries a gate
//! that states a value while it holds and states nothing at all while it does not, so a closed arm
//! leaves the body's own `w` standing — and the box re-lays-out per frame, not at build.
//!
//! A *mode* (`absolute`) is the same statement with one difference: there is no value that states
//! nothing, so its slot is `Prop<Option<Position>>` and an inert arm contributes `None` rather than a
//! fabricated `Flow` that would overwrite the mode the body wrote.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct PanelAxes {
        open: bool,
    }

    /// The box is the component's own: it states `w=100.0`, and the call site cannot see it.
    #[component]
    fn Panel(#[axe(group)] axes: PanelAxes) -> impl IntoElement {
        let open = use_signal(false);
        expose!(open = open);
        let toggle = open;
        view! {
            <g
                key={"panel"}
                @=axes

                w=100.0
                h=40.0
                fill=0x333333
                on:click={move |_| toggle.toggle()}
            />
        }
    }

    /// A host box: the engine's root is laid out with the window's own tight constraints, so the
    /// box whose width the arm drives has to sit inside one.
    #[component]
    fn Sheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Panel if @open { w=320.0 } />
            </g>
        }
    }

    #[test]
    fn a_component_tag_arm_states_a_mode_and_withdraws_it() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("sheet", || ModeSheetProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let mode = |engine: &Engine| {
            engine.with_arena(|arena, _root| {
                arena
                    .node_for_key(&riode_core::foundation::Key::from("panel"))
                    .map(|id| arena.get(id).style.position)
            })
        };
        assert_eq!(
            mode(&engine),
            Some(riode_core::foundation::Position::Flow),
            "the body's own mode while the arm is inert"
        );

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            mode(&engine),
            Some(riode_core::foundation::Position::Absolute),
            "`if @open {{ absolute }}` reached the box"
        );

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            mode(&engine),
            Some(riode_core::foundation::Position::Flow),
            "an inert arm states no mode at all"
        );
    }

    #[component]
    fn ModeSheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Panel if @open { absolute } />
            </g>
        }
    }

    #[test]
    fn a_component_tag_arm_reaches_the_box() {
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
        let width = |engine: &Engine| {
            engine
                .rect("panel")
                .expect("the panel box is laid out")
                .width
        };
        assert_eq!(
            width(&engine),
            100.0,
            "the body's own `w` while the arm is inert"
        );

        // The press toggles the panel's own signal, which its `open` axis exposes; the caller's arm
        // resolves on that axis, so the box takes the arm's width without the caller rebuilding.
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            width(&engine),
            320.0,
            "`if @open {{ w=320 }}` reached the box"
        );

        // And it lets go: the arm's statement is not sticky, so the body's own `w` comes back.
        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(width(&engine), 100.0, "an inert arm states nothing at all");
    }
}

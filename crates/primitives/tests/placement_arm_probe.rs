// Responsibility: Proof that `position`/`absolute`/`anchor`/`aspect_ratio` carry an arm on an element.

//! The placement family is the flow family's sibling one group over: the fields sit on
//! `PlacementOverrides` as one `Prop` each, the snapshot resolves them over the static base, and the
//! layout drain re-resolves that snapshot. An anchor forces `absolute` in the fold rather than in each
//! setter, so a plain write and an arm cannot disagree about it — which is what this probe pins.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Anchor, Key, Position};
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct PinAxes {
        pinned: bool,
    }

    #[component]
    fn Pin(#[axe(group)] axes: PinAxes) -> impl IntoElement {
        let pinned = use_signal(false);
        expose!(pinned = pinned);
        let toggle = pinned;
        view! {
            <col
                key={"pin"}
                @=axes

                if @pinned { anchor=Anchor::Center }
                w=300.0
                h=200.0
                on:click={move |_| toggle.toggle()}
            >
                <g key={"sibling"} w=40.0 h=20.0 />
            </col>
        }
    }

    #[component]
    fn Host() -> impl IntoElement {
        view! {
            <g w=600.0 h=300.0>
                <Pin />
            </g>
        }
    }

    fn placement(engine: &Engine) -> (Option<Anchor>, Position) {
        engine.with_arena(|arena, _root| {
            let id = arena.node_for_key(&Key::from("pin")).expect("the pin node");
            let style = &arena.get(id).style;
            (style.anchor, style.position)
        })
    }

    #[test]
    fn a_placement_arm_anchors_the_box_and_withdraws() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || HostProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(300)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            placement(&engine),
            (None, Position::Flow),
            "the box is in the flow until the arm speaks"
        );

        let pin = engine.rect("pin").expect("the column is laid out");
        engine.queue_pointer_down(pin.x + 5.0, pin.y + 5.0);
        engine.queue_pointer_up(pin.x + 5.0, pin.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            placement(&engine),
            (Some(Anchor::Center), Position::Absolute),
            "`if @pinned {{ anchor=… }}` places the box and takes it out of the flow"
        );

        // And it lets go: an inert arm gives back absence, so the box rejoins the flow.
        let pin = engine.rect("pin").expect("the column is laid out");
        engine.queue_pointer_down(pin.x + 5.0, pin.y + 5.0);
        engine.queue_pointer_up(pin.x + 5.0, pin.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            placement(&engine),
            (None, Position::Flow),
            "an inert arm states nothing at all"
        );
    }
}

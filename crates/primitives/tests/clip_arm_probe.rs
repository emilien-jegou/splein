// Responsibility: Proof that `clip`, `clip_x` and `clip_y` carry an arm, in write order.

//! A clip is two axes and three spellings, so the precedence is *order* rather than a rank: `clip` states
//! both axes, `clip_x`/`clip_y` one, and the later statement wins on the axes it names. An inert arm
//! states nothing about its axis — not `false` — which is the whole reason the statements are kept as a
//! list of `Prop<Option<bool>>` instead of being folded into the field as they are written.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{ClipAxes, Key};
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    #[axes]
    pub struct CutAxes {
        cut: bool,
    }

    #[component]
    fn Cut(#[axe(group)] axes: CutAxes) -> impl IntoElement {
        let cut = use_signal(false);
        expose!(cut = cut);
        let toggle = cut;
        view! {
            <g
                key={"box"}
                @=axes

                if @cut { clip=true }
                if @cut { clip-x=false }
                w=200.0
                h=100.0
                on:click={move |_| toggle.toggle()}
            >
                <g key={"child"} w=400.0 h=20.0 />
            </g>
        }
    }

    #[component]
    fn Host() -> impl IntoElement {
        view! {
            <g w=400.0 h=200.0>
                <Cut />
            </g>
        }
    }

    fn clip_of(engine: &Engine) -> ClipAxes {
        engine.with_arena(|arena, _root| {
            let id = arena.node_for_key(&Key::from("box")).expect("the box node");
            arena.get(id).style.clip
        })
    }

    #[test]
    fn clip_arms_state_one_axis_each_in_write_order() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || HostProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(400)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(clip_of(&engine), ClipAxes::NONE, "no arm, no clip");

        let hit = engine.rect("box").expect("the box is laid out");
        engine.queue_pointer_down(hit.x + 5.0, hit.y + 5.0);
        engine.queue_pointer_up(hit.x + 5.0, hit.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            clip_of(&engine),
            ClipAxes::Y,
            "`clip` states both axes, then `clip-x=false` clears the one it names"
        );

        let hit = engine.rect("box").expect("the box is laid out");
        engine.queue_pointer_down(hit.x + 5.0, hit.y + 5.0);
        engine.queue_pointer_up(hit.x + 5.0, hit.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            clip_of(&engine),
            ClipAxes::NONE,
            "inert arms state nothing about their axes"
        );
    }
}

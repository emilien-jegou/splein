// Responsibility: Proof that `if @axis { m=… }` on a component tag reaches the component's box.

//! A margin is the first surface slot whose arm is a *rule on the node* rather than a value written
//! once: the caller's parts merge over whatever the body stated, and an inert arm contributes the
//! merge's identity (`Margin::ZERO`) so the body's own margin comes back without a rebuild. That is
//! the whole reason the slot moved to `Prop<Margin>` plus a `DynamicBindings::margin` rule — an arm
//! that resolved at reconcile would be a value the reader changes and sees nothing happen.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Key, Margin};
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

    /// The box is the component's own: it states `m=4.0`, and the call site cannot see it.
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
                m=4.0
                fill=0x333333
                on:click={move |_| toggle.toggle()}
            />
        }
    }

    #[component]
    fn Sheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Panel if @open { m=16.0 } if @open { mt=20.0 } />
            </g>
        }
    }

    /// The same tag with no arm at all: a plain `m=` is the caller's part merged over the body's.
    #[component]
    fn PlainSheet() -> impl IntoElement {
        view! {
            <g w=600.0 h=200.0>
                <Panel m=12.0 />
            </g>
        }
    }

    fn margin_of(engine: &Engine) -> Margin {
        engine.with_arena(|arena, _root| {
            let id = arena
                .node_for_key(&Key::from("panel"))
                .expect("the panel node");
            arena.get(id).style.margin
        })
    }

    /// Presses the middle of the panel's *current* box: a margin arm moves the box, so a fixed
    /// point would stop hitting it — which is the margin doing its job, not a stale read.
    fn press(engine: &mut Engine) {
        let rect = engine.rect("panel").expect("the panel box is laid out");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        engine.queue_pointer_down(x, y);
        engine.queue_pointer_up(x, y);
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    #[test]
    fn a_margin_arm_merges_over_the_body_and_withdraws() {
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
            margin_of(&engine),
            Margin::all(4.0),
            "the body's own `m` while the arm is inert"
        );

        // The press toggles the panel's own signal, which its `open` axis exposes; both arms resolve
        // on that axis, so the box takes them without the caller rebuilding.
        press(&mut engine);
        assert_eq!(
            margin_of(&engine),
            Margin::all(16.0).merged(Margin::top(20.0)),
            "`m` states every side, then `mt` wins on top — parts merge in write order"
        );

        // And it lets go: the arm's statement is not sticky, so the body's own margin comes back.
        press(&mut engine);
        assert_eq!(
            margin_of(&engine),
            Margin::all(4.0),
            "an inert arm states nothing at all"
        );
    }

    /// A plain `m=` on the tag is a part merged over the body's, in the same field and by the same
    /// precedence — the arm is the conditional form of this write, not a second mechanism.
    #[test]
    fn a_plain_margin_on_the_tag_still_merges() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("sheet", || PlainSheetProps::props().build());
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
            margin_of(&engine),
            Margin::all(12.0),
            "the caller's part wins over the body's, with no arm in sight"
        );
    }
}

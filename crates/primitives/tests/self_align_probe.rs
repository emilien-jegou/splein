// Responsibility: Proof that `self-align` moves one item inside the band its container gave it.

//! `items=` aligns every child the container has; `self-align=` is the same four words written on one
//! child, which is the property CSS calls `align-self`. Two facts have to hold at once, and neither is
//! visible from the schema alone: the word reaches the layout through `GroupElement::self_align` and
//! the `ContainerDef`, *and* it loses to an explicit size — a box that already fills the band has
//! nothing left to align against.
//!
//! The third case is the arm: `self-align` composes through the same `flow_field` the track list does,
//! so `if @pressed { self-align="end" }` on one child re-aligns it per frame with no body re-running —
//! and an arm that stops holding gives the container its say back rather than freezing the value it
//! last had.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::prelude::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// Three 40×20 children in a 200×100 row the container centres. Only the middle one has an
    /// opinion — rather, the outer two do and the middle one keeps the container's.
    #[component]
    fn Trio() -> impl IntoElement {
        view! {
            <row key={"trio"} items="center" w=200.0 h=100.0>
                <g key={"top"} w=40.0 h=20.0 self-align="start" />
                <g key={"mid"} w=40.0 h=20.0 />
                <g key={"low"} w=40.0 h=20.0 self-align="end" />
            </row>
        }
    }

    /// A child that fills the band has no room left to move: `h="fill"` wins over `self-align`.
    #[component]
    fn Filled() -> impl IntoElement {
        view! {
            <row key={"filled"} items="center" w=200.0 h=100.0>
                <g key={"grow"} w=40.0 h="fill" self-align="end" />
            </row>
        }
    }

    /// `items="stretch"` fills a box that never stated a height, and leaves a box that did.
    ///
    /// The two are the same measurement — both ask their content how tall they are — so the
    /// difference is only the author's intent: `h="fit"` is a decision and a stretch may not
    /// overrule it, while an unstated height is the container's to fill.
    #[component]
    fn Stretched() -> impl IntoElement {
        view! {
            <row key={"stretched"} items="stretch" w=200.0 h=100.0>
                <g key={"unstated"} w=40.0 />
                <g key={"stated"} w=40.0 h="fit" />
            </row>
        }
    }

    /// The arm: the same child, aligned only while it is pressed.
    ///
    /// `@pressed` is an axis the box declares itself, so the gate is driven by the input queue rather
    /// than by a signal the probe has to reach into — and it is the *press* rather than the hover
    /// because a press is captured: the pointer stays where the down landed, so aligning the box away
    /// from under it does not undo the gate it just opened.
    #[component]
    fn Arm() -> impl IntoElement {
        view! {
            <row key={"arm"} items="center" w=200.0 h=100.0>
                <g key={"item"} w=40.0 h=20.0 if @pressed { self-align="end" } />
            </row>
        }
    }

    #[component]
    fn Host() -> impl IntoElement {
        view! {
            <g w=600.0 h=300.0>
                <Trio />
                <Filled />
                <Stretched />
                <Arm />
            </g>
        }
    }

    /// Two frames, which is what an input-driven gate needs: the write lands in the frame that
    /// dispatches the event and the layout it invalidated runs in the same one, but a pointer
    /// sequence is queued per frame, so the pair is drained one at a time.
    fn settle(engine: &mut Engine) {
        engine.advance(1.0 / 60.0);
        engine.frame();
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    fn rect(engine: &Engine, key: &str) -> ResolvedRect {
        engine
            .absolute_rect(key)
            .unwrap_or_else(|| panic!("`{key}` is laid out"))
    }

    fn engine() -> Engine {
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
        engine
    }

    /// How far the arm's item sits from the band's top edge.
    fn offset(engine: &Engine) -> f32 {
        rect(engine, "item").y - rect(engine, "arm").y
    }

    #[test]
    fn an_item_states_its_own_cross_alignment() {
        let engine = engine();
        let trio = rect(&engine, "trio");
        let top = rect(&engine, "top");
        let mid = rect(&engine, "mid");
        let low = rect(&engine, "low");

        // Relative to the band, not to the window: what the assertion is about is the offset inside
        // the space the container gave the item.
        assert_eq!(
            mid.y - trio.y,
            40.0,
            "the container centres a child with no opinion"
        );
        assert_eq!(
            top.y - trio.y,
            0.0,
            "`self-align=\"start\"` is the band's top"
        );
        assert_eq!(
            low.y - trio.y,
            80.0,
            "`self-align=\"end\"` is the band's bottom"
        );
        assert_eq!(
            (top.x - trio.x, mid.x - trio.x, low.x - trio.x),
            (0.0, 40.0, 80.0),
            "the item moves in the cross axis only — the main axis is untouched"
        );
    }

    #[test]
    fn an_explicit_size_wins_over_the_alignment() {
        let engine = engine();
        let filled = rect(&engine, "filled");
        let grow = rect(&engine, "grow");
        assert_eq!(grow.height, 100.0, "`h=\"fill\"` takes the whole band");
        assert_eq!(
            grow.y, filled.y,
            "a box that fills the band has nothing left to align against, so `end` does nothing"
        );
    }

    #[test]
    fn stretch_fills_the_unstated_size_and_not_the_stated_one() {
        let engine = engine();
        let unstated = rect(&engine, "unstated");
        let stated = rect(&engine, "stated");
        assert_eq!(
            unstated.height, 100.0,
            "an unstated height is what `items=\"stretch\"` fills"
        );
        assert_eq!(
            stated.height, 0.0,
            "`h=\"fit\"` is the box's own decision: its content is empty, and the stretch may not \
             overrule it"
        );
    }

    #[test]
    fn a_self_align_arm_moves_the_item_and_gives_it_back() {
        let mut engine = engine();
        assert_eq!(
            offset(&engine),
            40.0,
            "with no press the container's `items=\"center\"` stands"
        );

        // Aim at the item itself: the press has to land on the box whose axis it opens.
        let item = rect(&engine, "item");
        let (x, y) = (item.x + item.width * 0.5, item.y + item.height * 0.5);
        engine.queue_pointer_down(x, y);
        settle(&mut engine);
        assert_eq!(
            offset(&engine),
            80.0,
            "`if @pressed {{ self-align=\"end\" }}` re-aligns the box while the press holds"
        );

        // The release keeps aiming at the same point, which the box has now left: a press is
        // captured, so the gate closes on the release and not on the pointer wandering off.
        engine.queue_pointer_up(x, y);
        settle(&mut engine);
        assert_eq!(
            offset(&engine),
            40.0,
            "an arm that stops holding gives the container its say back — never the value it last had"
        );
    }
}

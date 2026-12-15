// Responsibility: Proof that a flow field (`col`/`row`, `gap`) carries an arm on the element side.

//! The flow family is the element side's version of the component tag's margin: the field lives in one
//! `Prop` (`FlowOverrides`), the snapshot folds it over the static `layout`, and the layout drain
//! re-resolves that snapshot — so an arm written on `<g>` relayouts per frame and withdraws when the
//! condition goes false, without the calling body running again.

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
    pub struct LayoutAxes {
        wide: bool,
    }

    /// Two children in a `col` with an 8 gap: the second sits at y = 20 + 8 until the arm speaks.
    #[component]
    fn Strip(#[axe(group)] axes: LayoutAxes) -> impl IntoElement {
        let wide = use_signal(false);
        expose!(wide = wide);
        let toggle = wide;
        view! {
            <col
                key={"strip"}
                @=axes

                gap=8.0
                if @wide { gap=40.0 }
                w=300.0
                h=200.0
                on:click={move |_| toggle.toggle()}
            >
                <g key={"a"} w=40.0 h=20.0 />
                <g key={"b"} w=40.0 h=20.0 />
            </col>
        }
    }

    /// The axis itself carrying the arm, with `gap` stated beside it on the tag that owns the flow.
    ///
    /// `gap` belongs to `<col>`/`<row>`, and a box whose flow follows its own state could not state
    /// it at all while an axis arm on a container was refused — the one shape this proves writable.
    #[component]
    fn FlowSwitch(#[axe(group)] axes: LayoutAxes) -> impl IntoElement {
        let wide = use_signal(false);
        expose!(wide = wide);
        let toggle = wide;
        view! {
            <col
                key={"switch"}
                @=axes

                gap=8.0
                if @wide { row gap=40.0 }
                w=300.0
                h=200.0
                on:click={move |_| toggle.toggle()}
            >
                <g key={"c"} w=20.0 h=20.0 />
                <g key={"d"} w=20.0 h=20.0 />
            </col>
        }
    }

    #[component]
    fn SwitchHost() -> impl IntoElement {
        view! {
            <g w=600.0 h=300.0>
                <FlowSwitch />
            </g>
        }
    }

    #[test]
    fn an_axis_arm_on_a_col_switches_the_flow_and_keeps_its_gap() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("host", || SwitchHostProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(300)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();

        // `<col gap=8>`: the tag's own axis, so the second child stacks under the first.
        let d = engine.rect("d").expect("the second child is laid out");
        assert_eq!((d.x, d.y), (0.0, 28.0), "the tag's base axis is a column");

        // The arm switches the axis, and `gap=40` beside it is the flow's own spacing in both.
        let switch = engine.rect("switch").expect("the switch is laid out");
        engine.queue_pointer_down(switch.x + 5.0, switch.y + 5.0);
        engine.queue_pointer_up(switch.x + 5.0, switch.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let d = engine.rect("d").expect("the second child is laid out");
        assert_eq!(
            (d.x, d.y),
            (60.0, 0.0),
            "`if @wide {{ row gap=40 }}`: 20 + 40 along the row"
        );

        // And it withdraws to the tag's own axis.
        let switch = engine.rect("switch").expect("the switch is laid out");
        engine.queue_pointer_down(switch.x + 5.0, switch.y + 5.0);
        engine.queue_pointer_up(switch.x + 5.0, switch.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let d = engine.rect("d").expect("the second child is laid out");
        assert_eq!((d.x, d.y), (0.0, 28.0), "an inert arm gives the axis back");
    }

    #[component]
    fn Host() -> impl IntoElement {
        view! {
            <g w=600.0 h=300.0>
                <Strip />
            </g>
        }
    }

    #[test]
    fn a_flow_arm_relayouts_per_frame_and_withdraws() {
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

        let b = |engine: &Engine| engine.rect("b").expect("the second child is laid out");
        // The box's own flow: a column, 8 apart, so the second child is below the first.
        let (x, y) = (b(&engine).x, b(&engine).y);
        assert_eq!(
            y, 28.0,
            "`col` with `gap=8` puts the second child at 20 + 8"
        );
        assert_eq!(x, 0.0, "a column stacks on one x");

        // One press on the box exposes `wide`, and both arms resolve on it inside the drain: the axis
        // changes the *layout*, which is why the box re-lays-out with no body re-running.
        let strip = engine.rect("strip").expect("the strip is laid out");
        engine.queue_pointer_down(strip.x + 5.0, strip.y + 5.0);
        engine.queue_pointer_up(strip.x + 5.0, strip.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let y = b(&engine).y;
        assert_eq!(
            y, 60.0,
            "`if @wide {{ gap=40 }}` states the spacing: 20 + 40"
        );

        // And it lets go: both fields are values, so the base comes back rather than a leftover.
        let strip = engine.rect("strip").expect("the strip is laid out");
        engine.queue_pointer_down(strip.x + 5.0, strip.y + 5.0);
        engine.queue_pointer_up(strip.x + 5.0, strip.y + 5.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(b(&engine).y, 28.0, "an inert arm gives the field back");
    }
}

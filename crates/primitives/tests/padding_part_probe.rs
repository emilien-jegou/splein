// Responsibility: Proof that a spacing part is live, and that an arm on it composes instead of replacing.

//! Padding and margin are one field each, written in parts (`p=8 px=4`, `m=4 mt=8`), so a part that
//! moves has to compose with the parts around it — and an arm that is off has to state *nothing*, or
//! it would wipe the spacing the box already had. Both halves are the same mechanism: the field is a
//! `Prop<…>` the parts merge into, and `if @pressed { p=8 }` runs the ordinary `p(8)` with a gate in
//! force, whose inactive contribution is the merge's identity rather than a value.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::axis::AxesGroup;
use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Padding;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// A live `p`: the amount is a signal, and the box re-pads without rebuilding.
    #[component]
    fn Live() -> impl IntoElement {
        let space = use_signal(4.0_f32);
        let bump = space;
        view! {
            <g
                key={"outer"}
                w=100.0
                h=100.0
                p={move || Padding::all(space.get())}
                on:click={move |_| bump.set(12.0)}
            >
                <g key={"inner"} w=10.0 h=10.0 />
            </g>
        }
    }

    #[test]
    fn a_padding_part_may_be_live() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("live", || LiveProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(100)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let offset = |engine: &Engine| engine.rect("inner").expect("the inner box is laid out").x;
        assert_eq!(offset(&engine), 4.0, "the padding the signal states");

        engine.queue_pointer_down(50.0, 50.0);
        engine.queue_pointer_up(50.0, 50.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(offset(&engine), 12.0, "the box re-padded without a rebuild");
    }

    #[axes]
    pub struct PadAxes {
        pressed: bool,
    }

    /// An arm on a part: `p=4` always, `p=16` while pressed. While the arm is off the box keeps 4 —
    /// the arm states nothing rather than a zero.
    #[component]
    fn Armed(#[axe(group)] axes: PadAxes) -> impl IntoElement {
        let pressed = use_signal(false);
        expose!(pressed = pressed);
        let toggle = pressed;
        view! {
            <g
                @=axes
                key={"outer"}
                w=100.0
                h=100.0
                p=4.0
                if @pressed { p=16.0 }
                on:click={move |_| toggle.toggle()}
            >
                <g key={"inner"} w=10.0 h=10.0 />
            </g>
        }
    }

    /// The margin twin: the box moves in its parent, so the assertion reads the box's own rect.
    #[component]
    fn MarginArmed(#[axe(group)] axes: PadAxes) -> impl IntoElement {
        let pressed = use_signal(false);
        expose!(pressed = pressed);
        let toggle = pressed;
        view! {
            <g w=200.0 h=100.0>
                <g
                    @=axes
                    key={"outer"}
                    w=100.0
                    h=40.0
                    m=4.0
                    if @pressed { m=16.0 }
                    on:click={move |_| toggle.toggle()}
                />
            </g>
        }
    }

    #[test]
    fn an_arm_on_a_margin_part_states_nothing_when_it_is_off() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("margin-armed", || MarginArmedProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(200)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let x = |engine: &Engine| engine.rect("outer").expect("the armed box is laid out").x;
        assert_eq!(x(&engine), 4.0, "the box's own `m` while the arm is off");

        engine.queue_pointer_down(50.0, 20.0);
        engine.queue_pointer_up(50.0, 20.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(x(&engine), 16.0, "the arm's margin while it holds");

        engine.queue_pointer_down(50.0, 20.0);
        engine.queue_pointer_up(50.0, 20.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(x(&engine), 4.0, "and back: an inactive arm is silent");
    }

    #[test]
    fn an_arm_on_a_padding_part_states_nothing_when_it_is_off() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("armed", || ArmedProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(100)
            .height(100)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let offset = |engine: &Engine| engine.rect("inner").expect("the inner box is laid out").x;
        assert_eq!(
            offset(&engine),
            4.0,
            "the box's own `p` while the arm is off"
        );

        engine.queue_pointer_down(50.0, 50.0);
        engine.queue_pointer_up(50.0, 50.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(offset(&engine), 16.0, "the arm's padding while it holds");

        engine.queue_pointer_down(50.0, 50.0);
        engine.queue_pointer_up(50.0, 50.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(offset(&engine), 4.0, "and back: an inactive arm is silent");
    }
}

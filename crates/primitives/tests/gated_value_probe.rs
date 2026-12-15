// Responsibility: Proof that a one-value layout prop composes an arm instead of replacing its base.

//! The replacing half of the conditional mechanism. A part merges (`p=4` then `p=16`), but a prop
//! with one value has nothing to merge into — `overscroll`, `is_overlay`, `isolate_children`, `w`, `h`,
//! `z`, `transform`, `visible`, the scroll pair — so an arm is the base's `when`: while the condition
//! holds the arm wins, while it does not the base stands. An arm with no base at all falls back to the
//! type's own fallback, which is the same statement as "nothing wrote this", not a fabricated zero
//! dressed as a value.

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::reactive::prop::Prop;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::{axes, component, expose};
use riode_primitives::group::{group, GroupElement};
use riode_primitives_macros::view;

fn gated(
    condition: impl Fn() -> bool + 'static,
    arm: impl FnOnce(GroupElement) -> GroupElement,
) -> GroupElement {
    group().gated(condition, arm)
}

fn always() -> bool {
    true
}

fn never() -> bool {
    false
}

#[test]
fn an_arm_wins_while_it_holds() {
    assert!(gated(always, |g| g.is_overlay(true)).into_def().is_overlay);
    assert!(
        gated(always, |g| g.isolate_children(true))
            .into_def()
            .isolate_children
    );
    assert_eq!(
        gated(always, |g| g.overscroll(40.0)).overscroll.peek(),
        40.0
    );
}

#[test]
fn an_inactive_arm_leaves_the_base_standing() {
    // An arm that is off states nothing: the base the box already had survives it, even when the arm
    // would have said the opposite.
    let base = group()
        .is_overlay(true)
        .isolate_children(true)
        .overscroll(24.0);
    let def = base
        .gated(never, |g| g.is_overlay(false))
        .gated(never, |g| g.isolate_children(false))
        .gated(never, |g| g.overscroll(40.0));
    assert!(
        def.clone().into_def().is_overlay,
        "the base still raises the box"
    );
    assert!(
        def.clone().into_def().isolate_children,
        "the base still isolates"
    );
    assert_eq!(def.overscroll.peek(), 24.0, "the base still holds the band");
}

#[test]
fn an_arm_with_no_base_falls_back_to_the_type_not_to_a_lie() {
    // Nothing stated a base, so the off state is the value's own default — `false`, which the layout
    // already reads as "base layer", and zero band.
    let def = gated(never, |g| g.is_overlay(true)).overscroll(0.0);
    assert!(!def.clone().into_def().is_overlay);
    assert_eq!(def.overscroll.peek(), 0.0);
}

#[test]
fn a_gated_slot_is_a_binding_and_a_plain_one_is_not() {
    // The arm is live by construction — a condition is a question asked every frame — so composing it
    // turns the slot into a binding. What matters is that the *plain* form stays static: a box that
    // states `w=100` and nothing else must not pay a closure for it.
    let plain = group().w(100.0).visible(false);
    assert!(plain.width.is_some_and(|w| !w.is_dynamic()));
    assert!(plain.visible.is_some_and(|v| !v.is_dynamic()));

    let gated = group()
        .w(100.0)
        .visible(false)
        .gated(never, |g| g.w(320.0))
        .gated(never, |g| g.visible(true));
    assert!(gated.width.is_some_and(|w| w.is_dynamic()));
    assert!(gated.visible.is_some_and(|v| v.is_dynamic()));
}

mod probe {
    use super::*;

    #[axes]
    pub struct SizeAxes {
        wide: bool,
    }

    /// The whole pipeline for one of these names: the macro lowers `if @wide { w=320 }` to `w(320)` under
    /// a gate, the box's own `w=100` is the base, and the box re-lays-out per frame rather than at build.
    #[component]
    fn Sized(#[axe(group)] axes: SizeAxes) -> impl IntoElement {
        let wide = use_signal(false);
        expose!(wide = wide);
        let toggle = wide;
        view! {
            <g w=600.0 h=200.0>
                <g
                    @=axes
                    key={"box"}
                    w=100.0
                    h=40.0
                    if @wide { w=320.0 }
                    on:click={move |_| toggle.toggle()}
                />
            </g>
        }
    }

    #[test]
    fn a_size_arm_reaches_the_box_every_frame() {
        let runtime = std::rc::Rc::new(std::cell::RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(std::rc::Rc::clone(&runtime));
        let root: Element = cx.enter_keyed("sized", || SizedProps::props().build());
        let mut engine = Engine::with_runtime()
            .runtime(std::rc::Rc::clone(&runtime))
            .root(root)
            .width(600)
            .height(200)
            .call();
        runtime.borrow_mut().end_build_window(true);
        engine.advance(1.0 / 60.0);
        engine.frame();
        let width = |engine: &Engine| engine.rect("box").expect("the box is laid out").width;
        assert_eq!(
            width(&engine),
            100.0,
            "the box's own `w` while the arm is off"
        );

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(
            width(&engine),
            320.0,
            "`if @wide {{ w=320 }}` reached the box"
        );

        engine.queue_pointer_down(10.0, 10.0);
        engine.queue_pointer_up(10.0, 10.0);
        engine.advance(1.0 / 60.0);
        engine.frame();
        assert_eq!(width(&engine), 100.0, "and back: an inactive arm is silent");
    }
}

#[test]
fn a_live_value_prop_is_a_binding() {
    // `overscroll={producer}` is the same door as an arm: the field is a `Prop`, so the layout drain
    // re-reads it instead of freezing at build.
    let element = group().overscroll(|| 12.0_f32);
    assert!(element.overscroll.is_dynamic(), "the amount is a binding");
    assert!(matches!(element.overscroll, Prop::Dynamic(_)));
}

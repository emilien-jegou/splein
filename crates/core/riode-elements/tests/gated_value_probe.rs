// Responsibility: Proof that a one-value layout prop composes an arm instead of replacing its base.

//! The replacing half of the conditional mechanism. A part merges (`p=4` then `p=16`), but a prop
//! with one value has nothing to merge into — `overscroll`, `is_overlay`, `isolate_children` — so an
//! arm is the base's `when`: while the condition holds the arm wins, while it does not the base stands.
//! An arm with no base at all falls back to the type's own default, which is the same statement as
//! "nothing wrote this", not a fabricated zero dressed as a value.

use riode_core::reactive::prop::Prop;
use riode_elements::group::{group, GroupElement};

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
    assert_eq!(gated(always, |g| g.overscroll(40.0)).overscroll.peek(), 40.0);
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
    assert!(def.clone().into_def().is_overlay, "the base still raises the box");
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
fn a_live_value_prop_is_a_binding() {
    // `overscroll={producer}` is the same door as an arm: the field is a `Prop`, so the layout drain
    // re-reads it instead of freezing at build.
    let element = group().overscroll(|| 12.0_f32);
    assert!(element.overscroll.is_dynamic(), "the amount is a binding");
    assert!(matches!(element.overscroll, Prop::Dynamic(_)));
}

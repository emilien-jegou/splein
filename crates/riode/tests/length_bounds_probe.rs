// Responsibility: A bound on a size takes the same written length every other distance does —
// `min-w="120pt"` is `min-w=120`, and the four refinements are one family, not four.

//! The eight `f32` props disagreed with `gap` about `pt` for one reason: a bound had no vocabulary
//! row, so no grammar could reach it and a written length was a type error. The rows exist now, and
//! these hold the consequence — the string and the number are the same bound, on every axis, and each
//! bound is its own slot rather than the family being one value written four ways.

use riode::dsl::{ContainerDef, GroupElement};
use riode::prelude::*;

fn with(with: impl FnOnce(GroupElement) -> GroupElement) -> ContainerDef {
    with(group::build()).into_def()
}

/// The four bounds a def declares, in `min-w`, `max-w`, `min-h`, `max-h` order.
fn bounds(def: &ContainerDef) -> [Option<f32>; 4] {
    let flex = def.core.flex;
    [
        flex.min_width,
        flex.max_width,
        flex.min_height,
        flex.max_height,
    ]
}

#[test]
fn a_written_bound_is_the_number_it_spells() {
    let cases = [
        (
            view! { <g min-w="120pt" /> }.into_def(),
            view! { <g min-w=120 /> }.into_def(),
        ),
        (
            view! { <g max-w="480pt" /> }.into_def(),
            view! { <g max-w=480 /> }.into_def(),
        ),
        (
            view! { <g min-h="64pt" /> }.into_def(),
            view! { <g min-h=64 /> }.into_def(),
        ),
        (
            view! { <g max-h="200pt" /> }.into_def(),
            view! { <g max-h=200 /> }.into_def(),
        ),
    ];
    for (written, numeric) in cases {
        assert_eq!(bounds(&written), bounds(&numeric), "a bound names its unit");
        assert_eq!(bounds(&written).iter().flatten().count(), 1, "one slot");
    }
}

/// A bound is *allocation*: a share of the space, so the number reaches the style as points and
/// nothing scales it. A `2.0` display must not move a floor, which is why the device unit is refused
/// on a laid-out property rather than converted.
#[test]
fn a_bound_is_points_and_scales_with_nothing() {
    let expected = [Some(120.0), None, None, None];
    assert_eq!(bounds(&with(|builder| builder.min_w(120.0))), expected);
    assert_eq!(bounds(&view! { <g min-w="120pt" /> }.into_def()), expected);
}

/// The family is one: setting a floor leaves the ceiling and the other axis alone, so a bound written
/// on its own does not wipe the three it did not mention.
#[test]
fn each_bound_is_its_own_slot() {
    let def = view! { <g min-w=20 max-w=60 min-h=8 max-h=16 /> }.into_def();
    assert_eq!(bounds(&def), [Some(20.0), Some(60.0), Some(8.0), Some(16.0)]);
}

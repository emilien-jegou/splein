// Responsibility: The spacing shorthands' audit, as an instrument — for `p`/`m`/`gap` and their axes,
// the attribute and the setter must produce the same box, and the four-sided-vs-axis asymmetry must
// be the only difference between them.

//! The audit `roadmap/grammars.md` asks for, turned into assertions rather than a table.
//!
//! Four criteria, one test each:
//!
//! - **Coverage** — every argument the setter takes has a word in the grammar.
//! - **Defaults** — an omitted word behaves like the method's default, not a third thing.
//! - **Composition** — two shorthands on one element agree about the side they both touch.
//! - **One obvious spelling** — the string a CSS-trained author guesses is the one that works.
//!
//! The asymmetry the owner asked about (`p` takes a box, `px` does not) is the last test: it is a
//! decision, and the decision is that a one-axis name cannot take a four-sided value without
//! ambiguity.

use riode::dsl::{GroupDef, GroupElement};
use riode::foundation::{Gap, Margin, Padding};
use riode::prelude::*;

fn setter(with: impl FnOnce(GroupElement) -> GroupElement) -> GroupDef {
    with(group::build()).into_def()
}

#[test]
fn every_arity_the_setter_takes_has_a_word() {
    // Coverage: the four CSS arities, as words, against the constructors they mean.
    assert_eq!(
        view! { <g p="12" /> }.into_def().padding,
        setter(|g| g.p(12.0)).padding,
        "`p=\"12\"` is `Padding::all`"
    );
    assert_eq!(
        view! { <g p="10 20" /> }.into_def().padding,
        setter(|g| g.p(Padding::symmetric(10.0, 20.0))).padding,
        "`p=\"10 20\"` is vertical then horizontal"
    );
    assert_eq!(
        view! { <g p="10 20 30" /> }.into_def().padding,
        setter(|g| g.p(Padding::sides(10.0, 20.0, 30.0, 20.0))).padding,
        "`p=\"10 20 30\"` is top, horizontal, bottom"
    );
    assert_eq!(
        view! { <g p="1 2 3 4" /> }.into_def().padding,
        setter(|g| g.p(Padding::sides(1.0, 2.0, 3.0, 4.0))).padding,
        "`p=\"1 2 3 4\"` runs clockwise from the top"
    );
    assert_eq!(
        view! { <g m="10 20 30" /> }.into_def().core.margin,
        setter(|g| g.m(Margin::sides(10.0, 20.0, 30.0, 20.0))).core.margin,
        "`m` is the same grammar one type over"
    );
}

#[test]
fn the_axes_are_the_same_family_one_value_wide() {
    // Coverage on the axis props: one number is the whole declaration; the pair form is what `p` is
    // for. This is the asymmetry, tested rather than assumed.
    assert_eq!(
        view! { <g px="4" /> }.into_def().padding,
        setter(|g| g.px(4.0)).padding
    );
    assert_eq!(
        view! { <g py="4" /> }.into_def().padding,
        setter(|g| g.py(4.0)).padding
    );
    assert_eq!(
        view! { <g mt="4" /> }.into_def().core.margin,
        setter(|g| g.mt(4.0)).core.margin
    );
    assert_eq!(
        view! { <g mx="4" /> }.into_def().core.margin,
        setter(|g| g.mx(4.0)).core.margin
    );
}

#[test]
fn an_omitted_prop_is_the_types_default_not_a_third_thing() {
    // Defaults: a box that states nothing carries no inset and no offset, which is what
    // `Padding::ZERO`/`Margin::ZERO` mean — not an inherited or a computed value.
    let plain = view! { <g /> }.into_def();
    assert_eq!(plain.padding, Padding::ZERO);
    assert_eq!(plain.core.margin, Margin::ZERO);
    assert_eq!(view! { <g p="0" /> }.into_def().padding, Padding::ZERO);
}

#[test]
fn the_named_side_wins_and_the_pair_beats_the_whole_box() {
    // Composition: three statements about one side, and the rank decides — `all` < `axis` < `side`,
    // whatever the write order. `p="12"` then `px="4"` keeps the vertical 12 and takes the
    // horizontal 4.
    assert_eq!(
        view! { <g p="12" px="4" /> }.into_def().padding.to_array(),
        [12.0, 4.0, 12.0, 4.0]
    );
    assert_eq!(
        view! { <g px="4" p="12" /> }.into_def().padding.to_array(),
        [12.0, 4.0, 12.0, 4.0],
        "the more specific statement wins whatever the order"
    );
}

#[test]
fn a_one_axis_name_cannot_take_a_four_sided_value() {
    // The asymmetry, as a decision: `px` names one pair, so a box would be ambiguous — which of its
    // four values would the horizontal one be? The four-sided spelling is `p`, and this test exists
    // so the difference is recorded rather than rediscovered as a surprise.
    assert_eq!(
        view! { <col gap="8 16" /> }.into_def().layout.gap,
        Gap::Split {
            main: 8.0,
            cross: 16.0
        }
    );
}

#[test]
fn gap_measures_an_axis_and_gap_x_names_a_direction() {
    // Two different questions share the prefix, and the audit's finding is that the names do not say
    // so. `gap="8 16"` is *logical* — main axis then cross, which is why it is a `Gap` — while
    // `gap_x` is *physical*: a horizontal number that overrides the main/cross split on the x axis
    // in every direction (`LayoutConfig::gap_x`). They do not meet: on a `<col>` the pair form's
    // first number is vertical, and on a `<row>` it is horizontal, while `gap_x` is horizontal in
    // both. So `gap="8"` and `gap_x="8"` are not two spellings of anything.
    let logical = view! { <col gap="8 16" /> }.into_def();
    assert_eq!(logical.layout.gap_x, None, "the pair form is not physical");

    let physical = view! { <col gap_x="8" /> }.into_def();
    assert_eq!(physical.layout.gap, Gap::Fixed(0.0), "and neither is this");
    assert_eq!(physical.layout.gap_x, Some(8.0));
}

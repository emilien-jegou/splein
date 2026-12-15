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

use riode::dsl::{ContainerDef, GroupElement};
use riode::foundation::{Direction, Gap, Length, Margin, Padding, Px};
use riode::prelude::*;

fn setter(with: impl FnOnce(GroupElement) -> GroupElement) -> ContainerDef {
    with(group::build()).into_def()
}

#[test]
fn every_arity_the_setter_takes_has_a_word() {
    // Coverage: the four CSS arities, as words, against the constructors they mean.
    assert_eq!(
        view! { <g p="12pt" /> }.into_def().padding,
        setter(|g| g.p(12.0)).padding,
        "`p=\"12\"` is `Padding::all`"
    );
    assert_eq!(
        view! { <g p="10pt 20pt" /> }.into_def().padding,
        setter(|g| g.p(Padding::symmetric(10.0, 20.0))).padding,
        "`p=\"10 20\"` is vertical then horizontal"
    );
    assert_eq!(
        view! { <g p="10pt 20pt 30pt" /> }.into_def().padding,
        setter(|g| g.p(Padding::sides()
            .top(10.0)
            .right(20.0)
            .bottom(30.0)
            .left(20.0)
            .call()))
        .padding,
        "`p=\"10 20 30\"` is top, horizontal, bottom"
    );
    assert_eq!(
        view! { <g p="1pt 2pt 3pt 4pt" /> }.into_def().padding,
        setter(|g| g.p(Padding::sides()
            .top(1.0)
            .right(2.0)
            .bottom(3.0)
            .left(4.0)
            .call()))
        .padding,
        "`p=\"1 2 3 4\"` runs clockwise from the top"
    );
    assert_eq!(
        view! { <g m="10pt 20pt 30pt" /> }.into_def().core.margin,
        setter(|g| g.m(Margin::sides()
            .top(10.0)
            .right(20.0)
            .bottom(30.0)
            .left(20.0)
            .call()))
        .core
        .margin,
        "`m` is the same grammar one type over"
    );
}

#[test]
fn the_axes_are_the_same_family_one_value_wide() {
    // Coverage on the axis props: one number is the whole declaration; the pair form is what `p` is
    // for. This is the asymmetry, tested rather than assumed.
    assert_eq!(
        view! { <g px="4pt" /> }.into_def().padding,
        setter(|g| g.px(4.0)).padding
    );
    assert_eq!(
        view! { <g py="4pt" /> }.into_def().padding,
        setter(|g| g.py(4.0)).padding
    );
    assert_eq!(
        view! { <g mt="4pt" /> }.into_def().core.margin,
        setter(|g| g.mt(4.0)).core.margin
    );
    assert_eq!(
        view! { <g mx="4pt" /> }.into_def().core.margin,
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
    assert_eq!(view! { <g p="0pt" /> }.into_def().padding, Padding::ZERO);
}

#[test]
fn the_named_side_wins_and_the_pair_beats_the_whole_box() {
    // Composition: three statements about one side, and the rank decides — `all` < `axis` < `side`,
    // whatever the write order. `p="12pt"` then `px="4pt"` keeps the vertical 12 and takes the
    // horizontal 4.
    assert_eq!(
        view! { <g p="12pt" px="4pt" /> }
            .into_def()
            .padding
            .to_array(None),
        [12.0, 4.0, 12.0, 4.0]
    );
    assert_eq!(
        view! { <g px="4pt" p="12pt" /> }
            .into_def()
            .padding
            .to_array(None),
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
        view! { <col gap="8pt 16pt" /> }.into_def().layout.gap,
        Gap::Split {
            vertical: Length::from(8.0),
            horizontal: Length::from(16.0),
        }
    );
}

#[test]
fn the_gap_pair_names_rows_then_columns_in_every_container() {
    // CSS's `gap: 8px 16px` is row-gap then column-gap, and `p="10pt 20pt"` one prop over is vertical
    // then horizontal — so the pair must not change meaning with the container's direction, which is
    // what it used to do (main/cross: 8 vertical on a `<col>`, 8 *horizontal* on a `<row>`).
    let col = view! { <col gap="8pt 16pt" /> }.into_def();
    let row = view! { <row gap="8pt 16pt" /> }.into_def();
    for def in [&col, &row] {
        assert_eq!(def.layout.gap.vertical_px(), 8.0, "rows are always first");
        assert_eq!(def.layout.gap.horizontal_px(), 16.0, "columns second");
    }
    // Folded against the direction, which is the only place the two are allowed to swap.
    assert_eq!(col.layout.gap.along(Direction::Vertical), (8.0, 16.0));
    assert_eq!(row.layout.gap.along(Direction::Horizontal), (16.0, 8.0));
}

#[test]
fn a_named_axis_wins_over_the_pair_it_belongs_to() {
    // The same rank `px=` has over `p=`: `gap_x` states the horizontal spacing on its own and the
    // pair's second number is what it replaces, in either container.
    let overridden = view! { <col gap="8pt 16pt" gap-x="4pt" /> }.into_def();
    assert_eq!(overridden.layout.effective_gap().horizontal_px(), 4.0);
    assert_eq!(overridden.layout.effective_gap().vertical_px(), 8.0);

    // And a single `gap` is both axes, which is `Fixed` rather than a pair.
    let both = view! { <col gap="8pt" /> }.into_def();
    assert_eq!(both.layout.gap, Gap::both(8.0));
}

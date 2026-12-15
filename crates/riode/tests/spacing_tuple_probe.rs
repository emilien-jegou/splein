// Responsibility: The tuple spelling of a spacing — `p=(8, 16, _, 36)` — proved to be the same
// grammar as the string one, side for side and rank for rank, including the side `_` leaves alone.

//! `p="8pt 16pt"` and `p=(8, 16)` are two spellings of one declaration, and `_` is the word that says
//! "this side was not written". The tests below hold three claims:
//!
//! - a tuple and the equivalent string produce the same four values, on every form;
//! - `_` leaves a side *unstated* rather than zero, so a later declaration still fills it;
//! - the rank belongs to the form, not to how many sides happen to be filled, so `p=(8, 16) px=4`
//!   and `p="8pt 16pt" px=4` cannot disagree.

use riode::dsl::{ContainerDef, GroupElement};
use riode::foundation::{Gap, Length, Margin, Padding};
use riode::prelude::*;

fn setter(with: impl FnOnce(GroupElement) -> GroupElement) -> ContainerDef {
    with(group::build()).into_def()
}

#[test]
fn a_tuple_is_the_string_it_lowers_to() {
    // Every form, both spellings, one answer. The pair is the form worth checking twice: it carries
    // the `Axis` rank, which is what lets a named side beat it.
    let cases: [(ContainerDef, ContainerDef); 4] = [
        (
            view! { <g p=(12,) /> }.into_def(),
            view! { <g p="12pt" /> }.into_def(),
        ),
        (
            view! { <g p=(10, 20) /> }.into_def(),
            view! { <g p="10pt 20pt" /> }.into_def(),
        ),
        (
            view! { <g p=(10, 20, 30) /> }.into_def(),
            view! { <g p="10pt 20pt 30pt" /> }.into_def(),
        ),
        (
            view! { <g m=(1, 2, 3, 4) /> }.into_def(),
            view! { <g m="1pt 2pt 3pt 4pt" /> }.into_def(),
        ),
    ];
    for (tuple, text) in cases {
        assert_eq!(tuple.padding, text.padding, "padding disagreed");
        assert_eq!(tuple.core.margin, text.core.margin, "margin disagreed");
    }
    assert_eq!(
        view! { <g p=(10, 20, 30) /> }.into_def().padding,
        setter(|g| g.p(Padding::sides()
            .top(10.0)
            .right(20.0)
            .bottom(30.0)
            .left(20.0)
            .call()))
        .padding,
        "three values name the bottom and share the horizontal"
    );
    assert_eq!(
        view! { <g m=(1, 2, 3, 4) /> }.into_def().core.margin,
        setter(|g| g.m(Margin::sides()
            .top(1.0)
            .right(2.0)
            .bottom(3.0)
            .left(4.0)
            .call()))
        .core
        .margin,
    );
}

/// The gate the roadmap asks for by name: the skipped side keeps whatever else declared it, rather
/// than becoming zero.
#[test]
fn an_underscore_leaves_the_side_to_the_next_declaration() {
    // Read as a box: top and left stated, right and bottom untouched.
    let skipped = view! { <g p=(8, _, _, 36) /> }.into_def();
    assert_eq!(skipped.padding.top.points().get(), 8.0);
    assert_eq!(skipped.padding.left.points().get(), 36.0);
    assert_eq!(
        skipped.padding.right.points().get(),
        0.0,
        "nothing wrote the right"
    );
    assert_eq!(skipped.padding.bottom.points().get(), 0.0);

    // Now with a later, wider declaration: it fills exactly the two sides the tuple left open, and
    // cannot reach the two it stated (a named side outranks a pair).
    let filled = view! { <g p=(8, _, _, 36) py=2 px=4 /> }.into_def();
    assert_eq!(
        filled.padding.top.points().get(),
        8.0,
        "stated, and a pair cannot reach it"
    );
    assert_eq!(filled.padding.left.points().get(), 36.0);
    assert_eq!(
        filled.padding.right.points().get(),
        4.0,
        "the pair filled the right"
    );
    assert_eq!(filled.padding.bottom.points().get(), 2.0, "…and the bottom");

    // The string spelling of the same four positions is the same box.
    assert_eq!(
        filled.padding,
        view! { <g p="8pt _ _ 36pt" py=2 px=4 /> }
            .into_def()
            .padding
    );
}

/// A tuple and a string carry one rank: the form decides it, not the number of stated sides.
#[test]
fn the_form_decides_the_rank_whichever_way_it_was_written() {
    let tuple = view! { <g p=(8, 16) px=4 /> }.into_def();
    let text = view! { <g p="8pt 16pt" px=4 /> }.into_def();
    assert_eq!(tuple.padding, text.padding, "the two spellings disagree");
    assert_eq!(
        tuple.padding.left.points().get(),
        4.0,
        "a named axis beats a pair"
    );
    assert_eq!(
        tuple.padding.top.points().get(),
        8.0,
        "…and cannot reach a stated vertical"
    );
}

#[test]
fn a_gap_pair_is_the_string_pair() {
    let tuple = view! { <col gap=(8, 16) /> }.into_def();
    let text = view! { <col gap="8pt 16pt" /> }.into_def();
    assert_eq!(tuple.layout.gap, text.layout.gap);
    assert_eq!(
        tuple.layout.gap,
        Gap::Split {
            vertical: Length::from(8.0),
            horizontal: Length::from(16.0),
        }
    );
    // One value is both axes, as the string form is.
    assert_eq!(
        view! { <col gap=(12,) /> }.into_def().layout.gap,
        Gap::both(12.0)
    );
}

/// A value that is not a tuple is still an ordinary expression: the tuple spelling diverts nothing
/// else, so a spacing built in Rust keeps working and keeps its own type errors.
#[test]
fn a_value_that_is_not_a_tuple_is_untouched() {
    let built = Padding::sides()
        .top(1.0)
        .right(2.0)
        .bottom(3.0)
        .left(4.0)
        .call();
    assert_eq!(
        view! { <g p={built} /> }.into_def().padding,
        setter(|g| g.p(built)).padding
    );
    assert_eq!(
        view! { <g p=8 /> }.into_def().padding,
        setter(|g| g.p(8.0)).padding
    );
}

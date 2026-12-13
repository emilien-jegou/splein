// Responsibility: Proof that one import is the whole vocabulary — the tags, their values, their props.

//! The gate `roadmap/crate.md` C9 asks for on the vocabulary's own door.
//!
//! A peer crate that ships tags takes `riode-primitives` and nothing else, so everything it may
//! name has to be reachable from `riode_primitives::prelude`: the `view!` macro and the tags it
//! lowers, the paint values a slot takes built by hand, the prop record a wrapper spreads, and the
//! engine names a tag author writes beside them (`IntoElement`, `Signal`, `Color`) — which is why
//! this prelude starts with the engine's.
//!
//! What the assertions are for: an import that resolves proves the *paths*, and a value compared
//! against another proves the imported name is the type it claims to be rather than something that
//! happens to share its spelling.

use riode_primitives::prelude::*;

#[test]
fn one_import_names_a_paint_and_the_axis_model() {
    // A paint built by hand — the half the grammar macro (`fill!("…")`) covers from the crate root.
    // `Paint::solid`, `Fill` and `Color` all arrived in one glob, and the value carries the colour.
    let ink = Paint::solid(0x101014);
    assert_eq!(
        ink,
        Paint::solid(Color::hex(0x101014)),
        "two spellings of one colour are one paint"
    );
    assert_ne!(
        ink,
        Paint::solid(0x202020),
        "and a different colour is a different paint"
    );

    // The axis model is unconditional: a scrolling box is a box, so `ScrollAxis` arrives whatever
    // the feature table says about the `<scroll>` component.
    assert!(
        ScrollAxis::Vertical.moves() && ScrollAxis::Both.moves() && !ScrollAxis::None.moves(),
        "an axis moves unless it is `none`"
    );
}

#[test]
fn one_import_builds_a_view_of_three_tags() {
    // The compile gate: `view!`, `<g>`, `<text>`, `text` the builder and `GroupProps` all came from
    // the one import above. A missing name here is a peer that cannot write a tag.
    let props = GroupProps::new();
    let built: Element = view! {
        <g key={"probe"} {..props} fill={Paint::solid(0x101014)} w=200.0 h=50.0>
            <text fs=12>"words"</text>
        </g>
    }
    .into_element();
    // The key is the one thing an `Element` answers about itself from outside, so it is what a
    // built view can be asserted against — and it is also the proof that the spread and the three
    // tags lowered onto a real element rather than merely parsing.
    assert_eq!(
        built.key(),
        Some(Key::new("probe")),
        "the view built the box the page stated"
    );
}

#[test]
fn the_other_slots_builders_arrive_with_the_tags() {
    // `stroke`, `shadow` and `mask` are the slots a wrapper states by hand beside `fill=`. They are
    // here so a peer needs no second import for them; the value's own fields are what proves the
    // imported name is the type rather than something that shares its spelling.
    let edge = Stroke::new(2.0, Color::hex(0x33333A));
    assert_eq!(
        edge.width,
        riode_core::foundation::Measure::from(2.0),
        "the width a stroke was built with"
    );
    assert_eq!(edge.color, Color::hex(0x33333A), "and its ink");

    // A spread record is the third: `{..props}` replays its ops onto a box, so a record with none
    // must leave the box's definition buildable — the assertion is that this line has a value at
    // all, and the spread in the view above is what proves the type is the one a tag accepts.
    let spread: riode_core::dsl::ContainerDef = GroupProps::new().apply_to(group().w(120.0)).into_def();
    assert!(
        spread.bindings.children.is_none_or(|kids| kids.is_empty()),
        "a box with no children states none, spread record or not"
    );
}

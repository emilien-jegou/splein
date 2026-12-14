// Responsibility: Proof of the flow bundle — it carries the child-flow vocabulary, it composes
// in authored order against a spread, and it leaves the tag's own axis alone.

use super::{flow_props, row};
use riode_core::foundation::{
    Alignment, Direction, Distribution, Gap, Length, Px, Track, TrackList, Wrap,
};
use riode_primitives_macros::view;

/// The bundle's whole job: the words a `<g>` refuses are here, applied in write order.
#[test]
fn the_flow_bundle_carries_the_flow_vocabulary() {
    let def = flow_props()
        .gap(12.0)
        .justify(Distribution::Center)
        .items(Alignment::Center)
        .apply_to(row::build())
        .into_def();
    assert_eq!(def.layout.gap.vertical_px(), 12.0, "`gap` reaches the layout");
    assert_eq!(def.layout.distribution, Distribution::Center, "`justify` too");
    assert_eq!(def.layout.alignment, Alignment::Center, "and `items`");
}

/// A spread applies at its position, so an attribute written after it wins — and it cannot
/// change which axis the tag states, because the axis is not in the bundle.
#[test]
fn a_spread_composes_in_authored_order() {
    let flow = flow_props().gap(12.0).justify(Distribution::Center);
    let def = view! { <col {..flow} gap=2.0 /> }.into_def();
    assert_eq!(
        def.layout.gap.vertical_px(),
        2.0,
        "the attribute after the spread overrides it"
    );
    assert_eq!(
        def.layout.distribution,
        Distribution::Center,
        "the rest of the spread still applies"
    );
    assert_eq!(
        def.layout.direction,
        Direction::Vertical,
        "the tag keeps the axis it states"
    );
}

/// The literal spelling is the same bundle: `flow_props! { … }` is the chain as pairs.
#[test]
fn the_literal_form_matches_the_builder_form() {
    let literal = crate::g::flow_props! { gap: 6.0, items: Alignment::End };
    let built = flow_props().gap(6.0).items(Alignment::End);
    let a = literal.apply_to(row::build()).into_def();
    let b = built.apply_to(row::build()).into_def();
    assert_eq!(a.layout.gap.vertical_px(), b.layout.gap.vertical_px());
    assert_eq!(a.layout.alignment, b.layout.alignment);
}

/// The flow vocabulary's **string** spellings, each written once.
///
/// The schema flags these props `LITERAL`, which means a string value is routed to
/// `group::syntax::<name>` at macro time. `cols` and `content` were flagged that way with no
/// module behind them, so the documented spelling did not compile — this test is the compile
/// that keeps the flag honest for the whole category.
#[test]
fn every_flow_prop_accepts_its_string_spelling() {
    let layout = view! {
        <row
            gap="8pt 16pt"
            gap-x="8pt"
            gap-y="6pt"
            justify="between"
            items="center"
            content="between"
            cols="repeat(auto, 180pt)"
            rows="120pt | fill"
            auto-rows="160pt"
            auto-cols="50%"
        >
            "x"
        </row>
    }
    .into_def()
    .layout;
    assert_eq!(layout.gap, Gap::Split {
            vertical: Length::from(8.0),
            horizontal: Length::from(16.0),
        }, "the documented pair");
    // One 180px track repeated to the width: the count is what a `cols` states today.
    assert_eq!(
        layout.cols,
        Some(TrackList::from("repeat(auto, 180pt)")),
        "the string door and the attribute are one grammar"
    );
    let ten = layout.cols.as_ref().expect("cols").count(Px::from(1920.0), 0.0);
    assert_eq!(ten, 10, "1920 / 180 rounds down to ten tracks");
    assert_eq!(layout.rows, Some(TrackList::from("120pt | fill")));
    // The implicit tracks: one track each, past the lists above — a length and a ratio, on the same
    // grammar as a list and a different *shape*, so a list of them is a compile error.
    assert_eq!(layout.auto_rows, Some(Track::Fixed(160.0)), "the implicit vertical track");
    assert_eq!(layout.auto_cols, Some(Track::Percent(0.5)), "and its horizontal twin");
    assert_eq!(layout.content, Some(Distribution::SpaceBetween));
    assert_eq!(layout.distribution, Distribution::SpaceBetween);
    assert_eq!(layout.alignment, Alignment::Center);
    // `wrap` is the *other* way to cut the main axis, so it gets its own box: beside `cols` the
    // macro refuses it, and `rows` above rides along because it is the cross axis.
    let wrapped = view! { <row wrap="auto">"x"</row> }.into_def().layout;
    assert_eq!(wrapped.wrap, Wrap::Auto);
    // The same word on a `<col>`: a vertical wrap is the same machinery, so the prop is symmetrical
    // on both tags rather than a `<row>` fact.
    let vertical = view! { <col wrap="auto">"x"</col> }.into_def().layout;
    assert_eq!(vertical.wrap, Wrap::Auto);

    // `place` is the both-axes shorthand, so it gets its own box: written beside `justify` it
    // would simply win, which is a different assertion.
    let placed = view! { <row place="center">"x"</row> }.into_def().layout;
    assert_eq!(placed.distribution, Distribution::Center);
    assert_eq!(placed.alignment, Alignment::Center);
}

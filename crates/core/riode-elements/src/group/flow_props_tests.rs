// Responsibility: Proof of the flow bundle — it carries the child-flow vocabulary, it composes
// in authored order against a spread, and it leaves the tag's own axis alone.

use super::{flow_props, row};
use riode_core::foundation::{Alignment, Direction, Distribution};
use riode_elements_macros::view;

/// The bundle's whole job: the words a `<g>` refuses are here, applied in write order.
#[test]
fn the_flow_bundle_carries_the_flow_vocabulary() {
    let def = flow_props()
        .gap(12.0)
        .justify(Distribution::Center)
        .items(Alignment::Center)
        .apply_to(row::build())
        .into_def();
    assert_eq!(def.layout.gap.main_px(), 12.0, "`gap` reaches the layout");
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
        def.layout.gap.main_px(),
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
    assert_eq!(a.layout.gap.main_px(), b.layout.gap.main_px());
    assert_eq!(a.layout.alignment, b.layout.alignment);
}

// Responsibility: Proves the one verdict — the three ownership refusals, and the silence a component earns.

use super::{accepts, Mismatch, Verdict};

/// The sentence the macro prints for a flow property on a box that states no axis.
const FLOW_REASON: &str =
    "`gap` states how a container's children flow, so it belongs to `<col>`/`<row>`, not `<g>`";

#[test]
fn a_flow_property_on_an_axis_less_group_is_elsewhere() {
    assert_eq!(
        accepts("g", "gap"),
        Verdict::Elsewhere(Mismatch::FlowNeedsAnAxisTag)
    );
    assert_eq!(
        accepts("group", "justify"),
        Verdict::Elsewhere(Mismatch::FlowNeedsAnAxisTag),
        "`<group>` is a box too, under its other spelling"
    );
    // A viewport states its axis with `axis=`, so the flow vocabulary is its own fact.
    assert_eq!(accepts("scroll", "justify"), Verdict::Accepted);
    assert_eq!(accepts("row", "gap"), Verdict::Accepted);
    assert_eq!(accepts("col", "items"), Verdict::Accepted);
}

#[test]
fn an_axis_keyword_belongs_to_the_tag_and_not_to_a_group() {
    assert_eq!(
        accepts("row", "col"),
        Verdict::Elsewhere(Mismatch::AxisAlreadyStated),
        "a tag that presets its axis does not take another"
    );
    assert_eq!(
        accepts("g", "row"),
        Verdict::Elsewhere(Mismatch::AxisNeedsAnAxisTag),
        "a content box states no axis at all"
    );
}

#[test]
fn the_reason_is_one_sentence_for_both_readers() {
    let Verdict::Elsewhere(mismatch) = accepts("g", "gap") else {
        panic!("a flow property on `<g>` is refused");
    };
    assert_eq!(mismatch.reason("g", "gap"), FLOW_REASON);

    // The macro prefixes its own tag; the editor does not. The sentence between them is this one.
    assert_eq!(
        format!("view!: {}", mismatch.reason("g", "gap")),
        "view!: `gap` states how a container's children flow, so it belongs to `<col>`/`<row>`, not `<g>`"
    );
}

#[test]
fn a_name_outside_the_tables_on_a_builtin_tag_is_unknown_not_refused() {
    assert_eq!(accepts("g", "hihg"), Verdict::Unknown);
    // The three things that are not the tables' to give away.
    assert_eq!(accepts("row", "text:fs"), Verdict::Accepted, "a namespace owns it");
    assert_eq!(accepts("row", "on:click"), Verdict::Accepted, "an event owns it");
    assert_eq!(accepts("image", "src"), Verdict::Accepted, "the element owns it");
    assert_eq!(accepts("video", "fit"), Verdict::Accepted, "the element owns it");
}

#[test]
fn a_component_is_never_judged() {
    // `Card` is not a builtin tag: its arguments live in the app's crate, so a name the tables do not
    // carry says nothing about it.
    assert_eq!(accepts("Card", "hihg"), Verdict::Accepted);
    assert_eq!(accepts("Card", "gap"), Verdict::Accepted);
}

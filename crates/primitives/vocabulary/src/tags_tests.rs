// Responsibility: The tag table's own tests — one row per kind, the flags that partition the eleven, and the absence rule.

use super::*;

#[test]
fn every_shipped_tag_names_an_item() {
    for row in TAGS {
        assert!(
            !row.item.is_empty(),
            "`{}` names no item, so the lowering has nothing to call",
            row.name
        );
    }
}

/// The partition the lowering branches on: a tag is one kind, never two — and a *runtime* element is
/// no kind at all, because it owns no props of the element domain and lowers by its item alone.
#[test]
fn the_kinds_do_not_overlap() {
    for row in TAGS {
        let kinds = [GROUP, LEAF, TEXT, COMPONENT]
            .iter()
            .filter(|flag| row.flags & **flag != 0)
            .count();
        let expected = usize::from(row.flags & RUNTIME == 0);
        assert_eq!(kinds, expected, "`{}` is {kinds} kinds", row.name);
    }
}

/// `<col>`/`<row>` are the containers that state their axis; `<g>`/`<group>` are the box that does
/// not, and that difference is what makes `gap` legal on one and refused on the other.
#[test]
fn the_axis_presets_are_the_containers_that_state_their_axis() {
    assert!(axis_preset_tag("col"));
    assert!(axis_preset_tag("row"));
    assert!(!axisless_group_tag("col"));
    assert!(axisless_group_tag("g"));
    assert!(axisless_group_tag("group"));
    // A viewport states its axis on the tag, so the flow vocabulary is its to write.
    assert!(!axisless_group_tag("scroll"));
    assert!(!axisless_group_tag("text"));
}

/// The main-axis track property is the tag's own axis, and the cross-axis one is not it.
#[test]
fn the_main_track_property_follows_the_tags_axis() {
    assert_eq!(main_track_property("row"), Some("cols"));
    assert_eq!(main_track_property("col"), Some("rows"));
    // A box that states no axis has no main axis to name a property after.
    for name in ["g", "group", "scroll", "text", "Card"] {
        assert_eq!(main_track_property(name), None, "`{name}`");
    }
}

/// A tag the table does not name is a component of the caller's, and case says nothing about it.
#[test]
fn an_unnamed_tag_is_a_component_and_no_kind() {
    for name in ["Slider", "slider", "my_thing"] {
        assert!(tag(name).is_none(), "`{name}` is nobody's row");
        assert!(!group_tag(name));
        assert!(!component_tag(name));
        assert!(!element_tag(name));
        assert!(!sized_tag(name));
    }
}

/// The viewport is a row of its own because the vocabulary only it may state (`axis`, `overscroll`)
/// is refused everywhere else — the flag is that permission, one row instead of one literal.
#[test]
fn the_viewport_row_owns_the_viewport_vocabulary() {
    let scroll = tag("scroll").expect("the viewport is shipped");
    assert!(viewport_tag("scroll"));
    assert!(element_tag("scroll"));
    assert_eq!(scroll.item, "group", "the viewport preset is the group element");
    for name in ["g", "col", "row", "text"] {
        assert!(!viewport_tag(name), "`{name}` is not a viewport");
    }
}

/// `<img>` and `<image>` are one element, and the run is the only `TEXT` row.
#[test]
fn the_two_spellings_of_the_image_share_one_item() {
    assert_eq!(tag("img").unwrap().item, tag("image").unwrap().item);
    assert!(image_tag("img") && image_tag("image") && image_tag("svg"));
    assert!(!image_tag("vec"));
    assert_eq!(TAGS.iter().filter(|row| text_tag(row.name)).count(), 1);
}

/// The parser is told which tags hold raw text before it parses; the list is the table's, and `<svg>`
/// is the only markup the elements take verbatim — the run element's body is RSX (it holds `<span>`s),
/// which is why it is not on this list.
#[test]
fn the_raw_text_list_is_the_table() {
    let raw: Vec<_> = raw_text_tags().collect();
    assert_eq!(raw, ["svg"], "an `<svg>` body is markup, a `<text>` body is not");
    assert!(markup_tag("svg"));
    assert!(
        !markup_tag("text"),
        "a run of text is not a document to parse"
    );
}

/// A portal is the one tag that answers in the runtime crate.
#[test]
fn the_portal_is_the_runtime_row() {
    assert!(runtime_tag("portal"));
    assert!(!runtime_tag("g"));
    assert_eq!(tag("portal").unwrap().item, "dsl::portal");
}

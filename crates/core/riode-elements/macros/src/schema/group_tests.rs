// Responsibility: Verifies the `<g>` property table's categories and its removed names.

use super::*;

#[test]
fn layer_is_a_literal_property_t2_3() {
    assert!(group_literal_property("layer"), "layer=\"overlay\" lowers through the group syntax");
}

/// The split that makes `<g>` a content box: the child-flow vocabulary is a separate
/// category, and the axis is separate from it because a viewport may choose one at runtime.
#[test]
fn the_flow_vocabulary_is_its_own_category() {
    for name in ["gap", "gap_x", "gap_y", "justify", "items", "place", "cols", "content", "flow_wrap"] {
        assert!(flow_property(name), "`{name}` states a flow");
        assert!(!axis_property(name), "`{name}` is not the axis");
    }
    for name in ["col", "row"] {
        assert!(axis_property(name), "`{name}` selects the axis");
        assert!(!flow_property(name), "the axis is not flow vocabulary");
    }
    // Layout, paint and interaction stay on every container, `<g>` included.
    for name in ["w", "h", "p", "m", "z", "fill", "on_click", "text_fs"] {
        assert!(!flow_property(name) && !axis_property(name), "`{name}` is not flow");
    }
}

/// `align` was the one-enum both-axes spelling T2.1 replaced with `place`. A name left in the
/// table with no setter behind it passes the grammar and then fails at the caller, so the
/// container must name its replacement instead.
#[test]
fn the_bare_align_points_at_place() {
    assert!(!group_builtin("align"), "`align` is not a container property");
    for tag in ["g", "col", "row"] {
        assert_eq!(super::super::removed_longhand(tag, "align"), Some("place"));
    }
    assert_eq!(
        super::super::removed_longhand("text", "align"),
        None,
        "`<text align>` is the text element's own property"
    );
}

/// The viewport category: the words that say *that* a box scrolls, and which way.
///
/// `<scroll>` alone may state them. `scroll_offset_x`/`_y` are deliberately outside it — they
/// are the paint translation the viewport's content wrapper uses, which any box may also use.
#[test]
fn the_viewport_vocabulary_is_its_own_category() {
    for name in ["axis", "overscroll", "scrollable"] {
        assert!(viewport_property(name), "`{name}` is a viewport word");
        assert!(!flow_property(name), "`{name}` does not state a flow");
        assert!(!axis_property(name), "`{name}` is not the `col`/`row` flag");
    }
    for name in ["scroll_offset_x", "scroll_offset_y", "gap", "fill", "text_fs"] {
        assert!(!viewport_property(name), "`{name}` is not viewport-only");
    }
    // `scroll=` is gone: the tag states its axis.
    assert!(!group_builtin("scroll"), "`scroll` is not an attribute any more");
    assert_eq!(super::super::removed_longhand("g", "scroll"), Some("`axis=` on `<scroll>`"));
}

// Responsibility: The property table's own tests — the categories that make `<g>` a content box, the
// namespaces it declares, and the rows whose setter differs from their name.

use super::*;

#[test]
fn the_table_declares_every_category_at_least_once() {
    // A category with no row is a flag nobody can reach, and a flag is what the macro branches on.
    for flag in [BUILTIN, LITERAL, CONDITIONAL, FLOW, AXIS, VIEWPORT] {
        assert!(
            GROUP_PROPERTIES.iter().any(|property| property.flags & flag != 0),
            "no row carries flag {flag}"
        );
    }
}

/// The split that makes `<g>` a content box: the child-flow vocabulary is a separate category, and
/// the axis is separate from it because a viewport may choose one at runtime.
#[test]
fn the_flow_vocabulary_is_its_own_category() {
    for name in ["gap", "gap_x", "gap_y", "justify", "items", "place", "cols", "content", "flow_wrap"] {
        assert!(flow(name), "`{name}` states a flow");
        assert!(!axis(name), "`{name}` is not the axis");
    }
    for name in ["col", "row"] {
        assert!(axis(name), "`{name}` selects the axis");
        assert!(!flow(name), "the axis is not flow vocabulary");
    }
    // Layout, paint and interaction stay on every container, `<g>` included.
    for name in ["w", "h", "p", "m", "z", "fill", "on_click", "text_fs"] {
        assert!(!flow(name) && !axis(name), "`{name}` is not flow");
    }
}

/// The viewport category: the words that say *that* a box scrolls, and which way.
///
/// `<scroll>` alone may state them. `scroll_offset_x`/`_y` are deliberately outside it — they are the
/// paint translation the viewport's content wrapper uses, which any box may also use.
#[test]
fn the_viewport_vocabulary_is_its_own_category() {
    for name in ["axis", "overscroll", "scrollable"] {
        assert!(viewport(name), "`{name}` is a viewport word");
        assert!(!flow(name), "`{name}` does not state a flow");
        assert!(!axis(name), "`{name}` is not the `col`/`row` flag");
    }
    for name in ["scroll_offset_x", "scroll_offset_y", "gap", "fill", "text_fs"] {
        assert!(!viewport(name), "`{name}` is not viewport-only");
    }
    assert!(!builtin("scroll"), "`scroll` is not an attribute any more");
}

/// A namespace derived from the table is the same list read twice, so a member exists exactly when
/// its row does.
#[test]
fn a_namespace_is_the_rows_it_prefixes() {
    let members = names_with_prefix("text");
    assert!(members.contains(&"fs"), "{members:?}");
    assert!(declares("text_fs"));
    assert!(!declares("text_nothing"));
    assert!(declares("fill"), "a flat property is a row");
    assert!(!declares("on_click"), "events are the namespace's, not the table's");
}

/// Two rows name a mode rather than take a value, so a conditional write on them must not hand the
/// setter an argument.
#[test]
fn the_axis_rows_take_no_value() {
    for name in ["col", "row"] {
        let property = conditional(name).expect("the axis is conditional");
        assert_eq!(property.setter, name);
        assert!(!property.takes_value, "`{name}` names a mode");
    }
    // A value-taking conditional row answers with its own name as the setter.
    let padding = conditional("p").expect("p is conditional");
    assert_eq!(padding.setter, "p");
    assert!(padding.takes_value);
    // A literal-only row is not conditional at all, and neither is a paint row: `fill` is decided at
    // build time by the grammar, not by a signal.
    assert_eq!(conditional("shadow"), None);
    assert_eq!(conditional("fill"), None);
}

/// The `text:` grammar list is the text element's property paths verbatim; the two tags share one
/// grammar, so a name on one side has to mean the same on the other.
#[test]
fn the_text_grammar_list_names_the_text_properties() {
    for name in ["color", "fs", "font_family", "text_shadow", "wrap"] {
        assert!(text_literal(name), "`text:{name}` has a grammar");
        assert!(declares(&format!("text_{name}")), "`text_{name}` is a row");
    }
    assert!(!text_literal("nonsense"));
}

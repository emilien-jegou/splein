// Responsibility: The property table's own tests — the categories that make `<g>` a content box, the
// namespaces it declares, and the rows whose setter differs from their name.

use super::surface::{body_owned, body_owned_names, surface_names, surface_slot, SURFACE};
use super::*;

#[test]
fn the_table_declares_every_category_at_least_once() {
    // A category with no row is a flag nobody can reach, and a flag is what the macro branches on.
    for flag in [BUILTIN, LITERAL, GATED, FLOW, AXIS, VIEWPORT] {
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
    for name in ["color", "fs", "font_family", "glyph_shadow", "wrap"] {
        assert!(text_literal(name), "`text:{name}` has a grammar");
        assert!(declares(&format!("text_{name}")), "`text_{name}` is a row");
    }
    assert!(!text_literal("nonsense"));
}

/// The routing answer: which grammar macro a literal lowers through, and how it is called.
///
/// It is one question with three answers, and the difference between them is the arity of the macro
/// call — a size prop's macro takes the property's name as well as the value, because one macro
/// serves both axes. The distinction is worth a test because it used to be a boolean in the macro
/// crate plus a second lookup its lowerer made by name, and the two could disagree.
#[test]
fn the_grammar_routes_are_one_question_with_three_answers() {
    assert_eq!(group_grammar("fill"), Some(Grammar::Group));
    assert_eq!(group_grammar("p"), Some(Grammar::Group));
    assert_eq!(group_grammar("w"), Some(Grammar::Sized));
    assert_eq!(group_grammar("h"), Some(Grammar::Sized));
    assert_eq!(group_grammar("nonsense"), None);
    // A row with no grammar is a value, not a literal to parse.
    assert_eq!(group_grammar("on_click"), None);

    assert_eq!(text_grammar("color"), Some(Grammar::Text));
    assert_eq!(text_grammar("glyph_shadow"), Some(Grammar::Text));
    assert_eq!(text_grammar("nonsense"), None);
    // The `text:` namespace is a prefix on the attribute, not part of the name: a container's
    // `text:color` and a `<text color=…>` ask the same question and get the same answer.
    assert_eq!(text_grammar("w"), None, "a size is the container's grammar, not text's");
}

/// The size vocabulary is two names and no more.
///
/// A size answers the conditional question by being a size: the macro's `conditional_group_property`
/// maps it to itself, so `if @open { w=320 }` is `w(320)` under a gate like any other gated name. The
/// three consts that used to say so (`supports_conditional_layout`, `conditional_setter`, `gated`)
/// always returned the same answer, so they said nothing the name does not.
#[test]
fn the_size_vocabulary_is_two_names() {
    assert_eq!(Size::ALL.len(), 2);
    for prop in Size::ALL {
        assert_eq!(size(prop.name()), Some(*prop));
    }
    assert_eq!(size("nonsense"), None);
}

/// The painted slots: the rows the element crate does not implement, so their identity is a marker
/// type in `riode-primitives`. A component tag delivers these to its root node instead of refusing
/// them, and the set is read from the table rather than listed a second time.
#[test]
fn the_painted_slots_are_the_literal_rows_the_element_does_not_implement() {
    for name in ["fill", "stroke", "outline", "shadow", "mask", "rounded", "opacity", "filter", "shape", "squircle"] {
        assert!(painted(name), "`{name}` is a painted slot");
        assert!(literal(name), "`{name}` takes a grammar");
        assert!(!builtin(name), "`{name}` is not implemented by the element");
    }
    // Everything the element owns is not a slot, even when it takes a grammar: a size is a value on
    // the surface, `role` is a node fact, and `text_fs` belongs to the `text:` namespace.
    for name in ["w", "h", "role", "text_fs", "scrollbar", "transform"] {
        assert!(!painted(name), "`{name}` is not a painted slot");
    }
}

/// The surface classification: the names a component tag may state, and the names it must leave to
/// the body. They are disjoint — a name in both lists would be generated *and* refused — and every
/// surface name is one the table knows about, either as a row (`m`, `bind_ref`) or as a size
/// (`w`, `h`, which the table states in its own size vocabulary).
#[test]
fn the_surface_and_the_body_owned_names_do_not_overlap() {
    for name in surface_names() {
        assert!(
            body_owned(name).is_none(),
            "`{name}` is both a surface slot and the body's"
        );
        assert!(
            declares(name) || size(name).is_some(),
            "`{name}` is a surface name the table does not know"
        );
    }
    for name in body_owned_names() {
        assert!(
            surface_slot(name).is_none(),
            "`{name}` is both the body's and a surface slot"
        );
    }
    // The three behaviours are all reachable, which is what a generated setter's shape depends on.
    for (name, slot) in SURFACE {
        assert_eq!(surface_slot(name), Some(*slot));
    }
}

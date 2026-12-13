// Responsibility: Proof that the linked tables answer the four questions completion asks, and that a declared component joins them.

use super::Vocabulary;
use crate::overlay::{Argument, Declared};

/// The vocabulary is the DSL's own: the tags a `view!` writes are there, and an invented tag is not.
#[test]
fn the_builtin_vocabulary_is_the_dsl() {
    let vocabulary = Vocabulary::builtin();
    for tag in ["g", "row", "col", "text", "img", "scroll"] {
        assert!(vocabulary.tag(tag).is_some(), "`<{tag}>` is not known");
    }
    assert!(vocabulary.tag("div").is_none());
    assert!(vocabulary.tags().count() > 5);
}

/// A container's attributes include the flow vocabulary; a box that states no axis is not offered
/// `gap`, because the macro refuses it there.
#[test]
fn flow_properties_belong_to_an_axis() {
    let vocabulary = Vocabulary::builtin();
    let row = vocabulary.attributes("row");
    let plain = vocabulary.attributes("g");
    assert!(row.iter().any(|attribute| attribute.name == "gap"));
    assert!(
        !plain.iter().any(|attribute| attribute.name == "gap"),
        "`gap` on `<g>` is a spelling the macro refuses"
    );
    // and the shared vocabulary is on both
    for name in ["w", "h", "fill"] {
        assert!(
            row.iter().any(|attribute| attribute.name == name),
            "`{name}` missing on row"
        );
        assert!(
            plain.iter().any(|attribute| attribute.name == name),
            "`{name}` missing on g"
        );
    }
}

/// The categories a completion shows come from the table's own flag words, not from a second list.
#[test]
fn a_tag_states_the_table_categories() {
    let vocabulary = Vocabulary::builtin();
    let row = vocabulary.tag("row").expect("`<row>` is a tag");
    assert_eq!(row.kinds, vec!["group", "axis-preset"]);
    let scroll = vocabulary.tag("scroll").expect("`<scroll>` is a tag");
    assert_eq!(scroll.kinds, vec!["group", "viewport"]);
}

/// A declared component is a tag like any other: it completes, and its arguments do — minus the
/// children slot, which is not an attribute.
#[test]
fn a_declared_component_offers_its_arguments() {
    let mut vocabulary = Vocabulary::builtin();
    vocabulary.declare(vec![Declared {
        tag: "Card".to_string(),
        arguments: vec![
            argument("title", "String"),
            Argument {
                children: true,
                ..argument("children", "Vec<Element>")
            },
        ],
    }]);
    assert!(vocabulary.tag("Card").is_some(), "a declared tag is a tag");
    let attributes = vocabulary.attributes("Card");
    let title = attributes
        .iter()
        .find(|attribute| attribute.name == "title")
        .expect("`title` is a Card argument");
    assert_eq!(title.detail, "String");
    assert!(
        !attributes.iter().any(|attribute| attribute.name == "children"),
        "children is not an attribute"
    );
    // The shared vocabulary is shared: a component's box is a box.
    assert!(attributes.iter().any(|attribute| attribute.name == "w"));
}

/// A declared tag never shadows a tag the DSL ships, and declaring the same tag twice replaces the
/// row rather than listing it twice.
#[test]
fn a_declaration_cannot_shadow_an_element() {
    let mut vocabulary = Vocabulary::builtin();
    vocabulary.declare(vec![Declared {
        tag: "row".to_string(),
        arguments: vec![argument("gutter", "u8")],
    }]);
    let row = vocabulary.tag("row").expect("`<row>` is still there");
    assert!(
        row.kinds.contains(&"axis-preset"),
        "the table's own row survived: {:?}",
        row.kinds
    );
    assert!(vocabulary.attributes("row").iter().any(|attribute| attribute.name == "gutter"));
    vocabulary.declare(vec![Declared {
        tag: "row".to_string(),
        arguments: vec![argument("gap", "u8")],
    }]);
    let attributes = vocabulary.attributes("row");
    let declared: Vec<&str> = attributes
        .iter()
        .filter(|attribute| attribute.name == "gutter" || attribute.name == "gap")
        .map(|attribute| attribute.name.as_str())
        .collect();
    assert_eq!(declared, vec!["gap"], "the second declaration replaced the first");
}

/// No tag offers a name twice: an editor filters a list, and a duplicate is a row that says nothing.
#[test]
fn every_tag_offers_each_name_once() {
    let vocabulary = Vocabulary::builtin();
    for tag in vocabulary.tags() {
        let attributes = vocabulary.attributes(&tag.name);
        let mut names: Vec<&str> = attributes
            .iter()
            .map(|attribute| attribute.name.as_str())
            .collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            total,
            "`<{}>` offers a repeated attribute",
            tag.name
        );
    }
}

/// The namespaces are prefixes with members: `text:` answers the members of `<text>`'s vocabulary.
#[test]
fn namespaces_carry_their_members() {
    let vocabulary = Vocabulary::builtin();
    let names: Vec<&str> = vocabulary
        .namespaces()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(names.contains(&"text"), "no `text:` namespace");
    assert!(!vocabulary.members("text").is_empty());
    assert!(vocabulary.members("nope").is_empty());
}

/// One argument row with nothing but a name and a type.
fn argument(name: &str, ty: &str) -> Argument {
    Argument {
        name: name.to_string(),
        ty: ty.to_string(),
        default: None,
        required: false,
        grammar: None,
        children: false,
    }
}

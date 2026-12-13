// Responsibility: Proof that the compiled-in inventories answer the four questions completion asks.

use super::Vocabulary;

/// The vocabulary loads from the committed inventories, and it is the real one: the tags a `view!`
/// writes are there, and an invented tag is not.
#[test]
fn the_embedded_vocabulary_is_the_dsl() {
    let vocabulary = Vocabulary::embedded();
    for tag in ["g", "row", "col", "text", "img", "scroll"] {
        assert!(vocabulary.tag(tag).is_some(), "`<{tag}>` is not in the inventory");
    }
    assert!(vocabulary.tag("div").is_none());
    assert!(vocabulary.tags().count() > 5);
}

/// A container's attributes include the flow vocabulary; a box that states no axis is not offered
/// `gap`, because the macro refuses it there.
#[test]
fn flow_properties_belong_to_an_axis() {
    let vocabulary = Vocabulary::embedded();
    let row = vocabulary.attributes("row");
    let plain = vocabulary.attributes("g");
    assert!(row.iter().any(|attribute| attribute.name == "gap"));
    assert!(
        !plain.iter().any(|attribute| attribute.name == "gap"),
        "`gap` on `<g>` is a spelling the macro refuses"
    );
    // and the shared vocabulary is on both
    for name in ["w", "h", "fill"] {
        assert!(row.iter().any(|attribute| attribute.name == name), "`{name}` missing on row");
        assert!(
            plain.iter().any(|attribute| attribute.name == name),
            "`{name}` missing on g"
        );
    }
}

/// A component tag completes its own arguments, with their types, and never the children slot.
#[test]
fn a_component_offers_its_arguments() {
    let vocabulary = Vocabulary::embedded();
    let attributes = vocabulary.attributes("Focusable");
    let trap = attributes
        .iter()
        .find(|attribute| attribute.name == "name")
        .expect("`name` is a Focusable argument");
    assert_eq!(trap.detail, "&'static str");
    assert!(
        !attributes.iter().any(|attribute| attribute.name == "children"),
        "children is not an attribute"
    );
}

/// The namespaces are prefixes with members: `text:` answers the members of `<text>`'s vocabulary.
#[test]
fn namespaces_carry_their_members() {
    let vocabulary = Vocabulary::embedded();
    let names: Vec<String> = vocabulary
        .namespaces()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(names.iter().any(|name| name == "text"), "no `text:` namespace");
    assert!(!vocabulary.members("text").is_empty());
    assert!(vocabulary.members("nope").is_empty());
}

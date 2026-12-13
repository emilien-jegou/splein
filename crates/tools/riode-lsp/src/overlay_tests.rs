// Responsibility: Proof that a workspace artifact is read as declared, and that a broken one declares nothing.

use super::parse;

/// A document in the shape `components_inventory.rs` renders: one component, two arguments, one of
/// which is the children slot.
const ARTIFACT: &str = r#"{
  "version": 1,
  "components": [
    {
      "tag": "Card",
      "krate": "my-app",
      "arguments": [
        { "name": "title", "type": "String", "required": true, "children": false },
        { "name": "children", "type": "Vec<Element>", "required": false, "children": true }
      ]
    }
  ]
}"#;

#[test]
fn a_declared_component_arrives_with_its_arguments() {
    let declared = parse(ARTIFACT);
    assert_eq!(declared.len(), 1);
    let card = &declared[0];
    assert_eq!(card.tag, "Card");
    assert_eq!(card.arguments.len(), 2);
    let title = &card.arguments[0];
    assert_eq!(title.name, "title");
    assert_eq!(title.ty, "String");
    assert!(title.required);
    assert!(!title.children);
    assert!(card.arguments[1].children, "the children slot keeps its flag");
    assert_eq!(title.card(), "`title: String` — required");
}

#[test]
fn a_broken_artifact_declares_nothing_rather_than_failing() {
    // An editor that refused to start because a generated file was half-written would be worse than
    // one that completes the DSL only, so every one of these is an empty list and not an error.
    for text in ["", "not json", "[]", "{}", r#"{ "components": 3 }"#] {
        assert!(parse(text).is_empty(), "`{text}` declared a component");
    }
}

#[test]
fn a_row_without_a_tag_or_a_name_is_dropped() {
    let text = r#"{ "components": [
        { "arguments": [{ "name": "orphan", "type": "u8" }] },
        { "tag": "Card", "arguments": [{ "type": "u8" }] }
    ] }"#;
    let declared = parse(text);
    assert_eq!(declared.len(), 1, "a component with no tag is not a tag");
    assert_eq!(declared[0].tag, "Card");
    assert!(
        declared[0].arguments.is_empty(),
        "an argument with no name is not an attribute"
    );
}

#[test]
fn an_argument_card_states_its_default_and_its_grammar() {
    let text = r#"{ "components": [{ "tag": "Chip", "arguments": [
        { "name": "tone", "type": "Tone", "default": "coral", "grammar": "tone" }
    ] }] }"#;
    let declared = parse(text);
    assert_eq!(
        declared[0].arguments[0].card(),
        "`tone: Tone` — defaults to `coral` — written as `tone`"
    );
}

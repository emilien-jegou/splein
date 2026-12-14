// Responsibility: Proof that the cursor scan names the tag, the prefix and the attributes already written.

use super::{context, Context};

fn at(text: &str, marker: &str) -> Context {
    let offset = text.find(marker).expect("the marker is in the text");
    context(text, offset)
}

/// Right after `<`, the cursor is completing a tag name.
#[test]
fn a_tag_name_is_completed_after_the_angle() {
    assert_eq!(
        at("<co| />", "|"),
        Context::TagName {
            prefix: "co".to_string()
        }
    );
    assert_eq!(
        at("<|", "|"),
        Context::TagName {
            prefix: String::new()
        }
    );
}

/// Inside an element, after whitespace, the cursor is completing an attribute of that tag.
#[test]
fn an_attribute_is_completed_inside_an_element() {
    assert_eq!(
        at("<row ga|", "|"),
        Context::Attribute {
            tag: "row".to_string(),
            prefix: "ga".to_string(),
            written: Vec::new(),
        }
    );
    // The attributes already stated are reported, so they are not offered twice.
    assert_eq!(
        at(r#"<row gap=8 cols="2pt" cl|"#, "|"),
        Context::Attribute {
            tag: "row".to_string(),
            prefix: "cl".to_string(),
            written: vec!["gap".to_string(), "cols".to_string()],
        }
    );
}

/// A `>` between the `<` and the cursor closes the element: the cursor is in the children, where an
/// attribute would be wrong to suggest.
#[test]
fn a_closed_element_is_not_an_attribute_position() {
    assert_eq!(at("<row gap=8 /> he|", "|"), Context::None);
    assert_eq!(at("view! { <row /> }|", "|"), Context::None);
    assert_eq!(at("|", "|"), Context::None);
}

/// Inside a string value the words belong: `w="fi|` is the size grammar, not a name.
#[test]
fn a_value_is_its_own_position() {
    assert_eq!(
        at(r#"<g w="fi|"#, "|"),
        Context::Value {
            tag: "g".to_string(),
            name: "w".to_string(),
            prefix: "fi".to_string(),
        }
    );
    // A namespaced name is still the attribute whose grammar reads the value.
    assert_eq!(
        at(r##"<g text:color="#f|"##, "|"),
        Context::Value {
            tag: "g".to_string(),
            name: "text:color".to_string(),
            prefix: "#f".to_string(),
        }
    );
    // A brace block is Rust: `w={…}` is the compiler's to complete, so this server says nothing there.
    assert_eq!(at(r#"<g w={|"#, "|"), Context::None);
    assert_eq!(at("view! {\n    <row>\n        {ite|", "|"), Context::None);
    // A value whose `=` is missing — a bare flag then a stray quote — suggests nothing rather than
    // inventing an attribute name.
    assert_eq!(at(r#"<g clip "fi|"#, "|"), Context::None);
    // …and the closing quote puts the cursor back in the attribute area.
    assert_eq!(
        at(r#"<g w="fill" ga|"#, "|"),
        Context::Attribute {
            tag: "g".to_string(),
            prefix: "ga".to_string(),
            written: vec!["w".to_string()],
        }
    );
}

/// A closing tag carries a name and no attributes.
#[test]
fn a_closing_tag_has_no_attribute_position() {
    assert_eq!(at("</ro|", "|"), Context::None);
}

/// A namespaced name is one token, so it completes as `text:fs` rather than `fs`.
#[test]
fn a_namespaced_name_is_one_token() {
    assert_eq!(
        at("<text text:f|", "|"),
        Context::Attribute {
            tag: "text".to_string(),
            prefix: "text:f".to_string(),
            written: Vec::new(),
        }
    );
}

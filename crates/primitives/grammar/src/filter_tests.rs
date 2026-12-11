// Responsibility: The filter grammar's tests — one member per function, the left-to-right list, the
// two CSS spellings (`deg`, the hyphen), and the refusals that name the word to write instead.

use super::{parse, Function};

fn one(input: &str) -> Function {
    let members = parse(input).expect("a member parses");
    assert_eq!(members.len(), 1, "one member: {input}");
    members[0]
}

#[test]
fn every_constructor_has_a_word() {
    assert_eq!(one("none"), Function::Identity);
    assert_eq!(one("grayscale"), Function::Grayscale);
    assert_eq!(one("saturate 0.5"), Function::Saturate(0.5));
    assert_eq!(one("brightness 2"), Function::Brightness(2.0));
    assert_eq!(one("contrast 1.5"), Function::Contrast(1.5));
    assert_eq!(one("invert 1"), Function::Invert(1.0));
}

#[test]
fn a_comma_list_keeps_its_order() {
    // Order is the grammar's meaning: the list applies left to right, so the
    // members must arrive in the order they were written.
    assert_eq!(
        parse("grayscale, saturate 0.5, hue-rotate 90deg").expect("a chain"),
        vec![
            Function::Grayscale,
            Function::Saturate(0.5),
            Function::HueRotate(90.0),
        ]
    );
}

#[test]
fn hue_rotate_names_the_unit_and_ignores_its_spelling() {
    assert_eq!(one("hue-rotate 90deg"), Function::HueRotate(90.0));
    assert_eq!(one("hue_rotate 90"), Function::HueRotate(90.0), "the `_` spelling");
    assert_eq!(one("Hue_Rotate 90DEG"), Function::HueRotate(90.0), "any case");
}

#[test]
fn an_empty_list_is_refused_rather_than_read_as_identity() {
    assert!(parse("").is_err());
    assert!(parse("   ").is_err());
}

/// The refusals name the word to write instead, because a filter that silently
/// does nothing is the failure mode this grammar exists to prevent.
#[test]
fn a_refusal_names_the_replacement() {
    let error = parse("grayscale 0.5").expect_err("grayscale takes no number");
    assert!(error.message().contains("saturate n"), "{error}");
    let error = parse("blur 4").expect_err("a blur is not a colour matrix");
    assert!(error.message().contains("`saturate n`"), "{error}");
    let error = parse("saturate").expect_err("a number is required");
    assert!(error.message().contains("needs a number"), "{error}");
    let error = parse("saturate fast").expect_err("not a number");
    assert!(error.message().contains("not a number"), "{error}");
    let error = parse("saturate 0.5 0.5").expect_err("one number per member");
    assert!(error.message().contains("at most one number"), "{error}");
}


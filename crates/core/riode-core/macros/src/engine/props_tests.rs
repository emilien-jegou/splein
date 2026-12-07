// Responsibility: Pins how a token stream becomes the one readable line a manifest carries.

use super::token_text;
use quote::quote;

/// Whitespace between tokens is not information: two tokens that would glue into a different token
/// keep their space, everything else closes up. A panel reads these strings, so `Option < String >`
/// is a bug and `Option<String>` is the type the author wrote.
#[test]
fn a_type_renders_as_its_source_spelling() {
    assert_eq!(token_text(&quote! { f32 }), "f32");
    assert_eq!(token_text(&quote! { Option<String> }), "Option<String>");
    assert_eq!(
        token_text(&quote! { Option<Vec<u32>> }),
        "Option<Vec<u32>>",
        "nested generics keep their closers apart"
    );
    assert_eq!(token_text(&quote! { &'static str }), "&'static str");
    assert_eq!(
        token_text(&quote! { Vec<Element> }),
        "Vec<Element>",
        "a path segment is not a word boundary to glue"
    );
}

/// A default expression is the author's text too, and a path is one token sequence rather than five.
#[test]
fn a_default_renders_as_the_expression_written() {
    assert_eq!(token_text(&quote! { 0.8 }), "0.8");
    assert_eq!(token_text(&quote! { -1.0 }), "-1.0");
    assert_eq!(
        token_text(&quote! { ::std::default::Default::default() }),
        "::std::default::Default::default()"
    );
    assert_eq!(
        token_text(&quote! { Some(4) }),
        "Some(4)",
        "a group carries its own delimiters"
    );
}

/// The one pair that must not touch: two word characters would become one identifier, so
/// `Option Option` stays two words where `Vec<Element>` does not.
#[test]
fn only_two_words_keep_a_space_between_them() {
    assert_eq!(token_text(&quote! { Option Option }), "Option Option");
    assert_eq!(token_text(&quote! { x y z }), "x y z");
}

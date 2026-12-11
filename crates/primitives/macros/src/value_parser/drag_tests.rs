// Responsibility: Proves the `drag=` literal is refused at expansion with the vocabulary quoted —
// the same parser `drag!(…)` uses, reached from the attribute.

use super::parse_drag;
use proc_macro2::Span;
use syn::LitStr;

fn parses(value: &str) -> Result<proc_macro2::TokenStream, String> {
    let prop = LitStr::new("drag", Span::call_site());
    let value = LitStr::new(value, Span::call_site());
    parse_drag(&prop, &value).map_err(|error| error.to_string())
}

/// The attribute's words are the macro's words: one parser, lowered to the spec's own chain.
#[test]
fn the_literal_lowers_to_the_spec_chain() {
    let tokens = parses("x snap=0,110,220 elastic=0.15 momentum").expect("a valid drag");

    let text = tokens.to_string();
    assert!(text.contains("DragSpec"), "{text}");
    assert!(text.contains("snap"), "{text}");
}

/// A misspelling is a build error, not a startup event, and the message quotes the value the author
/// wrote so the typo is found by reading the error.
#[test]
fn a_misspelled_word_is_refused_with_the_value_quoted() {
    let error = parses("x snapp=0,110").expect_err("an unknown word is refused");

    assert!(error.contains("`drag`"), "{error}");
    assert!(error.contains("x snapp=0,110"), "{error}");
}

/// An empty literal is the default spec, the same answer `drag!("")` gives: no axis word, no
/// decisions, and no reason to fail.
#[test]
fn an_empty_literal_is_the_default_spec() {
    let tokens = parses("").expect("the empty drag is valid");

    assert!(tokens.to_string().contains("DragSpec"), "{tokens}");
}

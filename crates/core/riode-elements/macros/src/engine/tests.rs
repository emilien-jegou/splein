// Responsibility: Protects root-node view lowering and its generated runtime paths.

use super::view_expand;
use proc_macro2::TokenStream as TokenStream2;
use std::str::FromStr;

#[test]
fn root_text_uses_the_shared_text_interpolation_lowering() {
    let input = TokenStream2::from_str("\"standalone text\"").unwrap();
    let rendered = view_expand(input).unwrap().to_string();
    // The path is read with its spacing removed: `to_string` puts a space between every token, and
    // how many it inserts is `proc-macro2`'s business, not this claim's. The string keeps its
    // spacing, because that is the value the author wrote.
    assert!(
        rendered
            .replace(' ', "")
            .contains("::riode::__contract::IntoElement"),
        "a root text node lowers through the shared text builder: {rendered}"
    );
    assert!(rendered.contains("\"standalone text\""));
    assert!(!rendered.contains("text_literal"));
}

#[test]
fn the_control_flow_tags_are_refused_with_the_rust_spelling() {
    // The tags were extractors that ran before the parser, so they never reached the element
    // lowering and had no reason to be named there. They reach it now, and the refusal has to say
    // what replaced each one: a parser that met `<if>` cold would tell the author that a component
    // type `if` does not exist, which is true about the wrong problem.
    for (input, named) in [
        (
            TokenStream2::from_str("<col><if open><text>\"a\"</text></if></col>").unwrap(),
            "`<if>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><match status><text>\"a\"</text></match></col>").unwrap(),
            "`<match>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><for rows><text>\"a\"</text></for></col>").unwrap(),
            "`<for>` is not a tag",
        ),
        (
            TokenStream2::from_str("<col><else></else></col>").unwrap(),
            "`<else>` is not a tag",
        ),
    ] {
        let error = view_expand(input).expect_err("the tag is refused");
        let message = error.to_string();
        assert!(message.contains(named), "{message}");
        assert!(
            message.contains("control flow is written as"),
            "the refusal names the replacement: {message}"
        );
    }
}

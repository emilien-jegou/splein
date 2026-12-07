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

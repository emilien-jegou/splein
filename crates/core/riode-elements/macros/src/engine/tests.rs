// Responsibility: Protects root-node view lowering and its generated runtime paths.

use super::view_expand;
use proc_macro2::TokenStream as TokenStream2;
use std::str::FromStr;

#[test]
fn root_text_uses_the_shared_text_interpolation_lowering() {
    let input = TokenStream2::from_str("\"standalone text\"").unwrap();
    let output = view_expand(input).unwrap().to_string();

    assert!(output.contains(":: riode :: internal :: IntoElement"));
    assert!(output.contains("\"standalone text\""));
    assert!(!output.contains("text_literal"));
}

// Responsibility: Lowers the `gap=` literal grammar — one value or a main/cross pair — at macro time.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `gap="8"` sets both axes; `gap="8 16"` is the positional pair, main first then cross — the
/// same order `p="10 20"` uses (T2.2).
///
/// Parsed here rather than left to `Gap::from(&str)` so a wrong value is a compile error that
/// names the prop, and so `gap` keeps the string spelling the DSL documents instead of the
/// single-value one the px grammar happens to accept.
pub(super) fn parse_gap(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let invalid = |why: &str| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{}`. {why}", prop.value(), raw),
        )
    };
    // A `px` suffix is what the px grammar accepted before `gap` had its own, so it stays.
    let strip = |value: &str| value.strip_suffix("px").unwrap_or(value).to_string();
    let values: Vec<String> = raw.split_whitespace().map(strip).collect();
    let mut values = values.iter();
    let first = values
        .next()
        .ok_or_else(|| invalid("Use a number, or a pair: `gap=\"8 16\"`."))?;
    let main: f32 = first
        .parse()
        .map_err(|_| invalid("Both values must be numbers of pixels."))?;
    match values.next() {
        None => Ok(quote! { ::riode::foundation::Gap::Fixed(#main) }),
        Some(second) => {
            let cross: f32 = second
                .parse()
                .map_err(|_| invalid("Both values must be numbers of pixels."))?;
            if values.next().is_some() {
                return Err(invalid("Use one value, or two: main first, then cross."));
            }
            if !main.is_finite() || !cross.is_finite() {
                return Err(invalid("Both values must be finite."));
            }
            Ok(quote! { ::riode::foundation::Gap::Split { main: #main, cross: #cross } })
        }
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    fn gap(value: &str) -> syn::Result<String> {
        parse_gap(
            &LitStr::new("gap", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', ""))
    }

    #[test]
    fn one_value_is_both_axes() {
        assert_eq!(gap("8").expect("one value parses"), "::riode::foundation::Gap::Fixed(8f32)");
    }

    #[test]
    fn two_values_are_main_then_cross() {
        assert_eq!(
            gap("8 16").expect("a pair parses"),
            "::riode::foundation::Gap::Split{main:8f32,cross:16f32}"
        );
    }

    #[test]
    fn a_px_suffix_is_accepted_on_each_value() {
        assert_eq!(gap("8px").expect("one value parses"), "::riode::foundation::Gap::Fixed(8f32)");
        assert_eq!(
            gap("8px 16px").expect("a pair parses"),
            "::riode::foundation::Gap::Split{main:8f32,cross:16f32}"
        );
    }

    #[test]
    fn a_wrong_value_names_the_grammar() {
        for (value, expected) in [
            ("", "Use a number"),
            ("wide", "must be numbers"),
            ("8 wide", "must be numbers"),
            ("8 16 24", "main first, then cross"),
        ] {
            let error = gap(value).expect_err(&format!("`{value}` is refused"));
            assert!(
                error.to_string().contains(expected),
                "`{value}`: got `{error}`"
            );
        }
    }
}

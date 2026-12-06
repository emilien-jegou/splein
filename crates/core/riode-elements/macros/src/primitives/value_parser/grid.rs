// Responsibility: Lowers the `cols=` literal grammar to a `GridCols` value at macro time.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `cols="3"` or `cols="repeat(auto-fit, 180)"` → a `GridCols` expression.
///
/// The grammar is `riode-grammar::grid`'s — the same one `GridCols::from_str` reads — so the count,
/// both repeat modes and the two refusals (a zero count, a non-finite minimum) are one answer. The
/// run-time reader used to accept both refusals, which is the divergence that moved this.
pub(super) fn parse_grid(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let cols = quote! { ::riode::foundation::GridCols };
    let spec = riode_grammar::grid::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(match spec {
        riode_grammar::grid::Spec::Count(count) => quote! { #cols::Count(#count) },
        riode_grammar::grid::Spec::Fit { min } => quote! { #cols::Fit { min: #min } },
        riode_grammar::grid::Spec::Fill { min } => quote! { #cols::Fill { min: #min } },
    })
}

#[cfg(test)]
mod grid_tests {
    use super::*;

    fn grid(value: &str) -> syn::Result<String> {
        parse_grid(
            &LitStr::new("cols", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', ""))
    }

    #[test]
    fn a_count_is_a_fixed_column_count() {
        assert_eq!(
            grid("3").expect("a count parses"),
            "::riode::foundation::GridCols::Count(3u32)"
        );
    }

    #[test]
    fn repeat_auto_fit_and_auto_fill_carry_the_minimum() {
        assert_eq!(
            grid("repeat(auto-fit, 180)").expect("auto-fit parses"),
            "::riode::foundation::GridCols::Fit{min:180f32}"
        );
        assert_eq!(
            grid("repeat(auto-fill, 120)").expect("auto-fill parses"),
            "::riode::foundation::GridCols::Fill{min:120f32}"
        );
    }

    #[test]
    fn whitespace_around_the_grammar_is_ignored() {
        assert!(grid("  3  ").is_ok());
        assert!(grid(" repeat( auto-fit , 180 ) ").is_ok());
    }

    /// The vocabulary lives in `riode-grammar`, which tests it exhaustively; what this module owes
    /// is that a failure names the *prop* the author wrote.
    #[test]
    fn a_refusal_names_the_prop() {
        for value in ["three", "0", "repeat(auto, 180)", "repeat(auto-fit, wide)"] {
            let error = grid(value).expect_err(&format!("`{value}` is refused"));
            let message = error.to_string();
            assert!(
                message.contains("`cols`") && message.contains(value.trim()),
                "`{value}`: expected a message naming the prop, got `{message}`"
            );
        }
    }
}

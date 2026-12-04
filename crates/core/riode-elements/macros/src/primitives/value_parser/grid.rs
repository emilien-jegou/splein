// Responsibility: Lowers the `cols=` literal grammar to a `GridCols` value at macro time.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `cols="3"`, `cols="repeat(auto-fit, 180)"` or `cols="repeat(auto-fill, 120)"` — the same
/// grammar `grid-template-columns` repeats use, minus the tracks (no spans, no named lines).
///
/// Parsed here rather than in `GridCols::from(&str)` so a wrong value is a compile error naming
/// the prop and the accepted spellings, like every other literal grammar.
pub(super) fn parse_grid(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let trimmed = raw.trim();
    let invalid = |why: String| syn::Error::new(input.span(), format!("invalid value for `{}`: `{}`. {why}", prop.value(), raw));

    if let Some(rest) = trimmed
        .strip_prefix("repeat(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let (mode, min) = rest.split_once(',').ok_or_else(|| {
            invalid(String::from("Use `repeat(auto-fit, <min>)` or `repeat(auto-fill, <min>)`."))
        })?;
        let min: f32 = min.trim().parse().map_err(|_| {
            invalid(String::from("The repeat minimum must be a number of pixels."))
        })?;
        if !min.is_finite() {
            return Err(invalid(String::from("The repeat minimum must be finite.")));
        }
        return Ok(match mode.trim() {
            "auto-fit" => quote! { ::riode::foundation::GridCols::Fit { min: #min } },
            "auto-fill" => quote! { ::riode::foundation::GridCols::Fill { min: #min } },
            other => {
                return Err(invalid(format!(
                    "Use `auto-fit` or `auto-fill`, not `{other}`."
                )))
            }
        });
    }

    let count: u32 = trimmed
        .parse()
        .map_err(|_| invalid(String::from("Use a count (`cols=\"3\"`) or `repeat(auto-fit, <min>)`.")))?;
    if count == 0 {
        return Err(invalid(String::from(
            "A column count starts at 1.",
        )));
    }
    Ok(quote! { ::riode::foundation::GridCols::Count(#count) })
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

    /// Each rejection names the prop and the accepted spellings, because a literal grammar's
    /// whole value is the error message it produces.
    #[test]
    fn every_wrong_spelling_names_the_grammar() {
        for (value, expected) in [
            ("three", "Use a count"),
            ("0", "starts at 1"),
            ("repeat(auto, 180)", "Use `auto-fit` or `auto-fill`"),
            ("repeat(auto-fit, wide)", "must be a number"),
            ("repeat(auto-fit)", "Use `repeat(auto-fit, <min>)`"),
        ] {
            let error = grid(value).expect_err(&format!("`{value}` is refused"));
            let message = error.to_string();
            assert!(
                message.contains("cols") && message.contains(expected),
                "`{value}`: expected a message naming the grammar, got `{message}`"
            );
        }
    }
}

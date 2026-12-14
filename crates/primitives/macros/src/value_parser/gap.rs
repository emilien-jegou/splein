// Responsibility: Lowers the `gap=` literal grammar — one value or a rows/columns pair — at macro time.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `gap="8pt"` sets both axes; `gap="8pt 16pt"` is CSS's pair — rows first, then columns.
///
/// Parsed in `riode-grammar`, by the *same* function `Gap::from` calls. The two
/// paths used to disagree — the compiler accepted a suffix the run-time parser
/// refused on the pair form — so one gap compiled and then panicked at startup.
/// One spec, two renderers: tokens here, a value there.
pub(super) fn parse_gap(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let spec = riode_grammar::gap::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let vertical = spec.vertical;
    Ok(match spec.horizontal {
        None => quote! { ::riode::foundation::Gap::both(#vertical) },
        Some(horizontal) => quote! {
            ::riode::foundation::Gap::Split {
                vertical: ::riode::foundation::Px::from(#vertical),
                horizontal: ::riode::foundation::Px::from(#horizontal),
            }
        },
    })
}

#[cfg(test)]
mod gap_tests {
    use super::*;

    /// The lowered tokens, as one string with its spacing removed — the shape a caller reads.
    ///
    /// `TokenStream::to_string` renders a trailing comma where `quote!` happens to leave one, so the
    /// trailing `,}` is trimmed too: what this test is about is the value type the grammar means,
    /// not which build of `proc-macro2` printed it.
    fn gap(value: &str) -> syn::Result<String> {
        parse_gap(
            &LitStr::new("gap", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', "").replace(",}", "}"))
    }

    #[test]
    fn the_lowering_is_the_value_type_the_grammar_means() {
        assert_eq!(
            gap("8pt 16pt").expect("a stated pair parses"),
            "::riode::foundation::Gap::Split{vertical:::riode::foundation::Px::from(8f32),horizontal:::riode::foundation::Px::from(16f32)}"
        );
        // A gap is a distance, so a written length names its unit: the bare pair is the *unquoted*
        // spelling's, not the string's.
        assert!(
            gap("8 16").is_err(),
            "a written length with no unit is refused"
        );
    }

    /// A gap is laid out, so a device unit is refused here rather than converted — the failure
    /// names the reason, and the prop the author wrote.
    #[test]
    fn a_device_unit_is_refused_by_name() {
        let error = gap("8px").expect_err("a gap is laid out");
        assert!(error.to_string().contains("`gap`"), "{error}");
        assert!(error.to_string().contains("device unit"), "{error}");
    }

    /// The vocabulary lives in `riode-grammar`, which tests it exhaustively; what
    /// this module owes is that a failure names the *prop* the author wrote.
    #[test]
    fn a_refusal_names_the_prop() {
        let error = gap("8pt 16pt 24pt").expect_err("three values are refused");
        assert!(error.to_string().contains("`gap`"), "{error}");
        assert!(error.to_string().contains("one value or two"), "{error}");
    }
}

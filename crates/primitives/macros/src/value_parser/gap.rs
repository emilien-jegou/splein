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
    let vertical = distance(spec.vertical, prop, input)?;
    Ok(match spec.horizontal {
        None => quote! { ::riode::foundation::Gap::both(#vertical) },
        Some(horizontal) => {
            let horizontal = distance(horizontal, prop, input)?;
            quote! {
                ::riode::foundation::Gap::Split {
                    vertical: #vertical,
                    horizontal: #horizontal,
                }
            }
        }
    })
}

/// One axis as the tokens for a `Length`: points or device pixels, and the difference survives to
/// layout instead of being resolved at the door.
fn distance(
    measure: riode_grammar::length::Measure,
    prop: &LitStr,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    Ok(match measure {
        riode_grammar::length::Measure::Points(points) => {
            let points = super::scalar::finite_number(points.get(), input.span(), prop, input)?;
            quote! { ::riode::foundation::Length::points_value(#points) }
        }
        riode_grammar::length::Measure::Pixels(pixels) => {
            let pixels = super::scalar::finite_number(pixels.get(), input.span(), prop, input)?;
            quote! { ::riode::foundation::Length::pixels(#pixels) }
        }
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
            "::riode::foundation::Gap::Split{vertical:::riode::foundation::Length::points_value(8.0),horizontal:::riode::foundation::Length::points_value(16.0)}"
        );
        // A gap is a distance, so a written length names its unit: the bare pair is the *unquoted*
        // spelling's, not the string's.
        assert!(
            gap("8 16").is_err(),
            "a written length with no unit is refused"
        );
    }

    /// A device pixel is one of the two units a gap takes, and it reaches layout still a pixel: the
    /// token is the device constructor, not a number resolved at the door.
    #[test]
    fn a_device_unit_survives_to_layout() {
        assert_eq!(
            gap("8px").expect("a gap takes a device pixel"),
            "::riode::foundation::Gap::both(::riode::foundation::Length::pixels(8.0))"
        );
    }

    /// A share is refused by name, and the sentence says why: a gap's share would be of the
    /// container's own box, which is a decision nobody has made.
    #[test]
    fn a_share_is_refused_by_name() {
        let error = gap("5%").expect_err("a gap takes no share");
        assert!(error.to_string().contains("`gap`"), "{error}");
        assert!(error.to_string().contains("not a share"), "{error}");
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

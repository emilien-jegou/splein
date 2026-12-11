// Responsibility: Renders the filter grammar's `Spec` into `ColorMatrix` constructor expressions, at
// macro time.

use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_primitives_grammar::filter::Function;
use syn::LitStr;

/// `filter="saturate 0.5"` → a `ColorMatrix` expression.
///
/// The grammar is `riode-grammar`'s — the same list `ColorMatrix::from_str` reads — so the
/// attribute, `filter!("…")` and a string that only exists at run time are one vocabulary. What
/// lives here is only the rendering: one constructor call per member, composed last-first so the
/// list applies left to right, exactly as CSS `filter: a b` does.
pub(super) fn parse_filter(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let matrix: syn::Path = syn::parse_str("::riode_primitives::primitives::effects::ColorMatrix")
        .expect("the ColorMatrix path is valid");
    let raw = input.value();
    // A holed filter keeps its fixed members and re-parses at read time — `ColorMatrix` is the one
    // value type on this side of the crate with a runtime `FromStr`, so it is the second grammar the
    // holes reach.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                match <#matrix as ::std::str::FromStr>::from_str(&rendered) {
                    Ok(value) => value,
                    Err(_) => #matrix::identity(),
                }
            }))
        });
    }
    let members = riode_primitives_grammar::filter::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    // The attribute's contract is one `ColorMatrix`, so from the second member on each constructor
    // wraps the one before it: `a, b` renders as `b.compose(&a)`, and `compose` is the matrix
    // product that applies its argument first.
    let mut composed: Option<TokenStream2> = None;
    for function in members {
        let call = match function {
            Function::Identity => quote! { #matrix::identity() },
            Function::Grayscale => quote! { #matrix::grayscale() },
            Function::Saturate(value) => {
                let value = finite_number(value, input.span(), prop, input)?;
                quote! { #matrix::saturate(#value) }
            }
            Function::Brightness(value) => {
                let value = finite_number(value, input.span(), prop, input)?;
                quote! { #matrix::brightness(#value) }
            }
            Function::Contrast(value) => {
                let value = finite_number(value, input.span(), prop, input)?;
                quote! { #matrix::contrast(#value) }
            }
            Function::Invert(value) => {
                let value = finite_number(value, input.span(), prop, input)?;
                quote! { #matrix::invert(#value) }
            }
            Function::HueRotate(degrees) => {
                let degrees = finite_number(degrees, input.span(), prop, input)?;
                quote! { #matrix::hue_rotate(#degrees) }
            }
        };
        composed = Some(match composed {
            None => call,
            Some(inner) => quote! { #call.compose(&#inner) },
        });
    }
    composed.ok_or_else(|| {
        syn::Error::new(
            input.span(),
            format!("`{}=\"{raw}\"`: an empty filter list", prop.value()),
        )
    })
}

#[cfg(test)]
mod filter_hole_tests {
    use super::*;
    use proc_macro2::Span;

    fn lowered(value: &str) -> String {
        parse_filter(
            &LitStr::new("filter", Span::call_site()),
            &LitStr::new(value, Span::call_site()),
        )
        .expect("the filter lowers")
        .to_string()
    }

    /// A holed filter re-parses at read time and falls back to the identity — the matrix that changes
    /// nothing — so a value that stops parsing paints the box rather than vanishing it.
    #[test]
    fn a_hole_lowers_to_a_dynamic_matrix() {
        let tokens = lowered("grayscale, saturate {amount}");
        assert!(tokens.contains("Prop :: Dynamic"), "built at read time: {tokens}");
        assert!(tokens.contains("FromStr"), "through the same parser: {tokens}");
        assert!(tokens.contains("identity"), "falling back to no filter: {tokens}");
    }

    /// And a hole-free literal keeps the macro-time path: one constructor call per member, no
    /// closure and no runtime parse.
    #[test]
    fn a_literal_stays_compile_time() {
        let tokens = lowered("grayscale, saturate 0.5");
        assert!(!tokens.contains("Prop :: Dynamic"), "no closure: {tokens}");
        assert!(!tokens.contains("FromStr"), "no runtime parse: {tokens}");
    }
}

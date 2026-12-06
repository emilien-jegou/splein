// Responsibility: Renders the filter grammar's `Spec` into `ColorMatrix` constructor expressions, at
// macro time.

use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_grammar::filter::Function;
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
    let members = riode_grammar::filter::parse(&raw).map_err(|error| {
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

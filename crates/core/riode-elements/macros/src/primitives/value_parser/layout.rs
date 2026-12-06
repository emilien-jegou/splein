// Responsibility: Renders the size grammar's `Spec` and the box-spacing grammar's, at macro time.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{LitStr, Path};

/// `w="100vw"` → `<ty>::Vw(1.0)`, and the same words `Size::from_str` accepts.
///
/// The grammar is `riode-grammar::sizing`'s — the keywords, the five units as ratios, the `px` suffix
/// — so the attribute and the run-time twin cannot disagree again. They did: the attribute accepted
/// `w="100px"` and `Size::from("100px")` panicked.
pub(super) fn parse_size(syntax: SizeSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let ty = &syntax.ty;
    let prop = &syntax.prop;
    let raw = input.value();
    let spec = riode_grammar::sizing::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let number = |value: f32| finite_number(value, input.span(), prop, input);
    Ok(match spec {
        riode_grammar::sizing::Spec::Fixed(px) => {
            let px = number(px)?;
            quote! { #ty::Fixed(#px) }
        }
        riode_grammar::sizing::Spec::Percent(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Percent(#ratio) }
        }
        riode_grammar::sizing::Spec::Vw(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vw(#ratio) }
        }
        riode_grammar::sizing::Spec::Vh(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vh(#ratio) }
        }
        riode_grammar::sizing::Spec::Vmin(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vmin(#ratio) }
        }
        riode_grammar::sizing::Spec::Vmax(ratio) => {
            let ratio = number(ratio)?;
            quote! { #ty::Vmax(#ratio) }
        }
        riode_grammar::sizing::Spec::Fit => quote! { #ty::Fit },
        riode_grammar::sizing::Spec::Fill => quote! { #ty::Fill },
        riode_grammar::sizing::Spec::Fold => quote! { #ty::Fold },
    })
}

pub(super) fn parse_box_spacing(
    prop: &LitStr,
    ty: &Path,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = input.value();
    // One parser, in `riode-grammar`, the same one `Padding::from`/`Margin::from` call: the
    // attribute and the `&str` twin cannot disagree about what a box spacing is again.
    let spec = riode_grammar::box_spacing::parse(&raw)
        .map_err(|error| {
            syn::Error::new(
                input.span(),
                format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
            )
        })?;
    let (top, right, bottom, left) = (
        finite_number(spec.top, input.span(), prop, input)?,
        finite_number(spec.right, input.span(), prop, input)?,
        finite_number(spec.bottom, input.span(), prop, input)?,
        finite_number(spec.left, input.span(), prop, input)?,
    );
    // Each arity lowers to the constructor that *is* that declaration, rather than to a struct
    // literal: the four-sided types carry a per-side `rank` (CSS's own precedence, `all` < axis <
    // side), so a literal would have to invent one and a later `px=` could no longer win over
    // `p="10 20"`. The three-value form needs no arm of its own — the grammar fills
    // `right == left`, so `sides` is exactly what `"10 20 30"` means.
    Ok(match spec.arity {
        riode_grammar::box_spacing::Arity::All => quote! { #ty::all(#top) },
        riode_grammar::box_spacing::Arity::Axis => quote! { #ty::symmetric(#top, #right) },
        riode_grammar::box_spacing::Arity::Sides => {
            quote! { #ty::sides(#top, #right, #bottom, #left) }
        }
    })
}


// Responsibility: Parses size and box-spacing literals.

use super::model::*;
use super::scalar::{finite_number, normalize};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{LitStr, Path};

pub(super) fn parse_size(syntax: SizeSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let ty = &syntax.ty;
    let prop = &syntax.prop;
    let raw = input.value();
    let value = raw.trim();
    let word = normalize(value);

    // The keywords first: they are the whole value, so no unit arithmetic
    // applies. `fill-min` is `fold`'s CSS name and `stretch` is `fill`'s.
    //
    // The words are normalised, so the comparisons are against the *stripped*
    // spelling: `fill-min`, `fill_min` and `fillmin` all arrive here as
    // `fillmin`, and `stretch` stays one word.
    let keyword = match word.as_str() {
        "fill" | "stretch" => Some(quote! { #ty::Fill }),
        "fit" => Some(quote! { #ty::Fit }),
        "fold" | "fillmin" => Some(quote! { #ty::Fold }),
        _ => None,
    };
    if let Some(keyword) = keyword {
        return Ok(keyword);
    }

    // The unit grammars. Each is a number and a suffix; the suffix decides the
    // variant, and the ratio variants divide by 100 because `100vw` means "the
    // whole window width". This is the same list `Size::from` accepts — the
    // literal grammar is the authority for both paths (see
    // `roadmap/grammars.md`), so it must not be the narrower of the two.
    let variants: [(&str, TokenStream2); 4] = [
        ("vw", quote! { #ty::Vw }),
        ("vh", quote! { #ty::Vh }),
        ("vmin", quote! { #ty::Vmin }),
        ("vmax", quote! { #ty::Vmax }),
    ];
    for (suffix, constructor) in &variants {
        if let Some(text) = word.strip_suffix(suffix) {
            let ratio = ratio_value(text, prop, input)?;
            let ratio = finite_number(ratio, input.span(), prop, input)?;
            return Ok(quote! { #constructor(#ratio) });
        }
    }
    if let Some(text) = word.strip_suffix('%') {
        let ratio = ratio_value(text, prop, input)?;
        let ratio = finite_number(ratio, input.span(), prop, input)?;
        return Ok(quote! { #ty::Percent(#ratio) });
    }
    let px = word.strip_suffix("px").unwrap_or(&word).trim();
    let px = px.parse::<f32>().map_err(|_| invalid_size(prop, input))?;
    let px = finite_number(px, input.span(), prop, input)?;
    Ok(quote! { #ty::Fixed(#px) })
}

/// A percentage or viewport-unit number, as the ratio the variant stores.
fn ratio_value(text: &str, prop: &LitStr, input: &LitStr) -> syn::Result<f32> {
    let number = text.trim().parse::<f32>().map_err(|_| invalid_size(prop, input))?;
    Ok(number / 100.0)
}

fn invalid_size(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "invalid value for `{}`: `{}`. Use `fill` (`stretch`), `fit`, `fold` (`fill-min`), \
             a pixel value, a percentage, or `vw`/`vh`/`vmin`/`vmax`.",
            prop.value(),
            input.value()
        ),
    )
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


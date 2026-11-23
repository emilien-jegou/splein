// Responsibility: Parses size and box-spacing literals.

use super::model::*;
use super::scalar::{finite_number, normalize};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{LitStr, Path};

pub(super) fn parse_size(syntax: SizeSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let fill = &syntax.fill;
    let fit = &syntax.fit;
    let fold = &syntax.fold;
    let fixed = &syntax.fixed;
    let percent_constructor = &syntax.percent;
    let raw = input.value();
    let value = raw.trim();
    let size = match normalize(value).as_str() {
        "fill" | "stretch" => quote! { #fill },
        "fit" => quote! { #fit },
        "fold" => quote! { #fold },
        _ if value.ends_with('%') => {
            let percent = value[..value.len() - 1]
                .trim()
                .parse::<f32>()
                .map_err(|_| invalid_size(&syntax.prop, input))?;
            let percent = finite_number(percent / 100.0, input.span(), &syntax.prop, input)?;
            quote! { #percent_constructor(#percent) }
        }
        _ => {
            let px = value.strip_suffix("px").unwrap_or(value).trim();
            let px = px
                .parse::<f32>()
                .map_err(|_| invalid_size(&syntax.prop, input))?;
            let px = finite_number(px, input.span(), &syntax.prop, input)?;
            quote! { #fixed(#px) }
        }
    };
    Ok(size)
}

fn invalid_size(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "invalid value for `{}`: `{}`. Use `fill`, `fit`, `fold`, a pixel value, or a percentage.",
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
    let values = raw
        .split_whitespace()
        .map(|value| value.strip_suffix("px").unwrap_or(value).parse::<f32>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid_box_spacing(prop, input))?;
    if !(1..=4).contains(&values.len()) {
        return Err(invalid_box_spacing(prop, input));
    }
    let top = values[0];
    let (right, bottom, left) = match values.as_slice() {
        [_] => (top, top, top),
        [_, x] => (*x, top, *x),
        [_, x, b] => (*x, *b, *x),
        [_, r, b, l] => (*r, *b, *l),
        _ => unreachable!(),
    };
    let (top, right, bottom, left) = (
        finite_number(top, input.span(), prop, input)?,
        finite_number(right, input.span(), prop, input)?,
        finite_number(bottom, input.span(), prop, input)?,
        finite_number(left, input.span(), prop, input)?,
    );
    Ok(quote! {
        #ty {
            top: #top,
            right: #right,
            bottom: #bottom,
            left: #left,
        }
    })
}

fn invalid_box_spacing(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "invalid value for `{}`: `{}`. Use one to four pixel values.",
            prop.value(),
            input.value()
        ),
    )
}

// Responsibility: Parses scalar numeric and boolean property values.

use super::model::*;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn normalize(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .replace(['-', '_', ' '], "")
}

pub(super) fn finite_number(
    value: f32,
    span: proc_macro2::Span,
    prop: &LitStr,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    if !value.is_finite() {
        return Err(syn::Error::new(
            span,
            format!(
                "invalid value for `{}`: `{}`. Expected a finite number.",
                prop.value(),
                input.value()
            ),
        ));
    }
    let literal = syn::LitFloat::new(&format!("{value:?}"), span);
    Ok(quote! { #literal })
}

pub(super) fn parse_px(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let value = raw
        .trim()
        .strip_suffix("px")
        .unwrap_or(raw.trim())
        .trim()
        .parse::<f32>()
        .map_err(|_| {
            syn::Error::new(
                input.span(),
                format!(
                    "invalid value for `{}`: `{}`. Expected a number with optional `px`.",
                    prop.value(),
                    raw
                ),
            )
        })?;
    finite_number(value, input.span(), prop, input)
}

pub(super) fn parse_number(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let value = raw.trim().parse::<f32>().map_err(|_| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. Expected a number.",
                prop.value(),
                raw
            ),
        )
    })?;
    finite_number(value, input.span(), prop, input)
}

pub(super) fn parse_bool(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let value = input.value();
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Ok(quote! { true }),
        "false" | "no" | "off" => Ok(quote! { false }),
        _ => Err(syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. Expected `true` or `false`.",
                prop.value(),
                input.value()
            ),
        )),
    }
}

pub(super) fn parse_integer(syntax: IntegerSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let value = input.value().trim().parse::<i64>().map_err(|_| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. Expected an integer.",
                syntax.prop.value(),
                input.value()
            ),
        )
    })?;
    let min = syntax.min.base10_parse::<i64>()?;
    let max = syntax.max.base10_parse::<i64>()?;
    if !(min..=max).contains(&value) {
        return Err(syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. Expected an integer in {}..={}.",
                syntax.prop.value(),
                input.value(),
                min,
                max
            ),
        ));
    }
    let suffix = syntax.suffix.value();
    let literal = syn::LitInt::new(&format!("{value}{suffix}"), input.span());
    Ok(quote! { #literal })
}

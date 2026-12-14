// Responsibility: Parses numeric ratios and unit-bearing values.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn parse_ratio(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let value = if let Some((numerator, denominator)) =
        raw.split_once('/').or_else(|| raw.split_once(':'))
    {
        let numerator = numerator.trim().parse::<f32>();
        let denominator = denominator
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| *value != 0.0);
        numerator.ok().zip(denominator).map(|(a, b)| a / b)
    } else {
        raw.trim().parse::<f32>().ok()
    }
    .ok_or_else(|| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. Use a number, `a/b`, or `a:b`.",
                prop.value(),
                raw
            ),
        )
    })?;
    finite_number(value, input.span(), prop, input)
}

pub(super) fn parse_numeric_unit(
    syntax: NumericUnitSyntax,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let trimmed = raw.trim();
    // The longest suffix wins, and the empty suffix is a suffix: a property that declares none makes a
    // bare number a refusal, which is how `lh` and `ls` say "state your unit".
    let Some((suffix, constructor, scale)) = syntax
        .units
        .iter()
        .filter(|(suffix, _, _)| trimmed.ends_with(&suffix.value()))
        .max_by_key(|(suffix, _, _)| suffix.value().len())
    else {
        return Err(syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. {}",
                syntax.prop.value(),
                raw,
                syntax.help.value()
            ),
        ));
    };
    let number = trimmed[..trimmed.len() - suffix.value().len()].trim();
    let value = number.parse::<f32>().map_err(|_| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{}`. {}",
                syntax.prop.value(),
                raw,
                syntax.help.value()
            ),
        )
    })?;
    let value = value * scale.base10_parse::<f32>()?;
    let value = finite_number(value, input.span(), &syntax.prop, input)?;
    Ok(quote! { #constructor(#value) })
}

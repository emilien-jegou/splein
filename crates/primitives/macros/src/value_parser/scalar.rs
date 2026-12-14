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

/// A laid-out length — the door every scalar length property reads through.
///
/// The property is *arranged*, not painted, so `pt` says the unit out loud and `px` is refused: a box
/// that grows because the display did is a box authored against one machine. The door itself is the
/// vocabulary's answer, not this function's, so `x="12"` and `min-w=120` cannot disagree; and a
/// property whose row says it measures nothing is a **refusal**, not a default — a grammar declared
/// on a name the table does not classify is a missing row, and silently reading it as a distance is
/// how the next one goes unnoticed.
pub(super) fn parse_length(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let name = prop.value();
    if !riode_vocabulary::extent(&name).arranged() {
        return Err(syn::Error::new(
            prop.span(),
            format!(
                "`{name}` has a laid-out length grammar and its vocabulary row says it is not one: a \
                 length here is points, so the row must be `Allocation` or `Distance`"
            ),
        ));
    }
    let points = riode_grammar::length::arranged(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{name}`: {}",
                riode_grammar::length::refusal(error, &raw, "a length").message()
            ),
        )
    })?;
    finite_number(points, input.span(), prop, input)
}

/// A length as the `Measure` expression a paint payload takes, **keeping its unit**.
///
/// The unit cannot be resolved while the macro expands: `1px` is one pixel of the surface the frame
/// is drawn on, and no surface exists yet. So the token names the variant and the number, and the
/// pass divides by `Geo::density` at paint time.
pub(super) fn measure(
    value: riode_grammar::Measure,
    prop: &LitStr,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let (variant, number) = match value {
        riode_grammar::Measure::Points(points) => (quote! { Points }, points.get()),
        riode_grammar::Measure::Pixels(pixels) => (quote! { Pixels }, pixels.get()),
    };
    let number = finite_number(number, input.span(), prop, input)?;
    Ok(quote! {
        ::riode::foundation::Measure::#variant(::riode::foundation::Finite::constant(#number))
    })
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

/// The nine CSS weight names, and the `wght` value each one stands for.
///
/// A word is resolved here, at macro time, so `fw="bold"` costs nothing at run time and the setter
/// keeps taking the `u16` the shaper wants. The names are CSS's own — an author who writes
/// `semibold` in a stylesheet writes it here too — and the two spellings of each (`semibold` and
/// `demi-bold`, say) normalize to the same entry.
const WEIGHTS: &[(&str, u16)] = &[
    ("thin", 100),
    ("hairline", 100),
    ("extralight", 200),
    ("ultralight", 200),
    ("light", 300),
    ("normal", 400),
    ("regular", 400),
    ("book", 400),
    ("medium", 500),
    ("semibold", 600),
    ("demibold", 600),
    ("bold", 700),
    ("extrabold", 800),
    ("ultrabold", 800),
    ("black", 900),
    ("heavy", 900),
];

/// A type weight: a CSS name, or the `wght` number a variable font takes.
///
/// The number is refused outside `1..=1000` — the OpenType range — rather than clamped, because a
/// weight outside it is a typo (`fw="9000"`) and a silent 1000 would hide it.
pub(super) fn parse_weight(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let normalized = normalize(&raw);
    let weight = match WEIGHTS.iter().find(|(name, _)| *name == normalized) {
        Some((_, weight)) => *weight,
        None => {
            let number = normalized.parse::<u16>().map_err(|_| {
                syn::Error::new(
                    input.span(),
                    format!(
                        "invalid value for `{}`: `{}`. Expected a weight name ({} … black) or a \
                         number in 1..=1000.",
                        prop.value(),
                        raw,
                        WEIGHTS[0].0
                    ),
                )
            })?;
            if !(1..=1000).contains(&number) {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "invalid value for `{}`: `{}`. A weight is in 1..=1000.",
                        prop.value(),
                        raw
                    ),
                ));
            }
            number
        }
    };
    let literal = syn::LitInt::new(&format!("{weight}u16"), input.span());
    Ok(quote! { #literal })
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

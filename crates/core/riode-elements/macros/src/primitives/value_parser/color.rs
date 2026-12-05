// Responsibility: Parses property-supplied color literals.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn parse_color(syntax: ColorSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let normalized = raw.trim().to_ascii_lowercase();
    if let Some((_, color)) = syntax
        .named
        .iter()
        .find(|(name, _)| name.value() == normalized)
    {
        return Ok(quote! { #color });
    }
    let Some(hex) = normalized.strip_prefix('#') else {
        return Err(invalid_color(&syntax.prop, input));
    };
    let hex_constructor = &syntax.hex;
    let rgba_constructor = &syntax.rgba;
    // `#abc` is `#aabbcc` — the shorthand every stylesheet accepts and the first
    // spelling anyone writes. `Color::from` learned it and this path did not, so
    // the same value was a compile error here and a fine colour there; the
    // literal grammar is the authority, so it learns the runtime's spelling
    // rather than the runtime losing it.
    let expanded = if matches!(hex.len(), 3 | 4) {
        hex.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        hex.to_string()
    };
    let hex = expanded.as_str();
    let parsed = u32::from_str_radix(hex, 16)
        .ok()
        .filter(|_| matches!(hex.len(), 6 | 8))
        .ok_or_else(|| invalid_color(&syntax.prop, input))?;
    if hex.len() == 6 {
        return Ok(quote! { #hex_constructor(#parsed) });
    }
    let (r, g, b, a) = (
        ((parsed >> 24) & 255) as f32 / 255.0,
        ((parsed >> 16) & 255) as f32 / 255.0,
        ((parsed >> 8) & 255) as f32 / 255.0,
        (parsed & 255) as f32 / 255.0,
    );
    let (r, g, b, a) = (
        finite_number(r, input.span(), &syntax.prop, input)?,
        finite_number(g, input.span(), &syntax.prop, input)?,
        finite_number(b, input.span(), &syntax.prop, input)?,
        finite_number(a, input.span(), &syntax.prop, input)?,
    );
    Ok(quote! { #rgba_constructor(#r, #g, #b, #a) })
}

fn invalid_color(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "invalid value for `{}`: `{}`. Use a named color or a hex color like `#RRGGBB` or `#RRGGBBAA`.",
            prop.value(),
            input.value()
        ),
    )
}

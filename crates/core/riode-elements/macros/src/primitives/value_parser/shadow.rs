// Responsibility: Parses the shadow literal grammar — plain, inset,
// elevation, none, and layered — into a `Shadow` expression, at macro time.

use super::paint::{parse_length, parse_single_color, shadow_error};
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `shadow="0 8 32 0 #00000060"` → a `Shadow` expression.
///
/// The CSS `box-shadow` grammar with the additions the stage actually has:
/// `inset`, Material's one-number `elevation` form, `none`, and layered
/// shadows — top-level commas, one layer each. The stage is one shadow per
/// node with one colour, so a later layer may carry lengths only; a colour or
/// spread on one is refused by name.
pub(super) fn parse_shadow(
    prop: &LitStr,
    input: &LitStr,
    base: TokenStream2,
) -> syn::Result<TokenStream2> {
    // `base` is the shadow TYPE the grammar lowers to: the box stage's
    // `ShadowProp` chain for a box, `scene::glyph_shadow` for a run.
    let raw = input.value();
    let trimmed = raw.trim();
    if trimmed == "none" {
        return Ok(quote! { #base::elevation(0.0) });
    }
    let shadow = base;
    let mut inset = false;
    let mut layers = Vec::new();
    for piece in trimmed.split(',') {
        let mut layer = piece.trim();
        if let Some(rest) = layer.strip_prefix("inset ") {
            if inset {
                return Err(syn::Error::new(
                    input.span(),
                    format!("`{}=\"{}\"`: `inset` is stated twice", prop.value(), raw),
                ));
            }
            inset = true;
            layer = rest.trim();
        }
        layers.push(layer.to_string());
    }
    if layers.is_empty() {
        return Err(shadow_error(prop, input));
    }
    // Material's one-number form: `4` is an elevation, not an x offset.
    if layers.len() == 1 {
        if let Ok(elevation) = layers[0].parse::<f32>() {
            let base = quote! { #shadow::elevation(#elevation) };
            return Ok(with_inset(base, inset));
        }
    }
    let mut parsed = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        let tokens: Vec<&str> = layer
            .split(|c: char| c.is_whitespace())
            .filter(|t| !t.is_empty())
            .collect();
        let lengths = match tokens.as_slice() {
            [ox, oy, blur] => (ox, oy, blur, None),
            [ox, oy, blur, fourth] => match fourth.parse::<f32>() {
                // The only ambiguity CSS itself has: a length is a spread;
                // a colour is picked up from the layer below.
                Ok(spread) => (ox, oy, blur, Some(spread)),
                Err(_) if fourth.starts_with('#') => (ox, oy, blur, None),
                Err(_) => return Err(shadow_error(prop, input)),
            },
            [ox, oy, blur, spread, color] if color.starts_with('#') => {
                let spread = parse_length(spread).ok_or_else(|| shadow_error(prop, input))?;
                (ox, oy, blur, Some(spread))
            }
            _ => return Err(shadow_error(prop, input)),
        };
        let (ox, oy, blur, spread) = lengths;
        let ox = parse_length(ox).ok_or_else(|| shadow_error(prop, input))?;
        let ox = finite_number(ox, input.span(), prop, input)?;
        let oy = parse_length(oy).ok_or_else(|| shadow_error(prop, input))?;
        let oy = finite_number(oy, input.span(), prop, input)?;
        let blur = parse_length(blur).ok_or_else(|| shadow_error(prop, input))?;
        let blur = finite_number(blur, input.span(), prop, input)?;
        if index == 0 {
            let color = match layer_color(layer) {
                Some(token) => parse_single_color(prop, input, token)?,
                None => quote! { ::riode::foundation::Color::BLACK },
            };
            let base = match spread {
                Some(spread) => quote! { #shadow::web_like(#ox, #oy, #blur, #spread, #color) },
                None => quote! { #shadow::web_like(#ox, #oy, #blur, 0.0, #color) },
            };
            parsed.push(base);
        } else {
            if spread.is_some() {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "`{}=\"{}\"`: layer {index} carries a spread — the stage layers the \
                         falloff only; write the spread on the first layer.",
                        prop.value(),
                        raw
                    ),
                ));
            }
            if layer_color(layer).is_some() {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "`{}=\"{}\"`: layer {index} carries a colour — one shadow per node, one \
                         colour per shadow; write the colour on the first layer.",
                        prop.value(),
                        raw
                    ),
                ));
            }
            parsed.push(quote! { .add_layer(#ox, #oy, #blur) });
        }
    }
    let mut out = parsed.remove(0);
    for layer in parsed {
        out = quote! { #out #layer };
    }
    Ok(with_inset(out, inset))
}

/// The colour token of a layer, if it names one.
fn layer_color(layer: &str) -> Option<&str> {
    layer.split_whitespace().find(|t| t.starts_with('#'))
}

fn with_inset(base: TokenStream2, inset: bool) -> TokenStream2 {
    if inset {
        quote! { #base.inset() }
    } else {
        base
    }
}



#[cfg(test)]
mod shadow_tests {
    use super::*;

    fn shadow(value: &str) -> Result<TokenStream2, syn::Error> {
        parse_shadow(
            &LitStr::new("shadow", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
            quote! { ::riode_primitives::primitives::Shadow },
        )
    }

    #[test]
    fn the_plain_form_inset_elevation_and_none_parse() {
        assert!(shadow("0 8 32 0 #00000060").is_ok());
        assert!(shadow("inset 0 1 1 #ffffff1a").is_ok());
        assert!(shadow("8").is_ok(), "elevation form");
        assert!(shadow("none").is_ok());
        assert!(shadow("0 8").is_err(), "two tokens is nothing");
    }

    #[test]
    fn a_layered_shadow_takes_lengths_only_after_the_first() {
        assert!(shadow("0 2 4 #00000033, 0 8 24").is_ok());
        assert!(
            shadow("0 2 4 #00000033, 0 8 24 #00000026").is_err(),
            "one colour per shadow"
        );
        assert!(
            shadow("0 2 4, 0 8 24 2").is_err(),
            "no spread on a later layer"
        );
    }
}

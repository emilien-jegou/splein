// Responsibility: Parses a CSS `linear-gradient` literal into the gradient
// constructor's tokens at macro expansion.

use super::paint::parse_single_color;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `linear-gradient(<angle>deg, <stop>, …)` — a stop is a colour, or
/// `<fraction> <colour>`. Bare stops spread evenly from 0 to 1, which is
/// CSS's own answer; positioned stops keep theirs. The constructor sorts.
pub(super) fn parse_gradient(
    prop: syn::LitStr,
    ctor: &syn::Path,
    body: &str,
) -> syn::Result<TokenStream2> {
    let mut parts = body.splitn(2, ',');
    let angle =
        parse_angle(parts.next().unwrap_or("").trim()).ok_or_else(|| gradient_error(&prop, body))?;
    let stop_part = parts.next().ok_or_else(|| gradient_error(&prop, body))?;
    let mut parsed: Vec<(Option<f32>, TokenStream2)> = Vec::new();
    for segment in split_top_level_commas(stop_part) {
        let (fraction, color_token) = leading_fraction(&segment);
        let color = parse_single_color(&prop, &prop, color_token)?;
        parsed.push((fraction, color));
    }
    if parsed.is_empty() {
        return Err(gradient_error(&prop, body));
    }
    // Bare stops spread evenly: first at 0, last at 1, the middle ones even.
    let positioned = parsed
        .iter()
        .enumerate()
        .map(|(i, (fraction, color))| {
            let t = fraction.unwrap_or_else(|| {
                if parsed.len() == 1 {
                    0.0
                } else {
                    i as f32 / (parsed.len() - 1) as f32
                }
            });
            quote! { (#t, #color) }
        })
        .collect::<Vec<_>>();
    Ok(quote! { #ctor(#angle, [#(#positioned),*]) })
}

/// `90deg`, or the `to <side>` words.
fn parse_angle(token: &str) -> Option<f32> {
    if let Some(deg) = token.strip_suffix("deg") {
        return deg.trim().parse::<f32>().ok();
    }
    match token {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        _ => None,
    }
}

/// Splits a stop list on commas that sit outside any parenthesis, so
/// `rgba(1, 0, 0, 1)` survives as one stop.
fn split_top_level_commas(body: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    for character in body.chars() {
        match character {
            '(' => {
                depth += 1;
                current.push(character);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(character);
            }
            ',' if depth == 0 => {
                segments.push(current.trim().to_owned());
                current = String::new();
            }
            _ => current.push(character),
        }
    }
    if !current.trim().is_empty() {
        segments.push(current.trim().to_owned());
    }
    segments
}

/// A stop segment is `<fraction> <colour>` or just a colour: if the first
/// paren-free token reads as a fraction, it positions the rest.
fn leading_fraction(segment: &str) -> (Option<f32>, &str) {
    let trimmed = segment.trim();
    let head = trimmed
        .find(char::is_whitespace)
        .map(|at| &trimmed[..at])
        .unwrap_or(trimmed);
    if let Some(fraction) = parse_fraction(head) {
        let rest = trimmed[head.len()..].trim();
        if !rest.is_empty() {
            return (Some(fraction), rest);
        }
    }
    (None, trimmed)
}

/// `0.5`, `50%` — the two fractions a gradient stop takes.
fn parse_fraction(token: &str) -> Option<f32> {
    if let Some(percent) = token.strip_suffix('%') {
        return percent.trim().parse::<f32>().ok().map(|v| v / 100.0);
    }
    token.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v))
}

fn gradient_error(prop: &LitStr, body: &str) -> syn::Error {
    syn::Error::new(
        prop.span(),
        format!(
            "invalid gradient: `linear-gradient({body})`. Write \
             `linear-gradient(90deg, #101014, #1C1C22)` — an angle in degrees \
             (or `to right`/`to bottom`), then stops: a colour, or `<fraction> <colour>`."
        ),
    )
}

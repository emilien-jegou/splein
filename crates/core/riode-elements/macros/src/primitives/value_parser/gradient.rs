// Responsibility: Parses gradient literals (linear and radial) into gradient
// constructor calls, at macro expansion — there is no runtime parser.

use super::paint::parse_single_color;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{LitStr, Path};

/// `linear-gradient(<angle>deg, <stop>, …)` — a stop is a colour, or
/// `<fraction> <colour>`. Bare stops spread evenly from 0 to 1, which is
/// CSS's own answer; positioned stops keep theirs. The constructor sorts.
pub(super) fn parse_linear(prop: &LitStr, ctor: &Path, body: &str) -> syn::Result<TokenStream2> {
    let mut parts = body.splitn(2, ',');
    let angle = parse_angle(parts.next().unwrap_or("").trim())
        .ok_or_else(|| linear_error(prop, body))?;
    let Some(stop_part) = parts.next() else {
        return Err(linear_error(prop, body));
    };
    let stops = spread_stops(prop, stop_part)?;
    Ok(quote! { #ctor(#angle, [#stops]) })
}

/// `radial-gradient(circle <radius> at <x> <y>, <stop>, …)` — a circle in
/// pixels centred on a point given as fractions of the box, then the same
/// stop grammar as `linear-gradient`. The `circle` keyword is optional;
/// anything else in the header (ellipse, `farthest-corner`, …) is refused by
/// name until the runtime stage grows it.
pub(super) fn parse_radial(prop: &LitStr, ctor: &Path, body: &str) -> syn::Result<TokenStream2> {
    let mut parts = split_top_level_commas(body);
    if parts.len() < 2 {
        return Err(radial_error(prop, body));
    }
    let stops_part = parts.split_off(1).join(", ");
    let (radius, center) = parse_radial_header(prop, body, parts.join(", "))?;
    let stops = spread_stops(prop, &stops_part)?;
    Ok(quote! { #ctor(#radius, (#(#center),*), [#stops]) })
}

/// Parses `circle <radius> at <x> <y>` — the circle keyword is optional, the
/// radius is pixels, the center is a fraction of the box (`50%` or `0.5`).
fn parse_radial_header(
    prop: &LitStr,
    body: &str,
    header: String,
) -> syn::Result<(TokenStream2, [TokenStream2; 2])> {
    let bad = || radial_error(prop, body);
    let mut tokens = header.split_whitespace().peekable();
    if tokens.peek() == Some(&"circle") {
        tokens.next();
    }
    let radius = tokens
        .next()
        .and_then(parse_length)
        .filter(|radius| *radius > 0.0)
        .ok_or_else(bad)?;
    if tokens.next() != Some("at") {
        return Err(bad());
    }
    let mut center = [quote! { 0.5 }, quote! { 0.5 }];
    for slot in &mut center {
        let token = tokens.next().ok_or_else(bad)?;
        let fraction = parse_fraction(token).ok_or_else(bad)?;
        *slot = quote! { #fraction };
    }
    if tokens.next().is_some() {
        return Err(bad());
    }
    Ok((quote! { #radius }, center))
}

/// The shared stop list: each segment is a colour or `<fraction> <colour>`,
/// and bare stops spread evenly from 0 to 1.
fn spread_stops(prop: &LitStr, stop_part: &str) -> syn::Result<TokenStream2> {
    let mut parsed = Vec::new();
    for segment in split_top_level_commas(stop_part) {
        let (fraction, color_token) = leading_fraction(&segment);
        let color = parse_single_color(prop, prop, color_token)?;
        parsed.push((fraction, color));
    }
    if parsed.is_empty() {
        return Err(linear_error(prop, stop_part));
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
    Ok(quote! { #(#positioned),* })
}

/// The `radial-gradient` constructor path, derived from the declared linear
/// one: the grammar declares `Gradient::linear` and the radial arm calls the
/// sibling `radial` on the same type, resolved downstream like linear is.
pub(super) fn radial_ctor(gradient_ctor: &Path) -> Path {
    let mut path = gradient_ctor.clone();
    if let Some(segment) = path.segments.last_mut() {
        segment.ident = format_ident!("radial");
    }
    path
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

/// Splits a body on commas sitting outside any parenthesis, so a colour like
/// `rgba(1, 0, 0, 1)` stays one segment.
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

/// A fraction: `0.5` or `50%` — what a stop position, a center or a radius
/// qualifier takes in these grammars.
fn parse_fraction(token: &str) -> Option<f32> {
    if let Some(percent) = token.strip_suffix('%') {
        return percent.trim().parse::<f32>().ok().map(|v| v / 100.0);
    }
    token.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v))
}

/// A radius in pixels: a number, optionally suffixed `px`.
fn parse_length(token: &str) -> Option<f32> {
    token
        .strip_suffix("px")
        .unwrap_or(token)
        .trim()
        .parse::<f32>()
        .ok()
}

fn linear_error(prop: &LitStr, body: &str) -> syn::Error {
    syn::Error::new(
        prop.span(),
        format!(
            "invalid linear-gradient: `linear-gradient({body})`. Write \
             `linear-gradient(90deg, #101014, #1C1C22)` — an angle in degrees \
             (or `to right`/`to bottom`), then stops: a colour, or `<fraction> <colour>`."
        ),
    )
}

fn radial_error(prop: &LitStr, body: &str) -> syn::Error {
    syn::Error::new(
        prop.span(),
        format!(
            "invalid radial-gradient: `radial-gradient({body})`. Write \
             `radial-gradient(circle 64 at 0.5 0.5, #101014, #1C1C22)` — a radius in pixels \
             (the `circle` keyword is optional) `at` a center as box fractions \
             (`0.5` or `50%` per axis), then the same stops as `linear-gradient`. \
             Ellipses and `farthest-*` sizings are not supported yet."
        ),
    )
}

#[cfg(test)]
mod tests;

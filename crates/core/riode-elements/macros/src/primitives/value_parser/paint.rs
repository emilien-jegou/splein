// Responsibility: Parses shadow and outline literal values, and dispatches
// the paint value (colour grammar plus `linear-gradient`) — all at macro time.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// A literal's words: whitespace or a comma separates, empties collapse.
fn words(raw: &str) -> Vec<&str> {
    riode_grammar::text::tokens(raw, &[','])
        .into_iter()
        .map(|(_, token)| token)
        .collect()
}

/// `outline="2 #6366F1 2"` → `<ctor>(2.0, <color>, 2.0)`.
///
/// Width, colour, optional offset gap — the CSS `outline`/`outline-offset`
/// pair in one string; the gap defaults to `0`. The colour is read by the same
/// function `fill` uses, so a word that works in one prop works in all of them.
pub(super) fn parse_outline(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    // One tokenizer for the crate: whitespace or a comma separates, and the bytes are the grammar
    // crate's (`riode_grammar::text`), not a second copy of the same three lines.
    let tokens = words(&raw);
    if tokens.is_empty() || tokens.len() > 3 {
        return Err(outline_error(prop, input));
    }
    let width_token = tokens[0];
    let Some(color_token) = tokens.get(1).copied() else {
        return Err(outline_error(prop, input));
    };
    let width = parse_length(width_token).ok_or_else(|| outline_error(prop, input))?;
    let width = finite_number(width, input.span(), prop, input)?;
    let color = parse_single_color(prop, input, color_token)?;
    let gap = match tokens.get(2) {
        Some(gap_token) => {
            let value = parse_length(gap_token).ok_or_else(|| outline_error(prop, input))?;
            finite_number(value, input.span(), prop, input)?
        }
        None => quote! { 0.0 },
    };
    // The args tuple: width, colour, gap — the stage ctor takes it expanded.
    Ok(quote! { (#width, #color, #gap) })
}


/// `stroke="1 #FFFFFF14"` → `<ctor>(1.0, <color>)`.
///
/// Width, optional colour — the inset border. A missing colour is black, the
/// same default the shadow grammar applies. The colour is any colour word the
/// other paint props take: a divider is `stroke="1 white"`.
pub(super) fn parse_stroke(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    // One tokenizer for the crate: whitespace or a comma separates, and the bytes are the grammar
    // crate's (`riode_grammar::text`), not a second copy of the same three lines.
    let tokens = words(&raw);
    if tokens.is_empty() || tokens.len() > 2 {
        return Err(stroke_error(prop, input));
    }
    let width = parse_length(tokens[0]).ok_or_else(|| stroke_error(prop, input))?;
    let width = finite_number(width, input.span(), prop, input)?;
    let color = match tokens.get(1) {
        Some(color_token) => parse_single_color(prop, input, color_token)?,
        None => quote! { ::riode::foundation::Color::BLACK },
    };
    // The args tuple: width, colour — the stage ctor takes it expanded.
    Ok(quote! { (#width, #color) })
}

fn stroke_error(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "`{}=\"{}\"` is not a stroke: write a width and an optional colour — either \
             \"#RRGGBBAA\" or one of `transparent`, `black`, `white`, `red`, `green`, `blue` — \
             e.g. {}=\"1 white\".",
            prop.value(),
            input.value(),
            prop.value()
        ),
    )
}

/// The paint value: everything `color` accepts, plus the CSS
/// `linear-gradient` and `radial-gradient` grammars.
pub(super) fn parse_paint(
    syntax: ColorSyntax,
    gradient_ctor: &syn::Path,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let trimmed = raw.trim();
    if let Some(body) = trimmed
        .strip_prefix("linear-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return super::gradient::parse_linear(&syntax.prop, gradient_ctor, body);
    }
    if let Some(body) = trimmed
        .strip_prefix("radial-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let radial = super::gradient::radial_ctor(gradient_ctor);
        return super::gradient::parse_radial(&syntax.prop, &radial, body);
    }
    // A material list (T5.1): top-level commas separate the materials, in
    // paint order. Commas inside `linear-gradient(...)` stops stay within
    // their material, so the split tracks parenthesis depth.
    if let Some(items) = split_materials(trimmed) {
        let mut parsed = Vec::new();
        for item in items {
            let literal = LitStr::new(item.trim(), input.span());
            parsed.push(parse_single_material(&syntax, gradient_ctor, &literal)?);
        }
        let list_path = quote! { ::riode_primitives::primitives::fill::Paint::List };
        // Each material parses to its own constructor (a colour or a
        // gradient); `Into` unifies them into `Paint` for the vec.
        return Ok(quote! {
            #list_path(vec![#(::core::convert::Into::into(#parsed)),*])
        });
    }
    super::color::parse_color(syntax, input)
}

/// Splits a `fill` value on top-level commas, honouring parenthesis depth.
/// `Some(items)` when there is more than one material, `None` otherwise.
fn split_materials(raw: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, c) in raw.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(&raw[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&raw[start..]);
    if items.len() > 1 {
        Some(items)
    } else {
        None
    }
}

/// One material of a list: a `linear-gradient(...)`, a `radial-gradient(...)`
/// or a colour.
fn parse_single_material(
    syntax: &ColorSyntax,
    gradient_ctor: &syn::Path,
    literal: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = literal.value();
    let trimmed = raw.trim();
    if let Some(body) = trimmed
        .strip_prefix("linear-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return super::gradient::parse_linear(&syntax.prop.clone(), gradient_ctor, body);
    }
    if let Some(body) = trimmed
        .strip_prefix("radial-gradient(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let radial = super::gradient::radial_ctor(gradient_ctor);
        return super::gradient::parse_radial(&syntax.prop.clone(), &radial, body);
    }
    super::color::parse_color(syntax.clone(), literal)
}

/// One colour token: named or hex, through the shared colour parser.
pub(super) fn parse_single_color(
    prop: &LitStr,
    span_source: &LitStr,
    token: &str,
) -> syn::Result<TokenStream2> {
    let literal = LitStr::new(token, span_source.span());
    let syntax = ColorSyntax {
        prop: prop.clone(),
        hex: syn::parse_quote!(::riode::foundation::Color::hex),
        rgba: syn::parse_quote!(::riode::foundation::Color::rgba),
        named: Vec::new(),
    };
    super::color::parse_color(syntax, &literal)
}

/// A length token: a number, optionally suffixed with `px`.
pub(super) fn parse_length(token: &str) -> Option<f32> {
    token.strip_suffix("px").unwrap_or(token).trim().parse().ok()
}

fn outline_error(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "invalid value for `{}`: `{}`. Write `\"<width> <color> [gap]\"`, \
             e.g. `\"2 #6366F1 2\"` — the colour is a hex value or one of \
             `transparent`, `black`, `white`, `red`, `green`, `blue`.",
            prop.value(),
            input.value()
        ),
    )
}


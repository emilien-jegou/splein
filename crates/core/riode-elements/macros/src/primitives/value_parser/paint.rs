// Responsibility: Parses shadow and outline literal values, and dispatches
// the paint value (colour grammar plus `linear-gradient`) — all at macro time.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `outline="2 #6366F1 2"` → `<ctor>(2.0, <color>, 2.0)`.
///
/// The grammar is `riode-grammar::stroke`'s — the same one `OutsetStroke::from_str` reads, with the
/// gap's default filled there — so the attribute and the value cannot disagree about what a ring is.
pub(super) fn parse_outline(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let spec = riode_grammar::stroke::parse_outset(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let width = finite_number(spec.width, input.span(), prop, input)?;
    let gap = finite_number(spec.gap, input.span(), prop, input)?;
    let color = render_colour(prop, input, spec.colour)?;
    // The args tuple: width, colour, gap — the stage ctor takes it expanded.
    Ok(quote! { (#width, #color, #gap) })
}

/// `stroke="1 #FFFFFF14"` → `<ctor>(1.0, <color>)`.
///
/// The same grammar as `outline`'s, minus the gap: a stroke straddles the box's edge, so there is
/// nowhere for one to go.
pub(super) fn parse_stroke(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let spec = riode_grammar::stroke::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let width = finite_number(spec.width, input.span(), prop, input)?;
    let color = render_colour(prop, input, spec.colour)?;
    // The args tuple: width, colour — the stage ctor takes it expanded.
    Ok(quote! { (#width, #color) })
}

/// A parsed colour as the `Color` expression both stroke props take.
///
/// The renderer is `color.rs`'s, the one `fill=` uses, so `#f80` expands to `#FF8800` and a word
/// resolves to `Color::WHITE` in one place: the grammar hands back a value, not a token, and this is
/// the spelling translation.
fn render_colour(prop: &LitStr, input: &LitStr, spec: riode_grammar::colour::Spec) -> syn::Result<TokenStream2> {
    super::color::render_spec(
        prop,
        input,
        &syn::parse_quote!(::riode::foundation::Color::hex),
        &syn::parse_quote!(::riode::foundation::Color::rgba),
        spec,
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

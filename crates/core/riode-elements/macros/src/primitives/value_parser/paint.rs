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

/// The paint value: a colour, either gradient, or a material list.
///
/// The grammar is `riode-grammar::paint`'s — the colour spellings, the stop spread, the angle table
/// and the top-level material split — the same one `Paint::from_str` reads. What this function adds is
/// the rendering, and it follows the grammar's own lowering: one material is itself, a list is a
/// `Paint::List` whose members convert.
pub(super) fn parse_paint(
    syntax: ColorSyntax,
    gradient_ctor: &syn::Path,
    input: &LitStr,
) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let materials = riode_grammar::paint::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", syntax.prop.value()),
        )
    })?;
    let radial_ctor = super::gradient::radial_ctor(gradient_ctor);
    // `Paint::List` is the only arm that needs the container type; a single material is the value the
    // prop already accepts, which is why a `fill="red"` lowers to a `Color` and not to a `Paint`.
    let list = quote! { ::riode_primitives::primitives::fill::Paint::List };
    let mut rendered: Vec<TokenStream2> = Vec::new();
    for material in &materials {
        let value = match material {
            riode_grammar::paint::Material::Colour(colour) => {
                super::color::render_spec(&syntax.prop, input, &syntax.hex, &syntax.rgba, *colour)?
            }
            riode_grammar::paint::Material::Linear { angle, stops } => {
                let angle = finite_number(*angle, input.span(), &syntax.prop, input)?;
                let stops = render_stops(syntax.prop.clone(), input, stops)?;
                quote! { #gradient_ctor(#angle, [#(#stops),*]) }
            }
            riode_grammar::paint::Material::Radial {
                radius,
                centre,
                stops,
            } => {
                let radius = finite_number(*radius, input.span(), &syntax.prop, input)?;
                let (x, y) = (centre.0, centre.1);
                let x = finite_number(x, input.span(), &syntax.prop, input)?;
                let y = finite_number(y, input.span(), &syntax.prop, input)?;
                let stops = render_stops(syntax.prop.clone(), input, stops)?;
                quote! { #radial_ctor(#radius, (#x, #y), [#(#stops),*]) }
            }
        };
        rendered.push(value);
    }
    Ok(match rendered.len() {
        1 => rendered.remove(0),
        _ => quote! { #list(vec![#(::core::convert::Into::into(#rendered)),*]) },
    })
}

/// The stop list as `(position, colour)` pairs.
fn render_stops(
    prop: LitStr,
    input: &LitStr,
    stops: &[riode_grammar::paint::Stop],
) -> syn::Result<Vec<TokenStream2>> {
    let hex: syn::Path = syn::parse_quote!(::riode::foundation::Color::hex);
    let rgba: syn::Path = syn::parse_quote!(::riode::foundation::Color::rgba);
    let mut rendered = Vec::new();
    for stop in stops {
        let at = finite_number(stop.at, input.span(), &prop, input)?;
        let colour = super::color::render_spec(&prop, input, &hex, &rgba, stop.colour)?;
        rendered.push(quote! { (#at, #colour) });
    }
    Ok(rendered)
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

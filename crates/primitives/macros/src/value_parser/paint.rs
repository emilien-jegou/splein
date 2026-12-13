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
    let ring = quote! { ::riode_primitives::primitives::OutsetStroke };
    // A holed ring is re-read at read time through `OutsetStroke::from_str` — the same grammar this
    // function calls — and falls back to a zero-width ring, which draws nothing. A ring that stopped
    // parsing shows no ring rather than a wrong-coloured one.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        let none = quote! {
            (
                ::riode::foundation::Measure::ZERO,
                ::riode::foundation::Color::TRANSPARENT,
                ::riode::foundation::Measure::ZERO,
            )
        };
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                match <#ring as ::std::str::FromStr>::from_str(&rendered) {
                    Ok(ring) => (ring.width, ring.color, ring.gap),
                    Err(_) => #none,
                }
            }))
        });
    }
    let spec = riode_primitives_grammar::stroke::parse_outset(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    // The width and the gap keep the unit they were written in: the payload holds a `Measure` and
    // the pass resolves it against the surface, so `outline="1px"` is one pixel on any display.
    let width = super::scalar::measure(spec.width, prop, input)?;
    let gap = super::scalar::measure(spec.gap, prop, input)?;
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
    let stroke = quote! { ::riode_primitives::primitives::Stroke };
    // The same read-time door as `outline`'s, one term shorter: a stroke that stops parsing is a
    // hairline, not a frame.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        let none = quote! {
            (
                ::riode::foundation::Measure::ZERO,
                ::riode::foundation::Color::TRANSPARENT,
            )
        };
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                match <#stroke as ::std::str::FromStr>::from_str(&rendered) {
                    Ok(edge) => (edge.width, edge.color),
                    Err(_) => #none,
                }
            }))
        });
    }
    let spec = riode_primitives_grammar::stroke::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let width = super::scalar::measure(spec.width, prop, input)?;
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
    // A holed paint keeps its fixed materials and re-parses at read time. `Paint` is one of the value
    // types that already answers `FromStr` from this same grammar, so the run-time door and the
    // attribute read one parser; a value that stops parsing paints nothing rather than painting
    // something wrong.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        let paint: syn::Path = syn::parse_quote!(::riode_primitives::primitives::fill::Paint);
        let identity = quote! { #paint::List(::std::vec::Vec::new()) };
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                match <#paint as ::std::str::FromStr>::from_str(&rendered) {
                    Ok(value) => value,
                    Err(_) => #identity,
                }
            }))
        });
    }
    let materials = riode_primitives_grammar::paint::parse(&raw).map_err(|error| {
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
            riode_primitives_grammar::paint::Material::Colour(colour) => {
                super::color::render_spec(&syntax.prop, input, &syntax.hex, &syntax.rgba, *colour)?
            }
            riode_primitives_grammar::paint::Material::Linear { angle, stops } => {
                let angle = finite_number(*angle, input.span(), &syntax.prop, input)?;
                let stops = render_stops(syntax.prop.clone(), input, stops)?;
                quote! { #gradient_ctor(#angle, [#(#stops),*]) }
            }
            riode_primitives_grammar::paint::Material::Radial {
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
    stops: &[riode_primitives_grammar::paint::Stop],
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

#[cfg(test)]
mod paint_hole_tests {
    use super::*;
    use proc_macro2::Span;

    fn syntax() -> ColorSyntax {
        ColorSyntax {
            prop: LitStr::new("fill", Span::call_site()),
            hex: syn::parse_quote!(::riode::foundation::Color::hex),
            rgba: syn::parse_quote!(::riode::foundation::Color::rgba),
            named: Vec::new(),
        }
    }

    fn lowered(value: &str) -> String {
        parse_paint(
            syntax(),
            &syn::parse_quote!(::riode_primitives::primitives::fill::Gradient::linear),
            &LitStr::new(value, Span::call_site()),
        )
        .expect("the paint lowers")
        .to_string()
    }

    /// A holed gradient re-parses at read time through `Paint`'s own `FromStr` — the same parser the
    /// attribute reads — and falls back to the empty list, which paints nothing.
    #[test]
    fn a_holed_gradient_lowers_to_a_dynamic_paint() {
        let tokens = lowered("linear-gradient(90deg, #101014, {tint})");
        assert!(tokens.contains("Prop :: Dynamic"), "built at read time: {tokens}");
        assert!(tokens.contains("FromStr"), "through the same parser: {tokens}");
        assert!(tokens.contains("Paint :: List"), "painting nothing on failure: {tokens}");
    }

    /// A hole-free paint keeps the macro-time path, one constructor per material.
    #[test]
    fn a_literal_paint_stays_compile_time() {
        let tokens = lowered("linear-gradient(90deg, #101014, #202028)");
        assert!(!tokens.contains("Prop :: Dynamic"), "no closure: {tokens}");
        assert!(!tokens.contains("FromStr"), "no runtime parse: {tokens}");
    }

    fn outline(value: &str) -> String {
        parse_outline(
            &LitStr::new("outline", Span::call_site()),
            &LitStr::new(value, Span::call_site()),
        )
        .expect("the outline lowers")
        .to_string()
    }

    fn stroke(value: &str) -> String {
        parse_stroke(
            &LitStr::new("stroke", Span::call_site()),
            &LitStr::new(value, Span::call_site()),
        )
        .expect("the stroke lowers")
        .to_string()
    }

    /// A holed ring re-reads its own grammar at read time and lands as the tuple the stage ctor
    /// takes — the same three terms, one answer.
    #[test]
    fn a_holed_outline_lowers_to_a_dynamic_ring() {
        let tokens = outline("{w} #6366F1 {gap}");
        assert!(tokens.contains("Prop :: Dynamic"), "built at read time: {tokens}");
        assert!(
            tokens.contains("OutsetStroke") && tokens.contains("FromStr"),
            "through the ring's own parser: {tokens}"
        );
        assert!(
            tokens.contains("ring . width") && tokens.contains("ring . gap"),
            "landing as the ctor's tuple: {tokens}"
        );
    }

    #[test]
    fn a_holed_stroke_lowers_to_a_dynamic_edge() {
        let tokens = stroke("{w} #FFFFFF14");
        assert!(tokens.contains("Prop :: Dynamic"), "built at read time: {tokens}");
        assert!(
            tokens.contains("Stroke") && tokens.contains("FromStr"),
            "through the stroke's own parser: {tokens}"
        );
    }

    /// Without a hole both stay compile-time: the grammar parses here and nothing is formatted.
    #[test]
    fn a_literal_outline_and_stroke_stay_compile_time() {
        for tokens in [outline("2 #6366F1 2"), stroke("1 #FFFFFF14")] {
            assert!(!tokens.contains("Prop :: Dynamic"), "no closure: {tokens}");
            assert!(!tokens.contains("format !"), "no format at read time: {tokens}");
        }
    }
}

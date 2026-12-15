// Responsibility: Parses the shadow literal grammar — plain, inset,
// elevation, none, and layered — into a `Shadow` expression, at macro time.

use super::paint::parse_single_color;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `shadow="0pt 8pt 32pt 0pt #00000060"` → a `Shadow` expression.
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
    identity: Option<TokenStream2>,
) -> syn::Result<TokenStream2> {
    // `base` is the shadow TYPE the grammar lowers to: the box stage's
    // `ShadowProp` chain for a box, `scene::glyph_shadow` for a run. `identity` is the same value in
    // its no-shadow form, and it is what a holed literal falls back to when a run-time value does not
    // parse — `None` means this grammar has no run-time parser at all, so it refuses holes instead of
    // lowering them into something that would silently never work.
    let raw = input.value();
    if let Some(segments) = super::holes::split(&raw, input)? {
        let Some(identity) = identity else {
            return Err(syn::Error::new(
                input.span(),
                format!(
                    "`{}` has no run-time parser, so it cannot take a `{{hole}}`; write the value as                      an expression instead",
                    prop.value()
                ),
            ));
        };
        let format = &segments.format;
        let args = segments.args;
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                match <#base as ::std::str::FromStr>::from_str(&rendered) {
                    Ok(value) => value,
                    Err(_) => #identity,
                }
            }))
        });
    }
    // One parser, in `riode-grammar`, the same one `Shadow::from_str` calls. The rules the stage
    // imposes on a stack — one colour, a spread on the first layer only — are refused there, so
    // the attribute and the `&str` twin cannot disagree about what a shadow is.
    let spec = riode_primitives_grammar::shadow::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let shadow = base;
    let (inset, layers) = match spec {
        riode_primitives_grammar::shadow::Spec::None => {
            return Ok(quote! { #shadow::elevation(0.0) })
        }
        riode_primitives_grammar::shadow::Spec::Elevation(elevation) => {
            let elevation = finite_number(elevation, input.span(), prop, input)?;
            return Ok(with_inset(quote! { #shadow::elevation(#elevation) }, false));
        }
        riode_primitives_grammar::shadow::Spec::Layers { inset, layers } => (inset, layers),
    };
    let mut parsed = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        let ox = finite_number(layer.x, input.span(), prop, input)?;
        let oy = finite_number(layer.y, input.span(), prop, input)?;
        let blur = finite_number(layer.blur, input.span(), prop, input)?;
        if index == 0 {
            let spread = layer.spread.unwrap_or(0.0);
            let spread = finite_number(spread, input.span(), prop, input)?;
            let color = match &layer.color {
                Some(token) => parse_single_color(prop, input, token)?,
                None => quote! { ::riode::foundation::Color::BLACK },
            };
            parsed.push(quote! {
                #shadow::web_like()
                    .offset_x(#ox)
                    .offset_y(#oy)
                    .blur(#blur)
                    .spread(#spread)
                    .color(#color)
                    .call()
            });
        } else {
            parsed.push(quote! { .add_layer(#ox, #oy, #blur) });
        }
    }
    let mut out = parsed.remove(0);
    for layer in parsed {
        out = quote! { #out #layer };
    }
    Ok(with_inset(out, inset))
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
            Some(quote! { ::riode_primitives::primitives::Shadow::elevation(0.0) }),
        )
    }

    /// A holed literal lowers to a live prop: the fixed text is a `format!` pattern, the hole is the
    /// argument, and the value is re-parsed at read time — the shape the roadmap's `shadow="0pt 8pt
    /// {blur} 0pt #00000040"` names.
    #[test]
    fn a_hole_lowers_to_a_dynamic_prop() {
        let lowered = shadow("0 8 {blur} 0 #00000040")
            .expect("a holed shadow lowers")
            .to_string();
        assert!(
            lowered.contains("Prop :: Dynamic"),
            "the value is built at read time: {lowered}"
        );
        assert!(
            lowered.contains("format !") && lowered.contains("blur"),
            "the hole is the format argument: {lowered}"
        );
        assert!(
            lowered.contains("FromStr") && lowered.contains("elevation (0.0)"),
            "a run-time parse, falling back to no shadow: {lowered}"
        );
    }

    #[test]
    fn the_plain_form_inset_elevation_and_none_parse() {
        assert!(shadow("0pt 8pt 32pt 0pt #00000060").is_ok());
        assert!(shadow("inset 0pt 1pt 1pt #ffffff1a").is_ok());
        assert!(shadow("8").is_ok(), "elevation form");
        assert!(shadow("none").is_ok());
        assert!(shadow("0 8").is_err(), "two tokens is nothing");
    }

    #[test]
    fn a_layered_shadow_takes_lengths_only_after_the_first() {
        assert!(shadow("0pt 2pt 4pt #00000033, 0pt 8pt 24pt").is_ok());
        assert!(
            shadow("0pt 2pt 4pt #00000033, 0pt 8pt 24pt #00000026").is_err(),
            "one colour per shadow"
        );
        assert!(
            shadow("0pt 2pt 4pt, 0pt 8pt 24pt 2pt").is_err(),
            "no spread on a later layer"
        );
    }
}

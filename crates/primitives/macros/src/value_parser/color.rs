// Responsibility: Parses property-supplied color literals.

use super::model::*;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn parse_color(syntax: ColorSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let normalized = raw.trim().to_ascii_lowercase();
    // A prop may declare extra words of its own; the six the grammar knows are the floor, and they
    // live in `riode-grammar` so the macro and `Color::from_str` cannot hold different lists.
    if let Some((_, color)) = syntax
        .named
        .iter()
        .find(|(name, _)| name.value() == normalized)
    {
        return Ok(quote! { #color });
    }
    let hex_constructor = &syntax.hex;
    let rgba_constructor = &syntax.rgba;
    let spec = riode_grammar::colour::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid value for `{}`: `{raw}`: {error}",
                syntax.prop.value()
            ),
        )
    })?;
    render_spec(&syntax.prop, input, hex_constructor, rgba_constructor, spec)
}

/// A parsed colour as the constructor the prop asked for.
///
/// Split from [`parse_color`] so a grammar that reads its colour as *part* of a larger value — a
/// stroke's, an outline's — renders it through the same table instead of inventing a second one.
pub(super) fn render_spec(
    prop: &LitStr,
    input: &LitStr,
    hex_constructor: &syn::Path,
    rgba_constructor: &syn::Path,
    spec: riode_grammar::colour::Spec,
) -> syn::Result<TokenStream2> {
    match spec {
        riode_grammar::colour::Spec::Named(named) => {
            let path = named_path(named);
            Ok(quote! { #path })
        }
        riode_grammar::colour::Spec::Hex(hex) if !hex.has_alpha => {
            let value = hex.value;
            Ok(quote! { #hex_constructor(#value) })
        }
        riode_grammar::colour::Spec::Hex(hex) => {
            // The eight-digit form carries its alpha as four f32 lanes, which is the shape the
            // `rgba` constructor takes — the same conversion the runtime reader does.
            let (r, g, b, a) = hex.channels();
            let lane = |byte: u8| byte as f32 / 255.0;
            let (r, g, b, a) = (lane(r), lane(g), lane(b), lane(a));
            let (r, g, b, a) = (
                finite_number(r, input.span(), prop, input)?,
                finite_number(g, input.span(), prop, input)?,
                finite_number(b, input.span(), prop, input)?,
                finite_number(a, input.span(), prop, input)?,
            );
            Ok(quote! {
                #rgba_constructor()
                    .r(#r)
                    .g(#g)
                    .b(#b)
                    .a(#a)
                    .call()
            })
        }
    }
}

/// The constructor a named colour renders to.
fn named_path(named: riode_grammar::colour::Named) -> syn::Path {
    use riode_grammar::colour::Named;
    let constant = match named {
        Named::Transparent => "TRANSPARENT",
        Named::Black => "BLACK",
        Named::White => "WHITE",
        Named::Red => "RED",
        Named::Green => "GREEN",
        Named::Blue => "BLUE",
    };
    syn::parse_str(&format!("::riode::foundation::Color::{constant}"))
        .expect("the colour constant path is valid")
}

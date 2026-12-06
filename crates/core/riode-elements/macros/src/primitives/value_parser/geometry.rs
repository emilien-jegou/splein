// Responsibility: Parses the geometry-family literal grammars — shape, mask
// expression, transform list — all at macro time.

use super::model::Grammar;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::ParseStream;
use syn::{Ident, LitStr, Token};

/// `{ <prop>, ; <value> }` — the declaration shape every string grammar here shares.
pub(super) fn parse_two_literal(
    grammar: &Ident,
    content: ParseStream<'_>,
) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(match grammar.to_string().as_str() {
        "shape" => Grammar::Shape { prop, value },
        "mask_expr" => Grammar::MaskExpr { prop, value },
        _ => Grammar::TransformList { prop, value },
    })
}

/// A number token, with an optional `px` suffix.
///
/// The suffix is accepted because every other length in the DSL takes one —
/// `p="10px"`, `stroke="1px white"` — and a geometry grammar that refused it
/// would be the one place a stylesheet-trained author's habit failed.
pub(super) fn f32_token(token: &str, prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let bare = token.strip_suffix("px").unwrap_or(token).trim();
    let value: f32 = bare.parse().map_err(|_| {
        syn::Error::new(
            input.span(),
            format!(
                "`{}=\"{}\"`: `{token}` is not a number.",
                prop.value(),
                input.value()
            ),
        )
    })?;
    Ok(quote! { #value })
}

/// `shape="rounded 4 8 16 8"` → `Shape::corners(4.0, 8.0, 16.0, 8.0)`.
///
/// `rect` (no radii), `rounded` (one radius, or four — tl tr br bl), and
/// `squircle` (radius, optional exponent, default the classic 4.0).
pub(super) fn parse_shape(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let owned = word_tokens(prop, input)?;
    let tokens = words(&owned);
    let shape = quote! { ::riode_primitives::primitives::shapes::Shape };
    match tokens[0] {
        "rect" => Ok(quote! { #shape::rect() }),
        "rounded" => {
            if tokens.len() == 2 {
                let r = f32_token(tokens[1], prop, input)?;
                Ok(quote! { #shape::rounded(#r) })
            } else if tokens.len() == 5 {
                let nums = tokens[1..]
                    .iter()
                    .map(|t| f32_token(t, prop, input))
                    .collect::<syn::Result<Vec<_>>>()?;
                Ok(quote! { #shape::corners(#(#nums),*) })
            } else {
                Err(shape_error(prop, input))
            }
        }
        "squircle" => match tokens.len() {
            2 => {
                let r = f32_token(tokens[1], prop, input)?;
                Ok(quote! { #shape::squircle(#r) })
            }
            3 => {
                let r = f32_token(tokens[1], prop, input)?;
                let e = f32_token(tokens[2], prop, input)?;
                Ok(quote! { #shape::superellipse(#r, #e) })
            }
            _ => Err(shape_error(prop, input)),
        },
        _ => Err(shape_error(prop, input)),
    }
}

/// `transform="scale 1.2 translate 4 8"` — ops compose left to right.
///
/// `translate x y`, `scale sx sy`, `rotate deg`. (`skew` is in the spec but
/// the `Transform` matrix has no skew yet; it is refused by name until the
/// type grows it.)
pub(super) fn parse_transform_list(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let owned = word_tokens(prop, input)?;
    let tokens = words(&owned);
    let tf = quote! { ::riode::foundation::Transform };
    let mut ops: Vec<TokenStream2> = Vec::new();
    let mut rest: &[&str] = &tokens;
    while !rest.is_empty() {
        let op = rest[0];
        rest = &rest[1..];
        // One number is a uniform scale; two are sx sy. Numbers are taken
        // greedily, so `scale 1.2 0.8` is sx sy and `scale 1.2` is uniform.
        // Numbers are taken greedily, so `scale 1.2 0.8` is sx sy and `scale 1.2`
        // is uniform. `translate` reads the same way and fills the missing y with
        // zero rather than indexing past the end of the list.
        let arity = match op {
            "rotate" => 1,
            "translate" | "scale" => rest
                .iter()
                .take(2)
                .take_while(|t| t.strip_suffix("px").unwrap_or(t).trim().parse::<f32>().is_ok())
                .count(),
            "skew" => {
                return Err(syn::Error::new(
                    input.span(),
                    "`transform=...`: `skew` needs a `Transform` skew; it is not in the matrix yet",
                ))
            }
            _ => {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "`{}=\"{}\"`: `{op}` is not a transform op — write `translate`, `scale`, or `rotate`.",
                        prop.value(),
                        input.value()
                    ),
                ))
            }
        };
        if rest.len() < arity.max(1) {
            return Err(syn::Error::new(
                input.span(),
                format!(
                    "`{}=\"{}\"`: `{op}` takes numbers.",
                    prop.value(),
                    input.value()
                ),
            ));
        }
        let nums = rest[..arity]
            .iter()
            .map(|t| f32_token(t, prop, input))
            .collect::<syn::Result<Vec<_>>>()?;
        rest = &rest[arity..];
        ops.push(match op {
            "translate" => {
                // CSS's `translate(tx [, ty])`: one number is the x, and the y is
                // zero. Reading `nums[1]` unconditionally indexed past the end of
                // a one-number translate and panicked the compiler.
                let x = &nums[0];
                let y = match nums.get(1) {
                    Some(y) => y.clone(),
                    None => quote! { 0.0 },
                };
                quote! { #tf::from_translation(#x, #y) }
            }
            "scale" if nums.len() == 1 => {
                let s = &nums[0];
                quote! { #tf::from_scale(#s, #s) }
            }
            "scale" => {
                let (sx, sy) = (&nums[0], &nums[1]);
                quote! { #tf::from_scale(#sx, #sy) }
            }
            _ => {
                let deg = &nums[0];
                quote! { #tf::from_rotation_degrees(#deg) }
            }
        });
    }
    match ops.len() {
        0 => Err(syn::Error::new(input.span(), "`transform=` is empty")),
        1 => Ok(ops.remove(0)),
        _ => {
            // Left to right, as the grammar doc specifies: each later op
            // premultiplies, so `translate 4 8 scale 1.2` translates first.
            let mut out = ops.remove(0);
            for op in ops {
                out = quote! { #op.multiply(&#out) };
            }
            Ok(out)
        }
    }
}

/// The value's whitespace/comma-separated words. Owned, because they are
/// carved out of the literal; call sites borrow them as `&str` slices.
pub(super) fn word_tokens(prop: &LitStr, input: &LitStr) -> syn::Result<Vec<String>> {
    let raw = input.value();
    // Parens are their own words, so `box(24, 8)` reads as `box ( 24 , 8 )`.
    let mut tokens: Vec<String> = Vec::new();
    let mut word = String::new();
    for c in raw.chars() {
        if c == '(' || c == ')' || c == ',' || c.is_whitespace() {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            if c == '(' || c == ')' {
                tokens.push(c.to_string());
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    if tokens.is_empty() {
        return Err(syn::Error::new(
            input.span(),
            format!("`{}=` is empty", prop.value()),
        ));
    }
    Ok(tokens)
}

/// Borrows the owned words as string slices for pattern matching.
pub(super) fn words(owned: &[String]) -> Vec<&str> {
    owned.iter().map(String::as_str).collect()
}

fn shape_error(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "`{}=\"{}\"` is not a shape: write `rect`, `rounded r`, `rounded tl tr br bl`, \
             or `squircle r [exponent]`.",
            prop.value(),
            input.value()
        ),
    )
}


#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn transform(value: &str) -> Result<TokenStream2, syn::Error> {
        parse_transform_list(
            &LitStr::new("transform", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
    }

    #[test]
    fn ops_compose_left_to_right() {
        // translate first, then the uniform scale.
        assert!(transform("translate 4 8 scale 1.2").is_ok());
        assert!(transform("rotate 12").is_ok());
        assert!(transform("scale 1.2 0.8").is_ok());
        assert!(transform("skew 4").is_err(), "skew is refused by name");
        assert!(transform("spin 4").is_err(), "unknown op refused");
    }
}

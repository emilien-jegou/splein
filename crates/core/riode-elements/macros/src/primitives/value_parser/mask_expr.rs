// Responsibility: Parses the mask-expression literal grammar — terms over
// box/ellipse/band composed by words — at macro time.

use super::geometry::{f32_token, word_tokens, words};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `mask="box(24) minus band(45, 40)"` → `Mask::new(..).subtract(..)`.
///
/// Terms compose left to right through the words `plus` (union), `minus`
/// (subtract) and `and` (intersect) — words because `|` is taken and
/// operator precedence would need parentheses.
pub(super) fn parse_mask_expr(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let owned = word_tokens(prop, input)?;
    let tokens = words(&owned);
    let mask = quote! { ::riode::foundation::Mask };
    let mut rest: &[&str] = &tokens;
    // The first term opens the Mask; the combinators fold the rest into it.
    let first = term(prop, input, &mut rest)?;
    let mut out = quote! { #mask::new(#first) };
    while !rest.is_empty() {
        let op = rest[0];
        rest = &rest[1..];
        let next = term(prop, input, &mut rest)?;
        let method = match op {
            "plus" | "union" => quote! { union },
            "and" | "intersect" => quote! { intersect },
            "minus" | "subtract" => quote! { subtract },
            _ => {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "`{}=\"{}\"`: `{op}` is not a mask combinator — write `plus`, `minus`, or `and`.",
                        prop.value(),
                        input.value()
                    ),
                ))
            }
        };
        out = quote! { #out.#method(#next) };
    }
    Ok(out)
}

/// One mask term, consumed from the front of `rest`.
fn term(
    prop: &LitStr,
    input: &LitStr,
    rest: &mut &[&str],
) -> syn::Result<TokenStream2> {
    let kind = *rest.first().ok_or_else(|| mask_error(prop, input))?;
    *rest = &rest[1..];
    let boxed = quote! { ::riode_primitives::primitives::MaskBox };
    let ellipse = quote! { ::riode_primitives::primitives::MaskEllipse };
    let band = quote! { ::riode_primitives::primitives::MaskBand };
    match kind {
        "box" => {
            let args = parenthesised(prop, input, rest)?;
            if args.is_empty() || args.len() > 2 {
                return Err(mask_error(prop, input));
            }
            let r = f32_token(&args[0], prop, input)?;
            Ok(match args.get(1) {
                Some(feather) => {
                    let f = f32_token(feather, prop, input)?;
                    quote! { #boxed::new(#r).feather(#f) }
                }
                None => quote! { #boxed::new(#r) },
            })
        }
        "ellipse" => {
            // The feather is optional and so are the parentheses.
            let args = if rest.first() == Some(&"(") {
                parenthesised(prop, input, rest)?
            } else {
                Vec::new()
            };
            if args.len() > 1 {
                return Err(mask_error(prop, input));
            }
            Ok(match args.first() {
                Some(feather) => {
                    let f = f32_token(feather, prop, input)?;
                    quote! { #ellipse::new().feather(#f) }
                }
                None => quote! { #ellipse::new() },
            })
        }
        "band" => {
            let args = parenthesised(prop, input, rest)?;
            if args.len() < 2 || args.len() > 3 {
                return Err(mask_error(prop, input));
            }
            let a = f32_token(&args[0], prop, input)?;
            let w = f32_token(&args[1], prop, input)?;
            Ok(match args.get(2) {
                Some(feather) => {
                    let f = f32_token(feather, prop, input)?;
                    quote! { #band::new(#a, #w).feather(#f) }
                }
                None => quote! { #band::new(#a, #w) },
            })
        }
        _ => Err(mask_error(prop, input)),
    }
}

/// Reads `(a, b, …)` from the front of `rest`, returning the arguments.
/// The arguments of one parenthesised list, owned — they are number tokens
/// only, and owning them keeps the borrow of the slice simple.
fn parenthesised(
    prop: &LitStr,
    input: &LitStr,
    rest: &mut &[&str],
) -> syn::Result<Vec<String>> {
    if rest.first().ok_or_else(|| mask_error(prop, input))? != &"(" {
        return Err(mask_error(prop, input));
    }
    *rest = &rest[1..];
    let mut args = Vec::new();
    loop {
        let token = *rest.first().ok_or_else(|| mask_error(prop, input))?;
        *rest = &rest[1..];
        if token == ")" {
            break;
        }
        if token != "," {
            args.push(token.to_string());
        }
    }
    Ok(args)
}

fn mask_error(prop: &LitStr, input: &LitStr) -> syn::Error {
    syn::Error::new(
        input.span(),
        format!(
            "`{}=\"{}\"` is not a mask: write terms over `box(r[, feather])`, `ellipse([feather])`, \
             and `band(angle, width[, feather])`, combined with `plus`, `minus`, or `and` — \
             e.g. `\"box(24) minus band(45, 40)\"`.",
            prop.value(),
            input.value()
        ),
    )
}

#[cfg(test)]
mod mask_tests {
    use super::*;

    fn mask(value: &str) -> Result<TokenStream2, syn::Error> {
        parse_mask_expr(
            &LitStr::new("mask", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
    }

    #[test]
    fn a_single_box_term_parses() {
        assert!(mask("box(24)").is_ok(), "{:?}", mask("box(24)").err().map(|e| e.to_string()));
    }

    #[test]
    fn a_subtracted_band_parses() {
        assert!(
            mask("box(24) minus band(45, 40)").is_ok(),
            "{:?}",
            mask("box(24) minus band(45, 40)").err().map(|e| e.to_string())
        );
    }

    #[test]
    fn feathers_and_the_other_combinators_parse() {
        assert!(mask("box(24, 8)").is_ok());
        assert!(mask("ellipse(6) and band(0, 12)").is_ok());
        assert!(mask("ellipse plus box(4)").is_ok());
        assert!(mask("box(4) xor box(4)").is_err(), "unknown combinator refused");
    }
}

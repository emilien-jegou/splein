// Responsibility: Parses flag sets and stage-list expressions.

use super::model::*;
use super::scalar::normalize;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Expr, ExprLit, LitStr};

pub(super) fn parse_flags(syntax: FlagsSyntax, input: &LitStr) -> syn::Result<TokenStream2> {
    if normalize(&input.value()) == "none" {
        let none = &syntax.none;
        return Ok(quote! { #none });
    }
    let mut value: Option<TokenStream2> = None;
    // The flag separators are the grammar crate's: `|`, `,` or whitespace, one tokenizer for the
    // whole crate rather than a second copy of the same loop.
    for (_, token) in riode_grammar::text::tokens(&input.value(), &['|', ',']) {
        let normalized = normalize(token);
        let Some((_, flag)) = syntax
            .flags
            .iter()
            .find(|(name, _)| normalize(&name.value()) == normalized)
        else {
            return Err(syn::Error::new(
                input.span(),
                format!(
                    "invalid value for `{}`: `{}`. {}",
                    syntax.prop.value(),
                    input.value(),
                    syntax.help.value()
                ),
            ));
        };
        value = Some(match value {
            Some(previous) => quote! { (#previous | #flag) },
            None => quote! { #flag },
        });
    }
    value.ok_or_else(|| {
        syn::Error::new(
            input.span(),
            format!(
                "invalid empty value for `{}`. {}",
                syntax.prop.value(),
                syntax.help.value()
            ),
        )
    })
}

/// An expression with its invisible and written parentheses removed.
///
/// A grammar macro is handed its value as `$($value:tt)*`, so a one-token value can arrive inside a
/// `None`-delimited group (`#[rustfmt::skip]` discards it on the way out, but the parser sees it
/// first). Unwrapping here is what lets the arms below match the shape the author wrote.
fn peel(expression: Expr) -> Expr {
    match expression {
        Expr::Group(group) => peel(*group.expr),
        Expr::Paren(paren) => peel(*paren.expr),
        other => other,
    }
}

pub(super) fn parse_stage_list(
    syntax: StageListSyntax,
    tokens: TokenStream2,
) -> syn::Result<TokenStream2> {
    let collection = &syntax.collection;
    let stage = &syntax.stage;
    let geo_fn = &syntax.geo_fn;
    let expression: Expr = peel(syn::parse2(tokens.clone())?);
    match expression {
        // A colour string names one stage: `selection-fill="#3355FF55"` is a one-solid list, parsed
        // by the colour grammar at macro time, so a typo is a build error and not an unpainted run.
        Expr::Lit(ExprLit {
            lit: syn::Lit::Str(raw),
            ..
        }) => {
            let prop = &syntax.prop;
            let spec = riode_grammar::colour::parse(&raw.value()).map_err(|error| {
                syn::Error::new(
                    raw.span(),
                    format!(
                        "invalid value for `{}`: `{}`: {error}. Write a colour, a list of stages \
                         (`=[…]`), or a producer closure.",
                        prop.value(),
                        raw.value()
                    ),
                )
            })?;
            let colour = super::color::render_spec(
                prop,
                &raw,
                &syn::parse_quote!(::riode::foundation::Color::hex),
                &syn::parse_quote!(::riode::foundation::Color::rgba),
                spec,
            )?;
            let solid = &syntax.solid;
            Ok(quote! { #collection::collect([#solid::new(#colour)]) })
        }
        Expr::Array(array) if array.attrs.is_empty() => {
            if array.elems.is_empty() {
                Ok(quote! { #collection::empty() })
            } else {
                let elements = array.elems.into_iter().collect::<Vec<_>>();
                Ok(quote! {
                    #collection::from_boxes(::std::vec![
                        #(::std::boxed::Box::new(#elements) as ::std::boxed::Box<dyn #stage>),*
                    ])
                })
            }
        }
        Expr::Closure(closure) => Ok(quote! { #geo_fn(#closure) }),
        other => Ok(quote! { #other }),
    }
}

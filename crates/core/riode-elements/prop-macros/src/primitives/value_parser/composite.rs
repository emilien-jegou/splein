// Responsibility: Parses flag sets and stage-list expressions.

use super::model::*;
use super::scalar::normalize;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Expr, LitStr};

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

pub(super) fn parse_stage_list(
    syntax: StageListSyntax,
    tokens: TokenStream2,
) -> syn::Result<TokenStream2> {
    let collection = &syntax.collection;
    let stage = &syntax.stage;
    let geo_fn = &syntax.geo_fn;
    let expression: Expr = syn::parse2(tokens.clone())?;
    match expression {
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

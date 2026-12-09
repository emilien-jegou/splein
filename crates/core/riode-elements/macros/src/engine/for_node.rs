// Responsibility: The keyed `for` node — its parsed shape and its expansion.
//
// One representation, built by `child_for` from Rust's own `for … in … key={…}` between children.
// The `<for>` tag this file used to scan for is gone; an author who writes it is refused by name.

use crate::engine::children::expand_children_vec;
use crate::engine::flow_util;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// One keyed loop: item pattern, iterator expression, identity, raw body tokens.
pub(crate) struct ForNode {
    pub scope_id: usize,
    pub index: Option<syn::Ident>,
    pub item: syn::Ident,
    pub items: syn::Expr,
    pub key: ForKey,
    pub body: TokenStream2,
}

/// `key=` forms: omitted (index default), `.chain` shorthand, closure, or fn path.
pub(crate) enum ForKey {
    /// Omitted key= (warns if not a range)
    Default,
    /// Explicit positional index: `key=_` (never warns)
    Index,
    DotChain(TokenStream2),
    Closure(syn::Expr),
    Path(syn::Path),
}

pub(super) fn is_single_eq(toks: &[proc_macro2::TokenTree], j: usize) -> bool {
    use proc_macro2::TokenTree::*;
    if !matches!(toks.get(j), Some(Punct(p)) if p.as_char() == '=') {
        return false;
    }
    !matches!(toks.get(j + 1), Some(Punct(p)) if p.as_char() == '=' || p.as_char() == '>')
}

pub(super) fn parse_pattern(pat_ts: TokenStream2) -> syn::Result<(Option<syn::Ident>, syn::Ident)> {
    use syn::parse::Parser;
    if let Ok(syn::Pat::Tuple(pair)) = syn::Pat::parse_single.parse2(pat_ts.clone()) {
        if pair.elems.len() != 2 {
            return Err(syn::Error::new_spanned(
                &pat_ts,
                "view!: a keyed loop's pattern is `x` or `(i, x)`",
            ));
        }
        let mut it = pair.elems.iter();
        let a = it.next().unwrap();
        let b = it.next().unwrap();
        let ai = pat_ident(a)?;
        let bi = pat_ident(b)?;
        return Ok((Some(ai), bi));
    }
    let id: syn::Ident = syn::parse2(pat_ts)?;
    Ok((None, id))
}

fn pat_ident(pat: &syn::Pat) -> syn::Result<syn::Ident> {
    match pat {
        syn::Pat::Ident(pi) => Ok(pi.ident.clone()),
        other => Err(syn::Error::new_spanned(
            other,
            "view!: a keyed loop's pattern binds plain idents only",
        )),
    }
}

pub(super) fn parse_key(val_ts: TokenStream2) -> syn::Result<ForKey> {
    let inner = flow_util::unbrace(&val_ts);
    let itoks: Vec<proc_macro2::TokenTree> = inner.clone().into_iter().collect();

    // Explicit index opt-in: `key=_`
    if itoks.len() == 1 {
        if let Some(proc_macro2::TokenTree::Ident(id)) = itoks.first() {
            if id == "_" {
                return Ok(ForKey::Index);
            }
        }
    }

    if matches!(itoks.first(), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '.') {
        return Ok(ForKey::DotChain(inner));
    }
    if let Ok(c) = syn::parse2::<syn::ExprClosure>(inner.clone()) {
        return Ok(ForKey::Closure(syn::Expr::Closure(c)));
    }
    if let Ok(p) = syn::parse2::<syn::Path>(inner.clone()) {
        return Ok(ForKey::Path(p));
    }
    let e: syn::Expr = syn::parse2(inner)?;
    Ok(ForKey::Closure(e))
}

pub(crate) fn expand(node: &ForNode) -> TokenStream2 {
    let row_vec = match expand_children_vec(node.body.clone()) {
        Ok(v) => v,
        Err(err) => return err.to_compile_error(),
    };
    let items = &node.items;
    let scope_id = node.scope_id;
    let item = &node.item;
    let idx_pat = node
        .index
        .clone()
        .map(|i| quote! { #i })
        .unwrap_or_else(|| quote! { _i });
    let row = quote! { move |#idx_pat: usize, #item| -> ::std::vec::Vec<::riode::__contract::ChildSegment> { #row_vec } };
    match &node.key {
        ForKey::Default | ForKey::Index => {
            quote! {
                {
                    ::riode::__contract::ChildSegment::keyed_index(#items, #row)
                }
            }
        }
        ForKey::DotChain(chain) => {
            quote! {
                {
                    ::riode::__contract::ChildSegment::keyed(
                        #items,
                        |__riode_it| ::std::format!("for:{}:{}", #scope_id, __riode_it #chain),
                        #row
                    )
                }
            }
        }
        ForKey::Closure(c) => {
            quote! {
                {
                    ::riode::__contract::ChildSegment::keyed(
                        #items,
                        |__riode_it| ::std::format!("for:{}:{}", #scope_id, (#c)(__riode_it)),
                        #row
                    )
                }
            }
        }
        ForKey::Path(p) => {
            quote! {
                {
                    ::riode::__contract::ChildSegment::keyed(
                        #items,
                        |__riode_it| ::std::format!("for:{}:{}", #scope_id, #p(__riode_it)),
                        #row
                    )
                }
            }
        }
    }
}

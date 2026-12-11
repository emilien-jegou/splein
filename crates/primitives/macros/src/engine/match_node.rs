// Responsibility: The `match` control-flow node — its arm representation and its expansion.
//
// One representation, built by `child_match` from Rust's own `match` between children. The
// `<match>`/`<case>` tags this file used to scan for are gone; an author who writes them is refused
// by name.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::engine::children::expand_children_vec;

/// One match arm: pattern, optional guard, raw RSX body.
pub(crate) struct MatchArm {
    pub pat: syn::Pat,
    pub guard: Option<syn::Expr>,
    pub body: TokenStream2,
}

/// One `match` expression: scrutinee plus its arms.
pub(crate) struct MatchNode {
    pub scrut: syn::Expr,
    pub arms: Vec<MatchArm>,
}

pub(crate) fn expand(node: &MatchNode) -> syn::Result<TokenStream2> {
    let scrut = &node.scrut;
    // An arm's body is child *content*, not a segment list: `ChildSegment::Dynamic` holds a producer
    // of elements, so each body is flattened the way an `if` chain's branches are — and wrapped in
    // the same presence transport, because a match arm's child leaves under this control's contract
    // exactly like a branch's does.
    let mode = quote! { ::riode::__contract::PresenceMode::Wait };
    let mut arms = Vec::new();
    for arm in &node.arms {
        let pat = &arm.pat;
        let body = expand_children_vec(arm.body.clone())?;
        let body = quote! {
            ::riode::__contract::flatten_segments(&{ #body }).into_iter()
                .map(|e| ::riode::__contract::presence_wrap(e, #mode))
                .collect::<::std::vec::Vec<_>>()
        };
        if let Some(g) = &arm.guard {
            arms.push(quote! { #pat if #g => #body, });
        } else {
            arms.push(quote! { #pat => #body, });
        }
    }
    Ok(quote! {
        ::riode::__contract::ChildSegment::Dynamic(::std::rc::Rc::new(move || match #scrut { #(#arms)* }))
    })
}

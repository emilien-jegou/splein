// Responsibility: The `if` control-flow node — its branch representation and its expansion.
//
// One representation for the two spellings that build it: `child_if` reads the Rust-shaped chain
// between children, and that is the only spelling there is. The `<if>` tag this file used to scan
// for is gone — control flow is Rust, and an author who writes the tag is refused by name.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::engine::children::expand_children_vec;

/// One `if` chain: condition + raw RSX bodies per segment.
pub(crate) struct IfNode {
    pub cond: syn::Expr,
    pub then_body: TokenStream2,
    pub elifs: Vec<(syn::Expr, TokenStream2)>,
    pub else_body: Option<TokenStream2>,
}

pub(crate) fn expand(node: &IfNode) -> syn::Result<TokenStream2> {
    let cond = &node.cond;
    // The removal contract is the engine default: the transport exists to publish `LEAVING` to the
    // subtree, and `Wait` is what a branch has always mounted under.
    let mode = quote! { ::riode::__contract::PresenceMode::Wait };
    // Every branch child rides in the presence transport so the engine mounts
    // it under this control tag's removal contract.
    let wrap = |body| {
        quote! { ::riode::__contract::flatten_segments(&{ #body }).into_iter().map(|e| ::riode::__contract::presence_wrap(e, #mode)).collect::<::std::vec::Vec<_>>() }
    };
    let then_v = wrap(expand_children_vec(node.then_body.clone())?);
    let mut out = quote! { if #cond { #then_v } };
    for (c, b) in &node.elifs {
        let v = wrap(expand_children_vec(b.clone())?);
        out = quote! { #out else if #c { #v } };
    }
    if let Some(e) = &node.else_body {
        let v = wrap(expand_children_vec(e.clone())?);
        out = quote! { #out else { #v } };
    } else {
        out = quote! { #out else { ::std::vec![] } };
    }
    Ok(quote! {
        ::riode::__contract::ChildSegment::Dynamic(::std::rc::Rc::new(move || #out))
    })
}

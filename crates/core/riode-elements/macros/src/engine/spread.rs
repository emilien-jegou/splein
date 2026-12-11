// Responsibility: The `{..props}` spread — a typed props value spliced into an attribute chain.

use proc_macro2::TokenStream as TokenStream2;
use proc_macro2::TokenTree;
use quote::quote;
use riode_rsx::node::NodeBlock;

/// Extracts the props expression from an attribute-position block.
///
/// `{..p}` in a header spreads the typed props value `p`; the caller decides
/// how it lands (element bundles apply onto the builder chain, component
/// builders take the value as the chain itself). Anything else in attribute
/// position is refused — computed attributes were never supported here.
pub(crate) fn spread_expr(block: &NodeBlock, site: &str) -> syn::Result<TokenStream2> {
    let NodeBlock::ValidBlock(inner) = block else {
        return Err(syn::Error::new_spanned(
            block,
            format!("view!: only `{{..props}}` spreads are supported in {site} position"),
        ));
    };
    let tokens: Vec<TokenTree> = crate::primitives::attr::strip_braces(inner).into_iter().collect();
    let is_spread = matches!(tokens.first(), Some(TokenTree::Punct(p)) if p.as_char() == '.')
        && matches!(tokens.get(1), Some(TokenTree::Punct(p)) if p.as_char() == '.');
    if !is_spread {
        return Err(syn::Error::new_spanned(
            block,
            format!("view!: only `{{..props}}` spreads are supported in {site} position"),
        ));
    }
    let rest: TokenStream2 = tokens.into_iter().skip(2).collect();
    let expr: syn::Expr = syn::parse2(rest)?;
    Ok(quote! { #expr })
}

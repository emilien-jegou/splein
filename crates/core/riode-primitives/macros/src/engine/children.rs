// Responsibility: Recursive lowering of RSX child lists and control-flow splices.

use super::ast::{element_expr, ViewNode};
use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_rsx::node::Node;

pub(crate) fn expand_children_vec(tokens: TokenStream2) -> syn::Result<TokenStream2> {
    let mut flow = FlowTables::default();
    let rewritten = flow.extract(tokens);
    let config = riode_rsx::ParserConfig::default()
        .recover_block(true)
        .raw_text_elements(riode_macro_support::schema::tags::raw_text_tags().collect());
    let parser = riode_rsx::Parser::new(config);
    let (nodes, errors) = parser.parse_recoverable(rewritten).split_vec();
    let mut error_out = quote! {};
    for e in errors {
        let t = e.emit_as_expr_tokens();
        error_out = quote! { #error_out #t; };
    }
    let mut items = Vec::new();
    for c in &nodes {
        items.push(child_segment(c, &flow)?);
    }
    Ok(quote! { { #error_out ::std::vec![#(#items),*] } })
}

pub(crate) fn children_vec(children: &[ViewNode], flow: &FlowTables) -> syn::Result<TokenStream2> {
    let mut items = Vec::new();
    for c in children {
        items.push(child_expr(c, flow)?);
    }
    // A container that owns no typography of its own lends `text::run`: the child
    // value decides whether that run is ever built.
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    Ok(quote! {
        {
            let mut __riode_kids: ::std::vec::Vec<::riode::__contract::Element> = ::std::vec::Vec::new();
            #(::riode::__contract::IntoSplice::splice_into(
                #items,
                &mut __riode_kids,
                &mut #primitives::text::run,
            );)*
            __riode_kids
        }
    })
}

pub(crate) fn children_segments_vec(
    children: &[ViewNode],
    flow: &FlowTables,
) -> syn::Result<TokenStream2> {
    let mut items = Vec::new();
    for c in children {
        items.push(child_segment(c, flow)?);
    }
    Ok(quote! { ::std::vec![#(#items),*] })
}

pub(crate) fn child_segment(node: &ViewNode, flow: &FlowTables) -> syn::Result<TokenStream2> {
    if is_control_child(node) {
        let ident_ts: TokenStream2 = match node {
            Node::Block(riode_rsx::node::NodeBlock::ValidBlock(b)) => quote! { #b },
            _ => unreachable!(),
        };
        return flow.splice(ident_ts);
    }
    let e = child_expr(node, flow)?;
    let e = flow.splice(e)?;
    Ok(quote! { ::riode::__contract::ChildSegment::Static(#e) })
}

pub(crate) fn child_expr(node: &ViewNode, flow: &FlowTables) -> syn::Result<TokenStream2> {
    match node {
        Node::Element(el) => {
            let e = element_expr(el, flow)?;
            Ok(quote! { ::std::vec![::riode::__contract::IntoElement::into_element(#e)] })
        }
        Node::Text(t) => {
            // A text child with `{ident}` holes is an interpolation: the
            // tracked computed lands in the same `IntoProp<String>` slot a
            // literal would. Hole-free literals stay `&str`.
            let content = super::interpolate::text_child(&t.value_string());
            let primitives = riode_macro_support::runtime_paths::primitives_path();
            Ok(
                quote! { ::std::vec![::riode::__contract::IntoElement::into_element(#primitives::text::build().child(#content))] },
            )
        }
        Node::Block(b) => {
            // The value's type decides element-or-text, so the run factory travels with
            // it: this container owns no typography, and `text::run` is the unstyled
            // answer. A `<col>` is asked instead — see `GroupElement::content`.
            let inner = match b {
                riode_rsx::node::NodeBlock::ValidBlock(block) => {
                    crate::primitives::attr::strip_braces(block)
                }
                other => quote! { #other },
            };
            let primitives = riode_macro_support::runtime_paths::primitives_path();
            Ok(quote! {
                ::riode::__contract::view_child(#inner, &mut #primitives::text::run)
            })
        }
        Node::Fragment(f) => {
            let kids = children_vec(&f.children, flow)?;
            let primitives = riode_macro_support::runtime_paths::primitives_path();
            Ok(quote! {
                ::riode::__contract::view_child(#kids, &mut #primitives::text::run)
            })
        }
        _ => Err(syn::Error::new_spanned(
            node,
            "view!: unsupported child node",
        )),
    }
}

pub(crate) fn is_control_child(node: &ViewNode) -> bool {
    let Node::Block(riode_rsx::node::NodeBlock::ValidBlock(inner)) = node else {
        return false;
    };
    if inner.stmts.len() != 1 {
        return false;
    }
    match inner.stmts.first() {
        Some(syn::Stmt::Expr(syn::Expr::Path(p), None)) => p
            .path
            .get_ident()
            .is_some_and(|id| crate::engine::flow_util::is_control_placeholder(&id.to_string())),
        _ => false,
    }
}

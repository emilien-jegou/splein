// Responsibility: Host-agnostic RSX compilation engine, token stream tree lowering, and primitive dispatch.

pub(crate) mod ast;
pub(crate) mod attr_node;
pub(crate) mod axis_value;
pub(crate) mod child_for;
pub(crate) mod child_if;
pub(crate) mod child_match;
pub(crate) mod children;
pub(crate) mod component_arms;
mod component_expr;
pub(crate) mod component_value;
pub(crate) mod flow;
pub(crate) mod flow_util;
pub(crate) mod for_node;
pub(crate) mod generic;
pub(crate) mod if_node;
mod interpolate;
pub(crate) mod match_node;
pub(crate) mod nested;
pub(crate) mod placement;
mod prop_value;
pub(crate) mod shorthand;
mod spread;

pub(crate) use ast::element_expr;
pub(crate) use children::is_control_child;
pub(crate) use nested::nested_element_value;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use riode_rsx::node::Node;

pub(crate) fn view_expand(tokens: TokenStream2) -> syn::Result<TokenStream2> {
    let tokens = shorthand::rewrite(tokens)?;
    // `@name` inside an attribute value is a read, not a name: it becomes the tag's typed accessor
    // and the value becomes live, before the parser (which only knows `@name` in name position)
    // ever sees it.
    let tokens = axis_value::rewrite(tokens);
    let mut flow = flow::FlowTables::default();
    let rewritten = flow.extract(tokens);
    flow.warn();
    let config = riode_rsx::ParserConfig::default()
        .recover_block(true)
        .raw_text_elements(riode_vocabulary::tags::raw_text_tags().collect());
    let parser = riode_rsx::Parser::new(config);
    let (nodes, errors) = parser.parse_recoverable(rewritten).split_vec();
    let mut out = quote! {};
    for e in errors {
        let t = e.emit_as_expr_tokens();
        out = quote! { #out #t; };
    }
    match nodes.as_slice() {
        [] => Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: expected at least one element",
        )),
        [single] => {
            if is_control_child(single) {
                return Err(syn::Error::new_spanned(
                    single,
                    "view!: control nodes are not layout roots — wrap in a `<g>`",
                ));
            }
            if matches!(single, Node::Fragment(_)) {
                return Err(syn::Error::new_spanned(
                    single,
                    "view!: fragment at root — wrap in a `<g>`",
                ));
            }

            let expr = match single {
                Node::Element(el) => element_expr(el, &flow)?,
                Node::Text(t) => {
                    // A root text child with `{ident}` holes is an
                    // interpolation, same as any text child.
                    let s = t.value_string();
                    let content = interpolate::text_child(&s);
                    let primitives = riode_macro_support::runtime_paths::primitives_path();
                    quote! { ::riode::__contract::IntoElement::into_element(#primitives::text::build().child(#content)) }
                }
                Node::Block(b) => {
                    let inner = match b {
                        riode_rsx::node::NodeBlock::ValidBlock(block) => {
                            children::refuse_frozen_branch(block)?;
                            crate::primitives::attr::strip_braces(block)
                        }
                        other => quote! { #other },
                    };
                    quote! { ::riode::__contract::IntoElement::into_element(#inner) }
                }
                _ => {
                    return Err(syn::Error::new_spanned(
                        single,
                        "view!: unsupported root node",
                    ))
                }
            };

            let body = flow.splice(expr)?;
            Ok(quote! {
                {
                    #out #body
                }
            })
        }
        _ => Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: multiple roots — wrap in a `<g>`",
        )),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

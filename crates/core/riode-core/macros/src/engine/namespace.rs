// Responsibility: The namespaced arms a component's attribute dispatch carries — one per `#[prop(expand)]`
// argument, keyed by the namespace that argument serves.

//! A component takes a record whole (`#[prop(expand)] on: Listener`), and the record declares the
//! namespace its members belong to (`#[props(default_ns = "on")]`). This module is the
//! component's half of that: the arm that turns `<Chip on:click={…}>` into a call on the record,
//! and the arm that refuses a namespace the component does not serve.
//!
//! Two things are deliberate:
//!
//! - **The member name is not checked here.** The component does not know the record's fields — the
//!   record does, in its own dispatcher — so the arm forwards the member token and lets the record's
//!   `compile_error!` name the members it declares. One list, one place.
//! - **A rename is resolved here.** `#[prop(expand, ns = "onv2")]` serves one record under another name,
//!   so the arm forwards the member with *no* namespace (a leading colon), which is the record's
//!   second door: "the namespace was resolved upstream". The record still says which members exist.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

/// One `#[prop(expand)]` argument as the call site sees it.
pub(crate) struct Served {
    /// The namespace this component answers for that argument.
    pub namespace: String,
    /// The component serves it under another name (`#[prop(expand, ns = "onv2")]`), so a call site's
    /// namespace is already resolved and the record's own declaration is not consulted.
    pub renamed: bool,
    /// The record's type, whose `{Type}_attrs!` dispatcher the arm calls.
    pub ty: syn::Type,
}

/// The `{Type}_attrs` dispatcher macro the derive emits beside a bundle type.
pub(crate) fn bundle_attrs_ident(ty: &syn::Type) -> syn::Ident {
    let syn::Type::Path(path) = ty else {
        return syn::Ident::new("__riode_no_bundle", proc_macro2::Span::call_site());
    };
    let Some(segment) = path.path.segments.last() else {
        return syn::Ident::new("__riode_no_bundle", proc_macro2::Span::call_site());
    };
    format_ident!("{}_attrs", segment.ident)
}

/// The namespace arms, and the arm that refuses every other namespace.
///
/// Always emitted, even when the component serves none: a namespaced attribute on a component that
/// has no namespace is a mistake the call site can see, and the alternative is the parser's own
/// "no rules expected the token `:`".
pub(crate) fn arms(name: &syn::Ident, served: &[Served]) -> TokenStream2 {
    let name_str = name.to_string();
    let mut arms: Vec<TokenStream2> = Vec::new();
    for entry in served {
        let namespace = format_ident!("{}", entry.namespace);
        let dispatch = bundle_attrs_ident(&entry.ty);
        let forwarded = if entry.renamed {
            // Resolved upstream: the leading colon is the record's "no namespace left to check".
            quote! { : $member }
        } else {
            quote! { #namespace : $member }
        };
        // The record's dispatcher already expands to the `FnOnce(&mut Record)` the bundle applies,
        // so the arm hands it over: no wrapper closure, and one member list.
        arms.push(quote! {
            (#namespace : $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                |__b| __b.__bundle(#dispatch!(#forwarded = $v, syntax = $syntax, core = $core))
            };
        });
    }
    let served_list = match served {
        [] => " — it takes no namespaced attributes".to_string(),
        entries => {
            let names: Vec<String> = entries
                .iter()
                .map(|entry| format!("`{}`", entry.namespace))
                .collect();
            format!(" — it serves {}", names.join(", "))
        }
    };
    arms.push(quote! {
        ($ns:ident : $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
            ::core::compile_error!(::core::concat!(
                "`", ::core::stringify!($ns), ":` is not a namespace `", #name_str, "` serves",
                #served_list
            ))
        };
    });
    quote! { #(#arms)* }
}

#[cfg(test)]
#[path = "namespace_tests.rs"]
mod tests;

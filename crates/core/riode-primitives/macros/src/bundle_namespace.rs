// Responsibility: The namespace arms a bundle's attribute dispatcher carries — `#[props(default_ns
// = "…")]` on the record, and the two doors a namespaced call site comes through.

//! A record declares the namespace it serves (`on`), and its dispatcher answers three shapes:
//!
//! - `on : click = …` — the call site wrote the namespace, and the record says whether it is its
//!   own. This is what a `view!` produces for `<Chip on:click={…}>`.
//! - `: click = …` — a component serves this record under another name (`#[prop(expand, ns = "onv2")]`),
//!   so the namespace was resolved upstream. The leading colon is that statement: nothing left to
//!   check, one member list to match.
//! - `other : click = …` — a namespace this record does not serve, refused with the one it does.
//!
//! The member list is never repeated here: every door delegates to the member arms the derive
//! already emits for the fields, so a member added to the struct is a member of every door at once.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// The namespace a record declares, as a macro matcher token.
///
/// A namespace is written before a colon at the call site, so it is an identifier and nothing else;
/// the derive refuses anything that would not be one rather than emitting an arm that can never
/// match.
pub(crate) fn namespace_ident(namespace: &str) -> syn::Result<syn::Ident> {
    // `_` is reserved in the DSL, so a declaration cannot state it even though an identifier can.
    if let Some(kebab) = riode_grammar::spelling::kebab_spelling(namespace) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!(
                "`default_ns = \"{namespace}\"` — `_` is reserved in an attribute name: a namespace is \
                 one kebab word, so write `{kebab}`"
            ),
        ));
    }
    syn::parse_str::<syn::Ident>(namespace).map_err(|_| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`default_ns = \"{namespace}\"` is not an identifier: a namespace is written before a colon (`on:click`), so it must be one word"),
        )
    })
}

/// The arms a namespaced record's dispatcher carries, ahead of the member arms they delegate to.
pub(crate) fn arms(name: &syn::Ident, namespace: Option<&str>) -> syn::Result<TokenStream2> {
    let name_str = name.to_string();
    let Some(namespace) = namespace else {
        return Ok(quote! {
            ($ns:ident : $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                ::core::compile_error!(::core::concat!(
                    "`", ::core::stringify!($ns), ":` is a namespace, and `", #name_str,
                    "` declares none — add #[props(default_ns = \"...\")] to `", #name_str, "`"
                ))
            };
        });
    };
    let declared = namespace_ident(namespace)?;
    let declared_str = namespace;
    let dispatch = quote::format_ident!("{}_attrs", name);
    // Each door is a pure rename: the member arms already expand to the `FnOnce(&mut Record)` the
    // caller applies, so a door only drops the namespace and hands the rest over untouched.
    Ok(quote! {
        (#declared : $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
            #dispatch!($member = $v, syntax = $syntax, core = $core)
        };
        (: $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
            #dispatch!($member = $v, syntax = $syntax, core = $core)
        };
        ($ns:ident : $member:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
            ::core::compile_error!(::core::concat!(
                "`", ::core::stringify!($ns), ":` is not a namespace `", #name_str,
                "` serves — it serves `", #declared_str, "`"
            ))
        };
    })
}

#[cfg(test)]
#[path = "bundle_namespace_tests.rs"]
mod tests;

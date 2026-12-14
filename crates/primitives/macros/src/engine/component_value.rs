// Responsibility: A component tag's name-shaped writes — the axis override's handle write, and the
// value an attribute name lowers to through the shared vocabulary table.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

/// One override write for a component tag: the instance's handle, the group's bit order, and the
/// component's own declaration as the vocabulary — the same pair a read uses, so a write and a
/// condition can never disagree about whether `@name` exists.
pub(super) fn component_axis_write(tag: &str, name: &str, value: &TokenStream2) -> TokenStream2 {
    let tag_ident = format_ident!("{}", tag);
    let method = format_ident!("{}", name.replace('-', "_"));
    let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
    quote! {
        const _: () = assert!(
            ::riode::dsl::axis::declares(
                <#tag_ident as ::riode::dsl::HasAxes>::AXES,
                #name_lit,
            ),
            ::std::concat!(
                "view!: this component does not declare `@",
                #name_lit,
                "` — declare it as an argument, `#[axe] ",
                #name_lit,
                ": bool`"
            )
        );
        <<#tag_ident as ::riode::dsl::AxesAccess>::Group as ::riode::dsl::axis::AxesGroup>::with(
            __caxes.clone(),
        ).#method().set(#value);
    }
}

/// A component attribute's value, with the literal table applied by **name**.
///
/// The dispatch macro on the other side parses a literal only when the component declared
/// `#[prop(grammar = …)]` for that argument, and it cannot consult the table at all — `riode-macros` sits
/// below the schema, which is why the declaration exists. This layer may: the table is a fact about
/// the *name*, so a name it routes reads the same words on a component as on an element. That is
/// what lets `<scroll>` become a component without losing `axis="y"`, and what makes a vocabulary
/// one word in one place instead of one per layer.
///
/// What is inherited is the **viewport** vocabulary and nothing else — `axis`, `overscroll`,
/// `scrollbar`, `snap` — because that is the vocabulary a component that *is* a viewport must keep.
/// Broader inheritance is a trap the table already demonstrated: `label` is an a11y row, so a
/// component with a `&'static str` label would have been handed the a11y grammar's `String`. Two
/// more exclusions are deliberate: a *size* (`w`, `h` — the prop's own type parses it, and the
/// table's `Sized` grammar answers a `Sizing`) and a namespaced key (`on:` is an event, and its
/// member list is the namespace's business, not the table's).
pub(super) fn value_by_name(key: &str, attr: &riode_rsx::node::KeyedAttribute) -> TokenStream2 {
    let literal = matches!(
        crate::primitives::attr::attr_expr(attr),
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(_),
            ..
        }))
    );
    if !literal || key.contains(':') {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    let method = crate::primitives::attr::plain_method(key);
    if !riode_vocabulary::viewport_property(&method) {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    if !matches!(
        riode_vocabulary::group_grammar(&method),
        Some(riode_vocabulary::Grammar::Group)
    ) {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let prop = format_ident!("{}", method);
    let value = crate::primitives::attr::attr_value_tokens(attr);
    quote! { #primitives::group::syntax::#prop::__prop!(#value) }
}

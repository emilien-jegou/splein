// Responsibility: The `#[props]` bundle's apply surface — `gather_into`,
// `apply_to`, and the per-field setters the derive generates (T6.8).

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use super::props_bundle::{handler_member, prop_argument, BundleField, HandlerKind};

#[allow(clippy::too_many_lines)]
pub(crate) fn helpers(
    name: &syn::Ident,
    vis: &syn::Visibility,
    fields: &[BundleField],
    namespace: Option<&str>,
) -> TokenStream2 {
    let namespaced = namespace.is_some();
    let gathers = fields.iter().map(|f| {
        let (f, optional) = (&f.name, f.optional);
        if optional {
            quote! {
                if let ::std::option::Option::Some(value) = &self.#f {
                    target.#f = ::std::option::Option::Some(value.clone());
                }
            }
        } else {
            quote! { target.#f = self.#f.clone(); }
        }
    });
    let applies = fields.iter().map(|f| {
        let (f, optional, set) = (&f.name, f.optional, f.set);
        if set {
            // The `#[prop(set)]` route: the element builder's own setter, the
            // field's name spelling the call (T6.8) — a `Prop<…>` value
            // satisfies the setter's `IntoProp` bound as-is.
            if optional {
                quote! {
                    if let ::std::option::Option::Some(value) = self.#f {
                        builder = builder.#f(value);
                    }
                }
            } else {
                quote! { builder = builder.#f(self.#f); }
            }
        } else if optional {
            quote! {
                if let ::std::option::Option::Some(value) = self.#f {
                    builder = builder.prop::<#f>(value);
                }
            }
        } else {
            quote! { builder = builder.prop::<#f>(self.#f); }
        }
    });
    // T6.8: the bundle grows one setter per field, so a caller composes a
    // bundle in code (`GroupPositionProps::new().w(320.0)`) without the
    // dispatch macro. A `Prop<…>` field converts through `IntoProp` — the
    // same conversion the setter would run; other fields store the typed
    // value.
    let setters = fields.iter().map(|f| {
        let (f, set, inner, optional) = (&f.name, f.set, &f.inner, f.optional);
        if let Some((kind, event)) = handler_member(inner) {
            // A handler member takes the closure itself, exactly as the element's own `on:` setter
            // does — the stored type is an implementation detail of the record. `Callback` is total
            // (empty is a value there), `Handler` is stored behind the record's `Option`, which is
            // how the record remembers whether the caller named the member at all.
            let ctor = match kind {
                HandlerKind::Handler => quote! { ::riode::input::Handler::new },
                HandlerKind::Callback => quote! { ::riode::input::Callback::new },
            };
            let store = if optional {
                quote! { ::std::option::Option::Some(#ctor(f)) }
            } else {
                quote! { #ctor(f) }
            };
            return quote! {
                pub fn #f<R: ::core::convert::Into<::riode::input::Propagation> + 'static>(
                    mut self,
                    f: impl ::core::ops::Fn(&#event) -> R + 'static,
                ) -> Self {
                    self.#f = #store;
                    self
                }
            };
        }
        if set {
            if let Some(arg) = prop_argument(inner) {
                return quote! {
                    pub fn #f(mut self, value: impl ::riode::reactive::prop::IntoProp<#arg>) -> Self {
                        self.#f = ::std::option::Option::Some(
                            ::riode::reactive::prop::IntoProp::into_prop(value),
                        );
                        self
                    }
                };
            }
            return quote! {
                pub fn #f(mut self, value: #inner) -> Self {
                    self.#f = ::std::option::Option::Some(value);
                    self
                }
            };
        }
        quote! {
            pub fn #f(mut self, value: impl ::core::convert::Into<#inner>) -> Self {
                self.#f = ::std::option::Option::Some(value.into());
                self
            }
        }
    });
    let ns_lit = match namespace {
        Some(namespace) => quote! { ::std::option::Option::Some(#namespace) },
        None => quote! { ::std::option::Option::None },
    };
    let member_lits: Vec<String> = fields
        .iter()
        .map(|f| f.name.to_string())
        .collect();
    let member_lits = member_lits.iter().map(|name| {
        let lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
        quote! { #lit }
    });
    let doc_gather = format!("Copies every `Some` field of this `{name}` into `target` — what a `{{..bundle}}` spread onto a component tag expands to (T6.2).");
    let doc_new = format!("A `{name}` with every field `None`.");
    let defaults = fields.iter().map(|f| {
        let f = &f.name;
        quote! { #f: ::core::default::Default::default() }
    });
    let doc_apply = format!("Applies every `Some` field of this `{name}` onto a group builder, in field order — what a `{{..bundle}}` spread onto a `<g>` expands to. Each field's name is its marker type.");
    // A record that declares a namespace is not a paint bundle: its members are events a component
    // owns, and "apply onto a `<g>`" would mean calling setters it does not have. What it offers
    // instead is `gather_into` (the `{..record}` spread) and the dispatch macro, which is how it
    // reaches a box — through a component that took it whole.
    let apply_method = if namespaced {
        quote! {}
    } else {
        quote! {
            #[doc = #doc_apply]
            #vis fn apply_to(
                self,
                mut builder: ::riode_primitives::group::GroupElement,
            ) -> ::riode_primitives::group::GroupElement {
                #(#applies)*
                builder
            }
        }
    };
    let body_items = quote! {
        #[doc = #doc_gather]
        #vis fn gather_into(&self, target: &mut #name) {
            #(#gathers)*
        }

        #apply_method

        #(#setters)*
    };
    let default_impl = quote! {
        impl ::core::default::Default for #name {
            fn default() -> Self {
                Self { #(#defaults,)* }
            }
        }
    };
    let new_impl = quote! {
        impl #name {
            #[doc = #doc_new]
            pub fn new() -> Self {
                ::core::default::Default::default()
            }

            /// The namespace this record's members belong to, or `None` for a record that answers no
            /// namespace (a paint bundle).
            ///
            /// Published because a component cannot see a record's fields: the expansion that takes
            /// the record whole is in another crate, and the check that a member is declared once
            /// needs both lists — this one, and the arguments' own.
            pub const NS: ::std::option::Option<&'static str> = #ns_lit;

            /// The member names this record answers, in declaration order.
            pub const MEMBERS: &'static [&'static str] = &[#(#member_lits),*];
        }
    };
    quote! {
        impl #name {
            #body_items
        }
        #default_impl
        #new_impl
    }
}


// Responsibility: Validates named element-prop metadata and generates its marker implementation.

use quote::quote;
use syn::DeriveInput;

struct PropAttrs {
    name: Option<syn::Ident>,
    order: Option<syn::LitInt>,
    ctor: Option<syn::Path>,
    args: Option<syn::Type>,
    exclusive: Option<syn::LitStr>,
}

fn parse_prop_attrs(input: &DeriveInput) -> syn::Result<PropAttrs> {
    use syn::{LitInt, Path, Type};

    let mut attrs = PropAttrs {
        name: None,
        order: None,
        ctor: None,
        args: None,
        exclusive: None,
    };
    for attr in &input.attrs {
        if !attr.path().is_ident("prop") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("name") {
                if attrs.name.is_some() {
                    return Err(meta.error("`name` may only be specified once"));
                }
                attrs.name = Some(meta.value()?.parse::<syn::Ident>()?);
            } else if meta.path.is_ident("order") {
                if attrs.order.is_some() {
                    return Err(meta.error("`order` may only be specified once"));
                }
                attrs.order = Some(meta.value()?.parse::<LitInt>()?);
            } else if meta.path.is_ident("ctor") {
                if attrs.ctor.is_some() {
                    return Err(meta.error("`ctor` may only be specified once"));
                }
                attrs.ctor = Some(meta.value()?.parse::<Path>()?);
            } else if meta.path.is_ident("args") {
                if attrs.args.is_some() {
                    return Err(meta.error("`args` may only be specified once"));
                }
                attrs.args = Some(meta.value()?.parse::<Type>()?);
            } else if meta.path.is_ident("exclusive") {
                if attrs.exclusive.is_some() {
                    return Err(meta.error("`exclusive` may only be specified once"));
                }
                attrs.exclusive = Some(meta.value()?.parse::<syn::LitStr>()?);
            } else {
                return Err(meta.error(
                    "unsupported prop option; expected name, order, ctor, args, or exclusive",
                ));
            }
            Ok(())
        })?;
    }
    Ok(attrs)
}

pub(crate) fn expand(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    use quote::format_ident;
    use syn::{LitInt, Path, Type};

    let attrs = parse_prop_attrs(&input)?;
    let name = attrs.name;
    let order = attrs.order;
    let ctor = attrs.ctor;
    let args = attrs.args;
    let exclusive = attrs.exclusive;

    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "ViewProps cannot be derived for generic value types",
        ));
    }
    let name = name.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(name = ...)]`")
    })?;
    let prop_name = name.to_string();
    if !is_prop_ident(&prop_name) {
        return Err(syn::Error::new_spanned(
            &name,
            "prop names must be snake_case Rust identifiers",
        ));
    }
    if is_reserved_prop_name(&prop_name) {
        return Err(syn::Error::new_spanned(
            &name,
            format!("`{prop_name}` is reserved for a built-in group property"),
        ));
    }
    let order = order.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(order = ...)]`")
    })?;
    let order = order.base10_parse::<u32>().map_err(|_| {
        syn::Error::new_spanned(
            &order,
            "`order` must be an integer in the range 0..=u32::MAX",
        )
    })?;
    let ctor = ctor.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "ViewProps requires `#[prop(ctor = ...)]`")
    })?;
    let args = args.ok_or_else(|| {
        syn::Error::new_spanned(
            &input.ident,
            "ViewProps requires `#[prop(args = Type)]`; constructor signatures are not visible to derive macros",
        )
    })?;
    let value = input.ident;
    let marker = format_ident!("{}", name);
    let visibility = input.vis;
    let exclusive = match exclusive {
        Some(group) if group.value().trim().is_empty() => {
            return Err(syn::Error::new_spanned(
                group,
                "`exclusive` group names must not be empty",
            ));
        }
        Some(group) => quote! { Some(#group) },
        None => quote! { None },
    };

    let ctor_args = match &args {
        Type::Tuple(tuple) => {
            let names = (0..tuple.elems.len())
                .map(|i| format_ident!("arg_{i}"))
                .collect::<Vec<_>>();
            let call = quote! { #value::#ctor(#(#names),*) };
            quote! {
                let (#(#names,)*) = args;
                #call
            }
        }
        _ => quote! { #value::#ctor(args) },
    };
    Ok(quote! {
        #[allow(non_camel_case_types)]
        #visibility struct #marker;

        impl ::riode::dsl::GroupViewProp for #marker {
            const NAME: &'static str = stringify!(#marker);
            const ORDER: u32 = #order;
            const EXCLUSIVE: Option<&'static str> = #exclusive;
            type Args = #args;
            type Value = #value;

            fn build(args: Self::Args) -> Self::Value {
                #ctor_args
            }
        }
    })
}

fn is_prop_ident(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_reserved_prop_name(name: &str) -> bool {
    crate::engine::generic::is_group_builtin(name)
}

#[cfg(test)]
mod view_props_tests {
    use super::expand as expand_impl;
    use syn::DeriveInput;

    fn expand(input: DeriveInput) -> Result<proc_macro2::TokenStream, String> {
        expand_impl(input).map_err(|error| error.to_string())
    }

    #[test]
    fn duplicate_options_are_rejected_at_the_prop_attribute() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 10, order = 20, ctor = new, args = u32)]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`order` may only be specified once"));
    }

    #[test]
    fn out_of_range_order_has_a_direct_diagnostic() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 4294967296, ctor = new, args = u32)]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`order` must be an integer"));
    }

    #[test]
    fn empty_exclusive_group_is_rejected() {
        let input: DeriveInput = syn::parse_quote! {
            #[prop(name = example, order = 10, ctor = new, args = u32, exclusive = "  ")]
            struct Example;
        };
        let error = expand(input).unwrap_err();
        assert!(error.contains("`exclusive` group names must not be empty"));
    }
}

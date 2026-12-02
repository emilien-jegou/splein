// Responsibility: `#[props]` — a bundle struct owns its attribute surface (T6.1).

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{parse_macro_input, DeriveInput};

pub(crate) fn expand(input: TokenStream) -> TokenStream {
    match expand_impl(parse_macro_input!(input as DeriveInput)) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

struct BundleField {
    name: syn::Ident,
    /// The `Option<…>` inner type, or the type itself when not optional.
    inner: syn::Type,
    optional: bool,
    /// The `#[grammar(...)]` path: a single ident names a framework grammar
    /// module (`paint`, `shadow`, …); a multi-segment path is a custom
    /// grammar macro, addressed as written.
    grammar: Option<syn::Path>,
}

fn expand_impl(input: DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let vis = &input.vis;
    let named = match &input.data {
        syn::Data::Struct(data) => match &data.fields {
            syn::Fields::Named(fields) => fields,
            _ => {
                return Err(syn::Error::new_spanned(
                    &input.ident,
                    "#[props] requires a struct with named fields",
                ))
            }
        },
        _ => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "#[props] applies to structs",
            ))
        }
    };

    let mut fields = Vec::new();
    for field in &named.named {
        let Some(name) = field.ident.clone() else {
            continue;
        };
        let mut grammar = None;
        for attr in &field.attrs {
            if !attr.path().is_ident("grammar") {
                continue;
            }
            if grammar.is_some() {
                return Err(syn::Error::new_spanned(
                    attr,
                    "`#[grammar(...)]` may only be specified once per field",
                ));
            }
            grammar = Some(attr.parse_args_with(syn::Path::parse_mod_style)?);
        }
        let (optional, inner) = match strip_outer_option(&field.ty) {
            Some(inner) => (true, inner),
            None => (false, field.ty.clone()),
        };
        fields.push(BundleField {
            name,
            inner,
            optional,
            grammar,
        });
    }
    if fields.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "#[props] bundles carry at least one field",
        ));
    }

    let dispatch = dispatch_macro(name, &fields);
    let helpers = helpers(name, vis, &fields);

    // The helpers are plain code: their paths resolve in THIS crate, so the
    // rewriter maps them (`::riode_elements` → `crate` here, the facade's
    // hidden re-export downstream). The dispatch macro's BODY is deliberately
    // left untouched — it resolves at its use sites.
    let plain = crate::runtime_paths::rewrite(quote! { #helpers });
    Ok(quote! {
        #dispatch
        #plain
    })
}

/// The bundle's dispatch macro (T6.1): one explicit arm per field — a
/// literal arm that runs the field's grammar when it declared one, and an
/// expression arm that stores the typed value. Arms emit an
/// `FnOnce(&mut Bundle)` closure; the terminal arm is a compile error
/// naming the bundle, never a pass-through.
///
/// The `syntax` parameter carries the grammar-macro base the CALLER
/// resolved for its own crate context (view! passes the elements syntax
/// module), so this body names no grammar path of its own.
fn dispatch_macro(name: &syn::Ident, fields: &[BundleField]) -> TokenStream2 {
    let macro_name = format_ident!("{}_attrs", name);
    let doc = format!(
        "The attribute surface of [`{name}`] (T6.1): `key = value` arms \
         gather into one `FnOnce(&mut {name})`. A string literal parses \
         through the field's declared grammar; the syntax base comes from \
         the caller (`syntax = <path>`)."
    );
    let mut arms = Vec::new();
    for field in fields {
        let f = &field.name;
        let store = |value: &TokenStream2| -> TokenStream2 {
            if field.optional {
                quote! { __b.#f = ::std::option::Option::Some(#value); }
            } else {
                quote! { __b.#f = #value; }
            }
        };
        if let Some(grammar) = &field.grammar {
            if grammar.segments.len() == 1 {
                // A framework grammar: resolved through the caller's syntax base.
                let stored = store(&quote! { $syntax::#grammar::__prop!($v) });
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path) => { |__b| #stored };
                });
            } else {
                // A custom grammar macro: addressed as written, so it
                // resolves in the crate the bundle's author deps.
                let stored = store(&quote! { #grammar!($v) });
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path) => { |__b| #stored };
                });
            }
        }
        let expr = typed_expr(&field.inner);
        let stored = store(&expr);
        arms.push(quote! {
            (#f = $v:expr, syntax = $syntax:path) => { |__b| #stored };
        });
    }
    let name_str = name.to_string();
    arms.push(quote! {
        ($key:ident = $v:tt, syntax = $syntax:path) => {
            ::core::panic!(::core::concat!(
                "attribute `", ::core::stringify!($key),
                "` takes no string form on ", #name_str,
                " — declare it with #[grammar(...)] or pass a typed value"
            ))
        };
    });
    quote! {
        #[doc = #doc]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! #macro_name {
            #(#arms)*
        }
        #[doc = "Scoped beside the bundle (module path), so one `use` reaches it across modules."]
        #[allow(unused_imports)]
        pub use #macro_name;
    }
}

/// The stored-value expression for an expression-form arm: numbers resolve
/// through `IntoPropValue` (the setter conversion, evaluated at build);
/// everything else converts with `Into` — the same split the generated
/// component setters make.
fn typed_expr(inner: &syn::Type) -> TokenStream2 {
    if is_number_type(inner) {
        // The cast is the whole conversion, and the body names no workspace
        // path: a dispatch macro's body resolves at its use site.
        quote! { ($v) as #inner }
    } else {
        quote! { ::core::convert::Into::<#inner>::into($v) }
    }
}

fn is_number_type(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    matches!(segment.ident.to_string().as_str(), "f32" | "i32" | "u32" | "f64")
}

/// The bundle's helper surface: `gather_into` (the `{..bundle}` spread's
/// target) and `apply_to` (the `{..bundle}` spread onto a `<g>`, one
/// `prop::<marker>` call per `Some` field — the field's name IS the marker,
/// resolved in the bundle author's scope).
fn helpers(name: &syn::Ident, vis: &syn::Visibility, fields: &[BundleField]) -> TokenStream2 {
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
        let (f, optional) = (&f.name, f.optional);
        if optional {
            quote! {
                if let ::std::option::Option::Some(value) = self.#f {
                    builder = builder.prop::<#f>(value);
                }
            }
        } else {
            quote! { builder = builder.prop::<#f>(self.#f); }
        }
    });
    let doc_gather = format!("Copies every `Some` field of this `{name}` into `target` — what a `{{..bundle}}` spread onto a component tag expands to (T6.2).");
    let doc_new = format!("A `{name}` with every field `None`.");
    let defaults = fields.iter().map(|f| {
        let f = &f.name;
        quote! { #f: ::core::default::Default::default() }
    });
    let doc_apply = format!("Applies every `Some` field of this `{name}` onto a group builder, in field order — what a `{{..bundle}}` spread onto a `<g>` expands to. Each field's name is its marker type.");
    let body_items = quote! {
        #[doc = #doc_gather]
        #vis fn gather_into(&self, target: &mut #name) {
            #(#gathers)*
        }

        #[doc = #doc_apply]
        #vis fn apply_to(
            self,
            mut builder: ::riode_elements::group::GroupElement,
        ) -> ::riode_elements::group::GroupElement {
            #(#applies)*
            builder
        }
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

fn strip_outer_option(ty: &syn::Type) -> Option<syn::Type> {
    let syn::Type::Path(p) = ty else {
        return None;
    };
    let seg = p.path.segments.last()?;
    if seg.ident != "Option" {
        return None;
    }
    if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
        if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
            return Some(inner.clone());
        }
    }
    None
}

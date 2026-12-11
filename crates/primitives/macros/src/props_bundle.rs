// Responsibility: `#[props]` — a bundle struct owns its attribute surface (T6.1).

use super::bundle_apply::helpers;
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

pub(crate) struct BundleField {
    pub(crate) name: syn::Ident,
    /// The `Option<…>` inner type, or the type itself when not optional.
    pub(crate) inner: syn::Type,
    pub(crate) optional: bool,
    /// The `#[prop(grammar = …)]` path: a single ident names a framework grammar
    /// module (`paint`, `shadow`, …); a multi-segment path is a custom
    /// grammar macro, addressed as written.
    pub(crate) grammar: Option<syn::Path>,
    /// The `#[prop(set)]` route: apply through the element builder's own setter
    /// of the field's name (T6.8), instead of the marker `prop::<Field>`.
    pub(crate) set: bool,
}

#[allow(clippy::too_many_lines)]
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
        let mut set = false;
        for attr in &field.attrs {
            if attr.path().is_ident("set") || attr.path().is_ident("grammar") {
                let spelling = match attr.path().is_ident("set") {
                    true => "#[prop(set)]",
                    false => "#[prop(grammar = …)]",
                };
                return Err(syn::Error::new_spanned(
                    attr,
                    format!(
                        "`#[{}]` is retired — a bundle field says what it is in one attribute: \
                         write `{spelling}`",
                        if attr.path().is_ident("set") { "set" } else { "grammar(…)" }
                    ),
                ));
            }
            if !attr.path().is_ident("prop") {
                continue;
            }
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("set") {
                    set = true;
                    return Ok(());
                }
                if meta.path.is_ident("grammar") {
                    if grammar.is_some() {
                        return Err(meta.error("`grammar` may be written once per field"));
                    }
                    grammar = Some(meta.value()?.parse()?);
                    return Ok(());
                }
                Err(meta.error("unsupported `#[prop(...)]` option on a field; expected `set` or `grammar`"))
            })?;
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
            set,
        });
    }
    if fields.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "#[props] bundles carry at least one field",
        ));
    }

    let namespace = record_namespace(&input)?;
    let dispatch = dispatch_macro(name, &fields, namespace.as_deref())?;
    let helpers = helpers(name, vis, &fields, namespace.as_deref());

    // The helpers are plain code: their paths resolve in THIS crate, so the
    // rewriter maps them (`::riode_primitives` → `crate` here, the facade's
    // hidden re-export downstream). The dispatch macro's BODY is deliberately
    // left untouched — it resolves at its use sites.
    let plain = riode_macro_support::runtime_paths::rewrite(quote! { #helpers });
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
fn dispatch_macro(
    name: &syn::Ident,
    fields: &[BundleField],
    namespace: Option<&str>,
) -> syn::Result<TokenStream2> {
    let macro_name = format_ident!("{}_attrs", name);
    let doc = format!(
        "The attribute surface of [`{name}`] (T6.1): `key = value` arms \
         gather into one `FnOnce(&mut {name})`. A string literal parses \
         through the field's declared grammar; the syntax base comes from \
         the caller (`syntax = <path>`)."
    );
    // The namespace doors come first: they delegate to the member arms below, so a member is one
    // word in one place whether the call site wrote `on:click` or the component resolved it.
    let mut arms = Vec::new();
    arms.push(super::bundle_namespace::arms(name, namespace)?);
    for field in fields {
        let f = &field.name;
        // No trailing semicolon: this body is a closure that *is* the arm's value
        // (`|__b| __b.field = …`), so a `;` would end the closure and leave the arm with `()`.
        let store = |value: &TokenStream2| -> TokenStream2 {
            if field.optional {
                quote! { __b.#f = ::std::option::Option::Some(#value) }
            } else {
                quote! { __b.#f = #value }
            }
        };
        // A `#[prop(set)]` field stores through `IntoProp` — the conversion the
        // element's own setter would run (`w = 280` becomes `Prop::Static`),
        // so the bundle field's `Prop<…>` type is written in one form.
        let store_set = |value: &TokenStream2| -> TokenStream2 {
            if field.set {
                store(&quote! { $core::reactive::prop::IntoProp::into_prop(#value) })
            } else {
                store(value)
            }
        };
        if let Some(grammar) = &field.grammar {
            if grammar.segments.len() == 1 {
                // A framework grammar: resolved through the caller's syntax base.
                let stored = store(&quote! { $syntax::#grammar::__prop!($v) });
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path, core = $core:ident) => { |__b| #stored };
                });
            } else {
                // A custom grammar macro: addressed as written, so it
                // resolves in the crate the bundle's author deps.
                let stored = store(&quote! { #grammar!($v) });
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path, core = $core:ident) => { |__b| #stored };
                });
            }
        }
        let expr = typed_expr(&field.inner, field.set);
        let stored = store_set(&expr);
        arms.push(quote! {
            (#f = $v:expr, syntax = $syntax:path, core = $core:ident) => { |__b| #stored };
        });
    }
    let name_str = name.to_string();
    arms.push(quote! {
        ($key:ident = $v:tt, syntax = $syntax:path, core = $core:ident) => {
            ::core::panic!(::core::concat!(
                "attribute `", ::core::stringify!($key),
                "` takes no string form on ", #name_str,
                " — declare it with #[prop(grammar = …)] or pass a typed value"
            ))
        };
    });
    Ok(quote! {
        #[doc = #doc]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! #macro_name {
            #(#arms)*
        }
        #[doc = "Scoped beside the bundle (module path), so one `use` reaches it across modules."]
        #[allow(unused_imports)]
        pub use #macro_name;
    })
}

/// The namespace a record declares: `#[props(default_ns = "on")]`.
///
/// The declaration is a *default*, not a switch: it says which namespace this record's members
/// belong to, and it stays inert until an `#[prop(expand)]` argument of this type exists. A component
/// serves the record under that namespace, or under another name with `#[prop(expand, ns = "…")]` —
/// one type, two names, one member list.
fn record_namespace(input: &DeriveInput) -> syn::Result<Option<String>> {
    let mut namespace = None;
    for attr in &input.attrs {
        if !attr.path().is_ident("props") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("default_ns") {
                return Err(meta.error(
                    "unsupported `#[props(...)]` option; expected `default_ns = \"…\"`",
                ));
            }
            let value: syn::LitStr = meta.value()?.parse()?;
            super::bundle_namespace::namespace_ident(&value.value())?;
            namespace = Some(value.value());
            Ok(())
        })?;
    }
    Ok(namespace)
}

/// The stored-value expression for an expression-form arm: a `#[prop(set)]`
/// field converts through `IntoProp` (the setter conversion, so a plain
/// `w = 280` lands as `Prop::Static`); numbers resolve through a cast
/// (the body names no workspace path: a dispatch macro's body resolves at
/// its use site); everything else converts with `Into` — the same split
/// the generated component setters make.
fn typed_expr(inner: &syn::Type, set: bool) -> TokenStream2 {
    if let Some((kind, _)) = handler_member(inner) {
        // A stored handler is written as the closure a view would write: the record's member is an
        // event a component owns, and the constructor is where the closure's return type becomes a
        // propagation decision.
        let ctor = handler_ctor(&kind);
        return quote! { $core::input::#ctor($v) };
    }
    if set && prop_argument(inner).is_some() {
        return quote! { $core::reactive::prop::IntoProp::into_prop($v) };
    }
    if is_number_type(inner) {
        quote! { ($v) as #inner }
    } else {
        quote! { ::core::convert::Into::<#inner>::into($v) }
    }
}

/// Which of the two stored-handler types a member declares.
///
/// `Handler<T>` is one handler that may be empty; `Callback<T>` is the same nothing, stored where a
/// closure is wanted — a record's member the caller may not have declared at all, which still has to
/// be forwarded to an `on:` slot. The distinction reaches exactly two expressions: the constructor
/// and the optionality, never the setter's shape.
pub(crate) enum HandlerKind {
    Handler,
    Callback,
}

/// The kind of handler a member stores, and the event it reads.
///
/// A namespace record names its members with the type the node stores them in
/// (`Handler<ClickInfo>`), so the derive knows that an attribute value written there is the closure
/// a view would write, and wraps it instead of demanding a value the caller had to build.
pub(crate) fn handler_member(inner: &syn::Type) -> Option<(HandlerKind, syn::Type)> {
    let syn::Type::Path(p) = inner else {
        return None;
    };
    let seg = p.path.segments.last()?;
    let kind = match seg.ident.to_string().as_str() {
        "Handler" => HandlerKind::Handler,
        "Callback" => HandlerKind::Callback,
        _ => return None,
    };
    if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
        if let Some(syn::GenericArgument::Type(arg)) = args.args.first() {
            return Some((kind, arg.clone()));
        }
    }
    None
}

/// The constructor that stores a member's closure: `Handler::new`, or `Callback::new`.
///
/// A path rather than an ident, because the two namespaces are two types — the record says which one
/// it stores, and the closure it stores is the same closure either way.
pub(crate) fn handler_ctor(kind: &HandlerKind) -> TokenStream2 {
    match kind {
        HandlerKind::Handler => quote! { Handler::new },
        HandlerKind::Callback => quote! { Callback::new },
    }
}

/// The `Prop<…>` argument of a `Prop`-typed inner, when the field is one —
/// a `#[prop(set)]` field's stored form, whose setter bound is `IntoProp<Arg>`.
pub(crate) fn prop_argument(inner: &syn::Type) -> Option<syn::Type> {
    let syn::Type::Path(p) = inner else {
        return None;
    };
    let seg = p.path.segments.last()?;
    if seg.ident != "Prop" {
        return None;
    }
    if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
        if let Some(syn::GenericArgument::Type(arg)) = args.args.first() {
            return Some(arg.clone());
        }
    }
    None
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

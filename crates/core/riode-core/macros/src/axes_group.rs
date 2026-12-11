// Responsibility: The `#[axes]` attribute — one declaration generating a component's axis interface type and its specs.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields};

/// The spec a group field names.
///
/// A native name is the engine's own constant, so the router, the focus controller and a tool agree
/// on what the name means. Any other name is the app's: it is momentary, because nothing in the
/// engine writes it — the component's own body publishes it (`expose!`) or the call site overrides
/// it. The vocabulary being open is the point: `open`, `empty`, `dragging` are the names an app's
/// components have, and a closed list would stop the feature at the engine's five.
fn spec_for(name: &str, runtime: &TokenStream2) -> TokenStream2 {
    native_spec(name, runtime).unwrap_or_else(|| {
        quote! {
            #runtime::dsl::AxisSpec {
                name: #name,
                kind: #runtime::dsl::AxisKind::Momentary,
                default: None,
            }
        }
    })
}

/// The engine-owned spec for `name`, when the name is one the engine writes.
fn native_spec(name: &str, runtime: &TokenStream2) -> Option<TokenStream2> {
    Some(match name {
        "hovered" => quote! { #runtime::dsl::axis::HOVERED },
        "pressed" => quote! { #runtime::dsl::axis::PRESSED },
        "focused" => quote! { #runtime::dsl::axis::FOCUSED },
        "disabled" => quote! { #runtime::dsl::axis::DISABLED },
        "selected" => quote! { #runtime::dsl::axis::SELECTED },
        _ => return None,
    })
}

/// The `#[axe(default = …)]` an axis field states, if it states one.
///
/// A default is a statement about the axis, not an event on it: it is what the axis reads before
/// anything publishes one, so a declaration can answer honestly in every path instead of leaving
/// `get()` to fail and pushing a `get_or` into every read site.
///
/// A **value, not a closure**: the expression is compiled into a `fn` stored in the spec's `const`, so
/// it may not capture anything and it is evaluated each time a group's handle is built. `false` and an
/// `Option::None` cost nothing; anything that owns an allocation is one per declaration, per group.
/// The error a capture produces is a `const`-context error naming the generated function, which is why
/// the sentence lives here rather than only in the page.
fn declared_default(field: &syn::Field) -> syn::Result<Option<syn::Expr>> {
    let Some(attr) = field.attrs.iter().find(|attr| attr.path().is_ident("axe")) else {
        return Ok(None);
    };
    let mut default: Option<syn::Expr> = None;
    attr.parse_nested_meta(|meta| {
        if !meta.path.is_ident("default") {
            return Err(meta.error(
                "`#[axe(default = …)]` is the only field argument: the value an axis reads before \
                 anything publishes it",
            ));
        }
        if default.is_some() {
            return Err(meta.error("an axis states one default"));
        }
        default = Some(meta.value()?.parse()?);
        Ok(())
    })?;
    Ok(default)
}

/// The spec of a field that declares its own value.
///
/// The default is built through a typed binding, so a default that does not fit the field's type
/// is a compile error at the declaration rather than a downcast that silently returns `None` at
/// every read.
fn defaulted_spec(
    name: &str,
    ty: &syn::Type,
    expr: &syn::Expr,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let make = format_ident!("__riode_axis_default_{}", name.replace('-', "_"));
    let kind = match native_spec(name, runtime) {
        Some(spec) => quote! { #spec.kind },
        None => quote! { #runtime::dsl::AxisKind::Momentary },
    };
    let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
    // The sentence a capture fails with names the author's axis, not only the generated function:
    // `#[axe(default = …)]` is a value, and a value cannot reach into the body it is declared in.
    let hint = syn::LitStr::new(
        &format!(
            "`@{}`: a default is a value, not a closure — it is built per group and cannot capture \
             anything from the body. Publish the live value instead (`expose!({} = …)`)",
            name,
            name.replace('-', "_")
        ),
        proc_macro2::Span::call_site(),
    );
    quote! {
        {
            #[doc = #hint]
            fn #make() -> #runtime::dsl::axis::AxisValue {
                let value: #ty = #expr;
                ::std::rc::Rc::new(value)
            }
            #runtime::dsl::AxisSpec {
                name: #name_lit,
                kind: #kind,
                default: Some(#make),
            }
        }
    }
}

/// `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }` — the interface a component
/// publishes, and the value its body splats onto the box that owns the state.
///
/// The fields are vocabulary, not storage: each names one axis, and the order is declaration order
/// only — a name is a name, so no field owns a position. The type carries the handle, so the group,
/// the box, the body and a tool all see one store.
pub(crate) fn expand_axes_group(input: DeriveInput, runtime: &TokenStream2) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`#[axes]` applies to a struct — its fields name the axes the component publishes",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`#[axes]` needs named fields: each field is one axis the component publishes",
        ));
    };
    let mut specs = Vec::new();
    let mut accessors = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for field in &fields.named {
        let Some(ident) = field.ident.as_ref() else {
            continue;
        };
        let key = ident.to_string();
        let ty = &field.ty;
        if seen.contains(&key) {
            return Err(syn::Error::new_spanned(ident, format!("axis `{key}` is declared twice")));
        }
        seen.push(key.clone());
        let name = riode_grammar::spelling::kebab(&ident.to_string());
        specs.push(match declared_default(field)? {
            Some(expr) => defaulted_spec(&name, ty, &expr, runtime),
            None => spec_for(&name, runtime),
        });
        // One typed reader per declared name, so a body asks for the axis it declared rather than
        // spelling the name twice: `axes.progress().get()`, typed by the field's own type.
        let name_lit = syn::LitStr::new(&name, ident.span());
        let ty_doc = format!("The `@{name}` axis of this instance, as [`Axis`] over `{}`.", quote! { #ty });
        accessors.push(quote! {
            #[doc = #ty_doc]
            pub fn #ident(&self) -> #runtime::dsl::axis::Axis<#ty> {
                self.handle.axis::<#ty>(#name_lit)
            }
        });
    }
    if specs.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`#[axes]` with no fields publishes nothing; drop the annotation or name an axis",
        ));
    }
    let attrs = &input.attrs;
    let vis = &input.vis;
    let doc = format!(
        "The axes `{name}` publishes: splat them onto the box that owns the state (`@=axes`)."
    );
    Ok(quote! {
        #(#attrs)*
        #[doc = #doc]
        #[derive(Clone)]
        #vis struct #name {
            handle: #runtime::dsl::axis::Axes,
        }

        impl #name {
            /// The axis names this group publishes, in declaration order.
            pub const AXES: &'static [#runtime::dsl::AxisSpec] = &[ #(#specs),* ];

            #(#accessors)*
        }

        impl #runtime::dsl::HasAxes for #name {
            const AXES: &'static [#runtime::dsl::AxisSpec] = Self::AXES;
        }

        impl ::core::default::Default for #name {
            fn default() -> Self {
                // The group's own declaration is its handle's vocabulary: an empty handle would
                // name nothing, so nothing could ever write it.
                Self {
                    handle: #runtime::dsl::axis::Axes::declaring(Self::AXES),
                }
            }
        }

        impl #runtime::dsl::axis::AxesGroup for #name {
            fn handle(&self) -> #runtime::dsl::axis::Axes {
                self.handle.clone()
            }

            fn with(handle: #runtime::dsl::axis::Axes) -> Self {
                Self { handle }
            }
        }
    })
}

// Responsibility: The `#[axes]` attribute — one declaration generating a component's axis interface type and its specs.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Data, DeriveInput, Fields};

/// The spec a group field names.
///
/// A native name is the engine's own constant, so the router, the focus controller and a tool agree
/// on what the name means. Any other name is the app's: it is momentary, because nothing in the
/// engine writes it — the component's own body publishes it (`expose!`) or the call site overrides
/// it. The vocabulary being open is the point: `open`, `empty`, `dragging` are the names an app's
/// components have, and a closed list would stop the feature at the engine's five.
fn spec_for(name: &str, runtime: &TokenStream2) -> TokenStream2 {
    match name {
        "hovered" => quote! { #runtime::dsl::axis::HOVERED },
        "pressed" => quote! { #runtime::dsl::axis::PRESSED },
        "focused" => quote! { #runtime::dsl::axis::FOCUSED },
        "disabled" => quote! { #runtime::dsl::axis::DISABLED },
        "selected" => quote! { #runtime::dsl::axis::SELECTED },
        other => quote! {
            #runtime::dsl::AxisSpec {
                name: #other,
                kind: #runtime::dsl::AxisKind::Momentary,
            }
        },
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
        let name = ident.to_string().replace('_', "-");
        specs.push(spec_for(&name, runtime));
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

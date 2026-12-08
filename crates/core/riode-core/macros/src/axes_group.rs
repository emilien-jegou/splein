// Responsibility: The `#[axes]` attribute — one declaration generating a component's axis interface type and its specs.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Data, DeriveInput, Fields};

/// The engine vocabulary a group field may name.
///
/// The closed list is a fact about the mask today, not about the design: a native axis is one of
/// the five states the input router and the focus controller write, and a group that named a sixth
/// would index a bit nothing writes (`roadmap/axes.md`, the typed/open vocabulary item). A field is
/// therefore `bool` and one of these names, and anything else is refused with the reason.
fn spec_for(name: &str, span: proc_macro2::Span, runtime: &TokenStream2) -> syn::Result<TokenStream2> {
    Ok(match name {
        "hovered" => quote! { #runtime::dsl::axis::HOVERED },
        "pressed" => quote! { #runtime::dsl::axis::PRESSED },
        "focused" => quote! { #runtime::dsl::axis::FOCUSED },
        "disabled" => quote! { #runtime::dsl::axis::DISABLED },
        "selected" => quote! { #runtime::dsl::axis::SELECTED },
        other => {
            return Err(syn::Error::new(
                span,
                format!(
                    "`{other}` is not an axis this tree can write yet: a native axis is one of \
                     hovered, pressed, focused, disabled, selected, and an app-defined one is \
                     `roadmap/axes.md`'s typed vocabulary"
                ),
            ))
        }
    })
}

/// `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }` — the interface a component
/// publishes, and the value its body splats onto the box that owns the state.
///
/// The fields are vocabulary, not storage: each names one axis and the order is the bit order (the
/// same order `<g>` uses, so a `@=axes` splat and a plain `if @hovered` read one bit). The type
/// carries the handle, so the group, the box, the body and a tool all see one mask.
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
    let mut seen: Vec<String> = Vec::new();
    for field in &fields.named {
        let Some(ident) = field.ident.as_ref() else {
            continue;
        };
        let key = ident.to_string();
        let ty = &field.ty;
        if !matches!(ty, syn::Type::Path(p) if p.path.is_ident("bool")) {
            return Err(syn::Error::new_spanned(
                ty,
                "an axis is a `bool` today: a typed axis is `roadmap/axes.md`'s typed vocabulary, \
                 and this tree cannot write one yet",
            ));
        }
        if seen.contains(&key) {
            return Err(syn::Error::new_spanned(ident, format!("axis `{key}` is declared twice")));
        }
        seen.push(key.clone());
        let name = ident.to_string().replace('_', "-");
        specs.push(spec_for(&name, ident.span(), runtime)?);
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
            /// The axis names this group publishes, in bit order.
            pub const AXES: &'static [#runtime::dsl::AxisSpec] = &[ #(#specs),* ];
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

// Responsibility: The `axes(...)` annotation — one declaration generating the component's AXES export and HasAxes impl.

use quote::quote;
#[allow(unused_imports)]
use proc_macro2::TokenStream as TokenStream2;
use syn::Ident;

/// T5.8: the axis declaration — `#[component(axes(hovered, pressed))]`
/// generates the `AXES` export and the `HasAxes` impl from one declaration,
/// with the engine axis vocabulary as the only legal names. Declaration
/// order is the bit order; a duplicated name is a compile error.
pub(crate) fn axes_tokens(
    name: &Ident,
    axes: &[Ident],
    runtime: &TokenStream2,
) -> TokenStream2 {
    if axes.is_empty() {
        return quote! {};
    }
    let mut seen: Vec<String> = Vec::new();
    let specs: Vec<proc_macro2::TokenStream> = axes
        .iter()
        .map(|axis| {
            let spec = match axis.to_string().as_str() {
                "hovered" => quote! { #runtime::dsl::axis::HOVERED },
                "pressed" => quote! { #runtime::dsl::axis::PRESSED },
                "focused" => quote! { #runtime::dsl::axis::FOCUSED },
                "disabled" => quote! { #runtime::dsl::axis::DISABLED },
                "selected" => quote! { #runtime::dsl::axis::SELECTED },
                other => {
                    return syn::Error::new_spanned(
                        axis,
                        format!(
                            "unknown axis `{other}`; the engine vocabulary is hovered, pressed, focused, disabled, selected"
                        ),
                    )
                    .to_compile_error()
                }
            };
            let key = axis.to_string();
            if seen.contains(&key) {
                return syn::Error::new_spanned(axis, format!("axis `{}` is declared twice", axis))
                    .to_compile_error();
            }
            seen.push(key);
            spec
        })
        .collect();
    quote! {
        #[doc = "The axis states this component's tag offers — `if @name` may test these."]
        impl #name {
            pub const AXES: &'static [#runtime::dsl::AxisSpec] = &[ #(#specs),* ];
        }

        impl #runtime::dsl::HasAxes for #name {
            const AXES: &'static [#runtime::dsl::AxisSpec] = Self::AXES;
        }
    }
}


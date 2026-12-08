// Responsibility: The component's axis interface — the group's spec list re-exported as the tag's `AXES` and `HasAxes`.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Ident, Type};

/// The component's axis interface, re-exported from its declared group.
///
/// `view!` asserts against `<Tag as HasAxes>::AXES` when a call site names an axis, and a tool reads
/// `Tag::AXES` to enumerate what the tag publishes. Both are the group's list — one declaration, so
/// the tag and the group cannot disagree about which names exist or what their bit order is.
pub(crate) fn axes_tokens(
    name: &Ident,
    group: Option<(&Ident, &Type)>,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let Some((_, ty)) = group else {
        return quote! {};
    };
    quote! {
        impl #name {
            /// The axis states this component publishes — `if @name` may test these.
            pub const AXES: &'static [#runtime::dsl::AxisSpec] = <#ty as #runtime::dsl::HasAxes>::AXES;
        }

        impl #runtime::dsl::HasAxes for #name {
            const AXES: &'static [#runtime::dsl::AxisSpec] = <#ty as #runtime::dsl::HasAxes>::AXES;
        }

        // The tag can name the type that answers `@name`: a call site lowers `@open` to the
        // group's own accessor, so the compiler sees `Axis<bool>` from the declaration instead of
        // a name looked up in a table.
        impl #runtime::dsl::AxesAccess for #name {
            type Group = #ty;
        }
    }
}

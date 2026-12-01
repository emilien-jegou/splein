// Responsibility: Resolves the core runtime path used by generated component code.

use proc_macro_crate::{crate_name, FoundCrate};
use proc_macro2::TokenStream;
use quote::quote;

pub(crate) fn resolve() -> TokenStream {
    for package in ["riode", "riode-core"] {
        if let Ok(found) = crate_name(package) {
            return match found {
                FoundCrate::Itself => quote!(crate),
                FoundCrate::Name(name) => {
                    let name = syn::Ident::new(&name, proc_macro2::Span::call_site());
                    quote!(::#name)
                }
            };
        }
    }
    quote!(::riode)
}

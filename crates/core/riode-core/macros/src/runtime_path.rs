// Responsibility: Resolves the core runtime path used by generated component code.

use proc_macro_crate::{crate_name, FoundCrate};
use proc_macro2::TokenStream;
use quote::quote;

/// The runtime path generated code names, or why there is none.
///
/// The old fallback was `quote!(::riode)`: with neither `riode` nor `riode-core` a
/// dependency, every expansion emitted paths into a crate that does not exist, and
/// the developer got "unresolved import `riode`" repeated once per generated path,
/// pointing at `#[component]` with no hint about *why* (`roadmap/audit.md` M2).
/// A macro that cannot do its job says so, at the item it was asked to expand.
pub(crate) fn resolve() -> syn::Result<TokenStream> {
    // `riode-devkit` is the package behind a hot-reload app's `riode` dependency
    // (`riode = { package = "riode-devkit", … }` — the shared runtime image the dev loop links), so
    // the dependency key is what generated code wants and the package name is what resolves it.
    for package in ["riode", "riode-core", "riode-devkit"] {
        if let Ok(found) = crate_name(package) {
            return Ok(match found {
                FoundCrate::Itself => quote!(crate),
                FoundCrate::Name(name) => {
                    let name = syn::Ident::new(&name, proc_macro2::Span::call_site());
                    quote!(::#name)
                }
            });
        }
    }
    Err(syn::Error::new(
        proc_macro2::Span::call_site(),
        "#[component] generates paths into the framework, and neither `riode`, `riode-core` nor \
         `riode-devkit` is a dependency of this crate — add `riode` (the app crate) or \
         `riode-core` to its Cargo.toml",
    ))
}

// Responsibility: Rewrites generated crate paths for renamed facade and domain dependencies.

use proc_macro2::{Group, TokenStream, TokenTree};
use proc_macro_crate::{crate_name, FoundCrate};
use quote::quote;

#[derive(Clone)]
struct RuntimePaths {
    facade: TokenStream,
    elements: TokenStream,
    primitives: TokenStream,
}

impl RuntimePaths {
    fn resolve() -> Self {
        Self::from_packages(
            resolve_package("riode"),
            resolve_package("riode-core"),
            resolve_package("riode-elements"),
            resolve_package("riode-primitives"),
        )
    }

    fn from_packages(
        resolved_facade: Option<TokenStream>,
        resolved_core: Option<TokenStream>,
        resolved_elements: Option<TokenStream>,
        resolved_primitives: Option<TokenStream>,
    ) -> Self {
        // The facade may reach us under a dependency whose package name is not
        // `riode` (e.g. `riode-shared` renamed to `riode`); proc-macro-crate
        // cannot see that, so the unresolved fallback is still a valid facade
        // path and the hidden re-exports compose off it either way.
        let runtime = resolved_facade
            .clone()
            .or(resolved_core)
            .unwrap_or_else(|| quote!(::riode));
        // `riode-elements` and `riode-primitives` are one crate now (`roadmap/crate.md`, C1): a
        // caller links one of the two names — the product, or the shim that re-exports it — and
        // generated code that spells either path has to land on the crate the caller actually has.
        // So each falls back to the other before it falls back to the facade's hidden door.
        let elements = resolved_elements
            .clone()
            .or_else(|| resolved_primitives.clone())
            .unwrap_or_else(|| quote!(#runtime::__elements));
        let primitives = resolved_primitives
            .or(resolved_elements)
            .unwrap_or_else(|| quote!(#runtime::__primitives));
        Self {
            facade: runtime,
            elements,
            primitives,
        }
    }

    fn replacement(&self, name: &str) -> Option<&TokenStream> {
        match name {
            "riode" => Some(&self.facade),
            "riode_elements" => Some(&self.elements),
            "riode_primitives" => Some(&self.primitives),
            _ => None,
        }
    }
}

fn resolve_package(package: &str) -> Option<TokenStream> {
    let found = crate_name(package).ok()?;
    Some(match found {
        FoundCrate::Itself => quote!(crate),
        FoundCrate::Name(name) => {
            let ident = syn::parse_str::<syn::Ident>(&name).ok()?;
            quote!(::#ident)
        }
    })
}

pub fn rewrite(tokens: TokenStream) -> TokenStream {
    rewrite_stream(tokens, &RuntimePaths::resolve())
}

/// The resolved path to the elements crate: its own name where it is a
/// dependency, the facade's hidden `__elements` re-export where only the
/// facade is in scope, or the bare `::riode_elements` fallback.
/// The resolved path to the runtime crate (the facade where one is in
/// scope): what generated code may address `dsl`, `reactive` and the
/// grammar namespace through.
pub fn facade_path() -> TokenStream {
    RuntimePaths::resolve().facade
}

/// The same root as [`facade_path`], as the single identifier a dispatch macro appends to.
///
/// A `macro_rules` body cannot put `::` after a `:path` fragment — the fragment is opaque — so the
/// generated arms capture the root as an `:ident` and write `$core::input::Handler`. `crate` is an
/// identifier for this purpose, and a `::riode` root loses its leading separator, which is what a
/// path needs and an ident cannot carry.
pub fn facade_ident() -> TokenStream {
    let path = RuntimePaths::resolve().facade;
    let leading = matches!(path.clone().into_iter().next(), Some(TokenTree::Punct(_)));
    let mut tokens: Vec<TokenTree> = path.into_iter().collect();
    if leading {
        tokens.drain(..2);
    }
    tokens.into_iter().collect()
}

pub fn elements_path() -> TokenStream {
    RuntimePaths::resolve().elements
}

fn rewrite_stream(tokens: TokenStream, paths: &RuntimePaths) -> TokenStream {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut rewritten = TokenStream::new();
    let mut index = 0;
    while index < trees.len() {
        if let Some((replacement, consumed)) = path_replacement(&trees, index, paths) {
            rewritten.extend(replacement.clone());
            index += consumed;
            continue;
        }

        match &trees[index] {
            TokenTree::Group(group) => {
                let mut nested = Group::new(
                    group.delimiter(),
                    rewrite_stream(group.stream(), paths),
                );
                nested.set_span(group.span());
                rewritten.extend([TokenTree::Group(nested)]);
            }
            token => rewritten.extend([token.clone()]),
        }
        index += 1;
    }
    rewritten
}

fn path_replacement<'a>(
    trees: &[TokenTree],
    index: usize,
    paths: &'a RuntimePaths,
) -> Option<(&'a TokenStream, usize)> {
    let [TokenTree::Punct(first), TokenTree::Punct(second), TokenTree::Ident(name), ..] =
        trees.get(index..)?
    else {
        return None;
    };
    if first.as_char() == ':' && second.as_char() == ':' {
        paths.replacement(&name.to_string()).map(|path| (path, 3))
    } else {
        None
    }
}

#[cfg(test)]
#[path = "runtime_paths_tests.rs"]
mod tests;

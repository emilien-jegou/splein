// Responsibility: The Hugeicons shorthand — a name resolved to its SVG file at expansion time.

//! `icon!("minus-sign")` is the whole compile-time story: the name is looked up against the icon
//! directory the crate ships, the file is read, and the expansion is the document itself.
//!
//! # Why a directory scan and not a table
//!
//! A generated `match` over 4 497 names would be a table to regenerate, a file to split under the
//! line budget, and a second source of truth beside the assets. Listing the directory costs one
//! `read_dir` per expansion, and it makes the assets the only source: add a file, the name exists.
//!
//! # What the caller gets
//!
//! A `&'static str` holding the document, byte for byte as Hugeicons ships it, with **one** change:
//! the set's own ink (`stroke="#141B34"` / `fill="#141B34"`) becomes `currentColor`. That is not an
//! edit of the vendor's art — it is the value the vendor's own component data states for the same
//! icon (`@hugeicons/core-free-icons` gives `stroke: "currentColor"`), and it is what lets the
//! element's `tint` reach a mark. Every coordinate, command and other attribute is untouched.
//!
//! A name that does not exist is a **compile error at the literal**, listing the nearest names in the
//! set, so a typo is a suggestion rather than a blank box.
//!
//! # Refreshing the set
//!
//! The markup is baked into the expansion, so the files have to be inputs of the build: `build.rs`
//! declares the directory, and a replaced icon recompiles this crate and every caller that named it.
//! (`proc_macro::tracked::path` states the same thing per file, which cargo does not honour yet.)

#![feature(proc_macro_tracked_path)]

use std::path::PathBuf;

use proc_macro::TokenStream;
use quote::quote;

mod catalog;
mod lookup;

#[cfg(test)]
#[path = "lookup_tests.rs"]
mod lookup_tests;

#[cfg(test)]
#[path = "readme_tests.rs"]
mod readme_tests;

/// Where the icon set lives, baked when *this* crate is compiled — so it resolves inside a packaged
/// crate as well as in the workspace, and never depends on the caller's manifest directory.
const ICONS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons");

/// The icon named by the literal, as markup the `<svg>` element parses.
///
/// ```ignore
/// let mark: &'static str = riode_icons_hugeicons::icon!("minus-sign");
/// ```
#[proc_macro]
pub fn icon(tokens: TokenStream) -> TokenStream {
    match expand(tokens.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand(tokens: proc_macro2::TokenStream) -> syn::Result<proc_macro2::TokenStream> {
    let name: syn::LitStr = syn::parse2(tokens)?;
    let catalog = catalog::Catalog::load(ICONS);
    let stem = catalog.resolve(&name.value()).ok_or_else(|| {
        syn::Error::new(
            name.span(),
            catalog.refusal(&name.value()),
        )
    })?;
    let file = catalog.path(&stem);
    // The asset is an input to the compilation. This is the reading that states it per file, and cargo
    // does not honour it yet — `build.rs` declares the directory, and is the half that rebuilds the
    // caller today. Both are kept so the finer reading takes over the day it is honoured.
    proc_macro::tracked::path(&file);
    let source = read(&file, name.span())?;
    let markup = syn::LitStr::new(&current_ink(&source), name.span());
    Ok(quote! { #markup })
}

fn read(file: &PathBuf, span: proc_macro2::Span) -> syn::Result<String> {
    std::fs::read_to_string(file).map_err(|error| {
        syn::Error::new(
            span,
            format!("could not read the icon at {}: {error}", file.display()),
        )
    })
}

/// The document with the set's own ink written as `currentColor`.
///
/// One substitution, one spelling: the vendor states the colour as `#141B34` on `stroke` (and, for
/// filled marks, `fill`), and its component data states `currentColor` for the same icon. Anything
/// else in the file — including any other colour an individual mark states — is left alone.
fn current_ink(source: &str) -> String {
    const INK: &str = "#141B34";
    source
        .replace(&format!("=\"{INK}\""), "=\"currentColor\"")
        .replace(&format!("='{INK}'"), "='currentColor'")
        .replace(INK, "currentColor")
}

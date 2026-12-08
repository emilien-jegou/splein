// Responsibility: Exports the property-owned macro entry points — the literal grammars, the marker
// derive and the dispatch backend — and nothing that parses a view.

//! The half of the macro surface a *stage* needs. A paint primitive declares markers with
//! `#[derive(ViewProps)]` and lowers its own literals through `parse_prop!`; neither has anything to
//! do with RSX. Keeping them here is what stops `riode-primitives` from compiling a view parser, an
//! SVG rasterizer and an image decoder to build a shader pass.
//!
//! The other half — `view!`, `LeafElement`, the asset macros — stays in `riode-elements-macros`, which
//! depends on this crate. The split is one-way on purpose: a value grammar never asks what a tag is,
//! and the shared pieces (hole scanning, runtime paths, the attribute table) live in
//! `riode-macro-support` because a proc-macro crate cannot hand another one a function.

use proc_macro::TokenStream;
use syn::{parse_macro_input, DeriveInput};

mod grammar;
mod primitives {
    pub(crate) mod value_parser;
}
mod view_props;

/// Generic literal-grammar backend called by property-owned macros.
#[proc_macro]
pub fn parse_prop(tokens: TokenStream) -> TokenStream {
    match primitives::value_parser::expand(tokens.into()) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// The transition grammar at the call site: `transition!("spring:bouncy")`.
///
/// The literal is parsed by `riode-grammar` while compiling — the *same* parser the
/// `transition="…"` attribute lowers through — so a typo is a build error at whichever of the two the
/// author wrote, never a panic in the app. Expands to the typed constructor a caller would have
/// written: `Transition::snappy()`, `Transition::ease(0.3).out_cubic()`.
#[proc_macro]
pub fn transition(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::transition_macro(tokens.into()))
}

/// The filter grammar at the call site: `filter!("grayscale, saturate 0.5")`.
///
/// Expands to the `ColorMatrix` the `filter="…"` attribute expands to — one composed matrix per
/// member, left to right — so `filter={filter!("…")}` and the attribute are the same value.
#[proc_macro]
pub fn filter(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::filter_macro(tokens.into()))
}

/// The glyph-shadow grammar at the call site: `glyph_shadow!("0 2 4 #00000066")`.
///
/// The same string grammar `shadow=` takes, lowered to the run's `GlyphShadow`: one colour, layered
/// falloff. `glyph_shadow!("none")` is the identity.
#[proc_macro]
pub fn glyph_shadow(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::glyph_shadow_macro(tokens.into()))
}

/// The drag grammar at the call site: `drag!("x snap=0,110,220 elastic=0.15 momentum")`.
///
/// Expands to the `DragSpec` chain — one call per decision the literal made — so the spec stays a
/// plain value that can be stored, passed or defaulted.
#[proc_macro]
pub fn drag(tokens: TokenStream) -> TokenStream {
    grammar_entry(grammar::drag_macro(tokens.into()))
}

/// Derives the marker type and constructor contract for an element-owned prop.
#[proc_macro_derive(ViewProps, attributes(prop))]
pub fn view_props(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match view_props::expand(input) {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Runs one grammar macro's expansion: the shared runtime-path rewrite, then a parse error as a
/// compile error at the literal.
fn grammar_entry(result: syn::Result<proc_macro2::TokenStream>) -> TokenStream {
    match result {
        Ok(tokens) => riode_macro_support::runtime_paths::rewrite(tokens).into(),
        Err(error) => error.to_compile_error().into(),
    }
}

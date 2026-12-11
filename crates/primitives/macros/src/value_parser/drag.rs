// Responsibility: The `drag=` literal — read by the shared grammar crate while compiling, so the
// attribute and `drag!(…)` are one parser and one vocabulary.

use proc_macro2::TokenStream as TokenStream2;
use syn::parse::ParseStream;
use syn::{LitStr, Token};

use super::model::Grammar;

/// `drag { <prop> ; <value> }` — the drag grammar's declaration, same shape as
/// `transition=`'s: a prop name, then the literal the author wrote.
pub(super) fn parse_drag_decl(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(Grammar::Drag { prop, value })
}

/// `drag="x snap=0,110,220 elastic=0.15 momentum"` → the `DragSpec` chain the
/// same words build in Rust.
///
/// The vocabulary is `riode_primitives_grammar::drag`, the parser `drag!(…)` calls, so the
/// attribute cannot accept a word the macro rejects. Lowering to the spec's own
/// chain rather than to a `from_str` call is the difference between a typo being
/// a build error and a typo being a debug-build panic when the box is built.
///
/// A non-literal value never reaches this function — `drag={spec}` is not a
/// string, so it lowers through the setter, which is what keeps a spec assembled
/// from live data working.
pub(super) fn parse_drag(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let spec = riode_primitives_grammar::drag::parse(&raw).map_err(|error| {
        // A proc-macro span cannot point inside a string literal on stable
        // Rust, so the byte offset travels in the message instead.
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(crate::grammar::render_drag(spec))
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod tests;

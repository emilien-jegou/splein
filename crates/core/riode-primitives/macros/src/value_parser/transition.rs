// Responsibility: Parses the `transition=` literal value through the shared
// grammar crate, so the attribute and `transition!(…)` are one parser.

use proc_macro2::TokenStream as TokenStream2;
use syn::LitStr;

/// `transition="spring:bounce=0.4:duration=0.6"` → the `Transition`
/// expression core would build from the same words.
///
/// This is the property path that used to be the odd one out. It is registered
/// `BUILTIN`, so a string reached the setter and `Transition::from_str` — which
/// panics in a debug build. Parsing here instead moves the check to expansion,
/// where the vocabulary is known and the error can quote the input.
///
/// The parse is delegated to `riode_grammar::transition`, the same syn-free
/// crate `transition!` calls: one grammar, two entry points, and no chance of
/// the attribute accepting a word the macro rejects.
///
/// A non-literal value never reaches this function — `transition=t` is not a
/// string, so the engine lowers it through the setter, which is what keeps
/// `Props` bundles and conditional transitions working.
pub(super) fn parse_transition(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let spec = riode_grammar::transition::parse(&raw).map_err(|error| {
        // A proc-macro span cannot point inside a string literal on stable
        // Rust, so the byte offset travels in the message instead.
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(crate::grammar::render_transition(spec))
}

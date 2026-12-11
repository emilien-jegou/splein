// Responsibility: Turning a grammar literal's `{expr}` holes into a `format!` pattern and arguments.

//! A holed literal is two things at once: fixed text the grammar owns, and expressions the author
//! owns. The scan is `riode_macro_support::holes`' — the same scanner `view!`'s text interpolation uses, so `{{`
//! and `}}` mean the same thing in a prop as in a text node, and there is one brace grammar in this
//! crate rather than two. What is added here is the second half: each hole is parsed as a Rust
//! **expression** at expansion, so a typo in a hole is a build error at the attribute.

use super::imports::*;

/// The two halves of a holed literal: a `format!` pattern, and the expressions that fill it.
pub(super) struct Segments {
    /// The fixed text with braces escaped and one `{}` per hole, ready for the generated `format!`.
    pub(super) format: String,
    /// The hole expressions, in order, already parsed as Rust.
    pub(super) args: Vec<TokenStream2>,
}

/// Splits `raw` on its holes, or answers `None` when it has none.
///
/// `None` is the common case and it is what keeps every hole-free literal on the macro-time path:
/// the grammar parses it here, and nothing is formatted at run time.
pub(super) fn split(raw: &str, value: &LitStr) -> syn::Result<Option<Segments>> {
    let Some(found) = holes::holes(raw) else {
        return Ok(None);
    };
    let (pieces, _) = holes::pieces(raw);
    let format = holes::join_pieces(&pieces, &found);
    let mut args = Vec::new();
    for hole in &found {
        if hole.is_positional() {
            return Err(syn::Error::new(
                value.span(),
                "an empty hole has nothing to read — a grammar hole names an expression, `{blur}`",
            ));
        }
        if !hole.spec.is_empty() {
            return Err(syn::Error::new(
                value.span(),
                format!(
                    "`{{{}}}` carries a format spec, which a grammar value has no use for — the \
                     grammar formats nothing, it parses what the expression produced",
                    hole.name
                ),
            ));
        }
        let expr: syn::Expr = syn::parse_str(&hole.name).map_err(|error| {
            syn::Error::new(
                value.span(),
                format!("`{{{}}}` is not an expression: {error}", hole.name),
            )
        })?;
        // The expression is re-spanned onto the author's literal. `syn::parse_str` answers tokens
        // whose span is this proc macro's own call site, and this macro is reached through two
        // `macro_rules!` layers (`__prop!` then `parse_prop!`) — so a hole written as `{blur}` would
        // be a name the author's `blur` is not visible to. Re-spanning puts the expression in the
        // attribute's own context, which is where the names it reads live.
        args.push(respan(quote! { #expr }, value.span()));
    }
    Ok(Some(Segments { format, args }))
}

/// Moves every token onto `span`, recursively through groups.
fn respan(tokens: TokenStream2, span: Span) -> TokenStream2 {
    tokens
        .into_iter()
        .map(|token| match token {
            TokenTree::Group(group) => {
                let mut respanned = Group::new(group.delimiter(), respan(group.stream(), span));
                respanned.set_span(span);
                TokenTree::Group(respanned)
            }
            mut other => {
                other.set_span(span);
                other
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "holes_tests.rs"]
mod holes_tests;

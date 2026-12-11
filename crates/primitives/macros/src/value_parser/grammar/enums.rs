// Responsibility: Parses enum and flag-set literal grammar declarations.

use super::super::model::{FlagsSyntax, Grammar};
use syn::parse::ParseStream;
use syn::{Expr, LitStr, Token};

pub(super) fn parse_enum(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let help = content.parse()?;
    content.parse::<Token![,]>()?;
    let mut variants = Vec::new();
    while !content.peek(Token![;]) {
        let variant = content.parse()?;
        content.parse::<Token![=>]>()?;
        let output = content.parse()?;
        variants.push((variant, output));
        if content.peek(Token![;]) {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Enum {
        prop,
        help,
        value,
        variants,
    })
}

pub(super) fn parse_flags(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop = content.parse()?;
    content.parse::<Token![,]>()?;
    let help = content.parse()?;
    content.parse::<Token![,]>()?;
    let none = content.parse()?;
    content.parse::<Token![,]>()?;
    let mut flags: Vec<(LitStr, Expr)> = Vec::new();
    while content.peek(LitStr) {
        let flag = content.parse()?;
        content.parse::<Token![=>]>()?;
        let output = content.parse()?;
        flags.push((flag, output));
        if content.is_empty() {
            break;
        }
        content.parse::<Token![,]>()?;
    }
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Flags {
        syntax: FlagsSyntax {
            prop,
            help,
            none,
            flags,
        },
        value,
    })
}

/// The `place=` grammar: one token sets both axes, two tokens are
/// `<cross> <main>` — each token read through its own table, so the whole
/// value is checked at compile time.
pub(super) fn parse_place(content: ParseStream<'_>) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value = content.parse()?;
    Ok(Grammar::Place { prop, value })
}

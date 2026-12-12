// Responsibility: Lowers the `span=`/`at=` coordinate grammar — a parenthesised pair of counts — at
// macro time.

//! The one attribute shape whose value is not a string: a box's place in its parent's tracks is
//! written as a coordinate, and one axis of it may be `_`.
//!
//! ```text
//! span=(2, 1)     two columns, one row
//! at=(0, 1)       column zero, row one
//! at=(0, _)       column zero, row chosen by placement
//! ```
//!
//! `_` is why this cannot be an ordinary Rust expression: it is placement's word, not `Expr::Infer`,
//! so the pair has to be read here and rendered into `Option`s. Everything else keeps the usual
//! shape — a value the pair does not describe is passed through untouched, so `at={coordinate}` hands
//! the setter the expression the author wrote and the type error, if any, is Rust's.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Expr, Lit, LitStr};

/// One side of a coordinate: a stated track, or `_` for the axis placement chooses.
enum Side {
    Track(u16),
    Free,
}

/// `span=(2, 1)` — how many tracks the box covers, both axes stated.
///
/// A span covers at least one track on each axis: `span=(0, 2)` would take part in no division and
/// appear nowhere, which is a mistake rather than a layout.
pub(super) fn parse_span(prop: &LitStr, input: &TokenStream2) -> syn::Result<TokenStream2> {
    let Some(sides) = sides(prop, input)? else {
        return Ok(input.clone());
    };
    let (cols, rows) = match sides.as_slice() {
        [Side::Track(cols), Side::Track(rows)] => (*cols, *rows),
        [Side::Free, _] | [_, Side::Free] => {
            return Err(syn::Error::new(
                input.span(),
                format!(
                    "`{}` covers tracks, so both sides are counts — `{}=(2, 1)`. A free axis is a \
                     placement, not a span: write `at=(column, _)` to let placement choose one",
                    prop.value(),
                    prop.value()
                ),
            ));
        }
        _ => unreachable!("`sides` answers exactly two"),
    };
    if cols == 0 || rows == 0 {
        return Err(syn::Error::new(
            input.span(),
            format!(
                "`{}` covers at least one track on each axis — `{}=(2, 1)`, never a zero",
                prop.value(),
                prop.value()
            ),
        ));
    }
    Ok(quote! { ::riode::foundation::Span::new(#cols, #rows) })
}

/// `at=(0, 1)` — where the box starts, either axis `_`.
///
/// Both sides written is the ordinary cell; one side `_` pins the other and lets placement choose the
/// free one, which is how a table states "always the first column, next free row".
pub(super) fn parse_at(prop: &LitStr, input: &TokenStream2) -> syn::Result<TokenStream2> {
    let Some(sides) = sides(prop, input)? else {
        return Ok(input.clone());
    };
    let (col, row) = match sides.as_slice() {
        [col, row] => (option(col), option(row)),
        _ => unreachable!("`sides` answers exactly two"),
    };
    Ok(quote! { ::riode::foundation::At::new(#col, #row) })
}

/// One `Option` side, as the constructor the pair renders.
fn option(side: &Side) -> TokenStream2 {
    match side {
        Side::Track(index) => {
            let index = *index;
            quote! { ::core::option::Option::Some(#index) }
        }
        Side::Free => quote! { ::core::option::Option::None },
    }
}

/// The two sides of a written coordinate, or `None` when the value is not one — a pair this grammar
/// does not describe, which is handed to the setter as the expression it is.
fn sides(prop: &LitStr, input: &TokenStream2) -> syn::Result<Option<Vec<Side>>> {
    let Ok(expression) = syn::parse2::<Expr>(input.clone()) else {
        return Ok(None);
    };
    match expression {
        Expr::Tuple(tuple) if tuple.elems.len() == 2 => tuple
            .elems
            .iter()
            .map(|element| side(prop, element))
            .collect::<syn::Result<Vec<_>>>()
            .map(Some),
        // A parenthesis holding one value is still an attempt at a coordinate, and naming the arity
        // is more use than handing the setter a single-element tuple.
        Expr::Tuple(_) | Expr::Paren(_) => Err(syn::Error::new(
            input.span(),
            format!(
                "`{}` is a pair — two counts in parentheses, `{}=(1, 1)`",
                prop.value(),
                prop.value()
            ),
        )),
        _ => Ok(None),
    }
}

/// One side: a whole, non-negative count or `_`.
fn side(prop: &LitStr, element: &Expr) -> syn::Result<Side> {
    match element {
        Expr::Infer(_) => Ok(Side::Free),
        Expr::Lit(syn::ExprLit {
            lit: Lit::Int(int), ..
        }) => {
            let value = int.base10_parse::<i64>().map_err(|error| {
                syn::Error::new(int.span(), format!("`{}`: {error}", prop.value()))
            })?;
            u16::try_from(value).map(Side::Track).map_err(|_| {
                syn::Error::new(
                    int.span(),
                    format!(
                        "`{}`: a coordinate is a whole number of tracks — zero-based, and never \
                         negative or past {}",
                        prop.value(),
                        u16::MAX
                    ),
                )
            })
        }
        // A negative count is the mistake worth its own sentence: it reads as a coordinate until
        // the type says otherwise, and every coordinate here is zero-based.
        Expr::Unary(syn::ExprUnary {
            op: syn::UnOp::Neg(_),
            ..
        }) => Err(syn::Error::new(
            element.span(),
            format!(
                "`{}`: a coordinate is zero-based — `{}=(0, 0)` is the first cell, and nothing is \
                 negative",
                prop.value(),
                prop.value()
            ),
        )),
        other => Err(syn::Error::new(
            other.span(),
            format!(
                "`{}`: a coordinate side is a count or `_` — `{}=(0, _)` pins the column and lets \
                 placement choose the row",
                prop.value(),
                prop.value()
            ),
        )),
    }
}

#[cfg(test)]
mod pair_tests {
    use super::*;
    use proc_macro2::Span;
    use quote::quote;

    fn span(tokens: TokenStream2) -> syn::Result<String> {
        parse_span(&LitStr::new("span", Span::call_site()), &tokens).map(rendered)
    }

    fn at(tokens: TokenStream2) -> syn::Result<String> {
        parse_at(&LitStr::new("at", Span::call_site()), &tokens).map(rendered)
    }

    fn rendered(tokens: TokenStream2) -> String {
        tokens.to_string().replace(' ', "")
    }

    #[test]
    fn a_span_is_two_counts() {
        assert_eq!(
            span(quote! { (2, 1) }).expect("a pair parses"),
            "::riode::foundation::Span::new(2u16,1u16)"
        );
    }

    #[test]
    fn a_coordinate_names_each_axis_or_leaves_it_to_placement() {
        assert_eq!(
            at(quote! { (0, 1) }).expect("a pair parses"),
            "::riode::foundation::At::new(\
             ::core::option::Option::Some(0u16),::core::option::Option::Some(1u16))"
        );
        assert_eq!(
            at(quote! { (0, _) }).expect("an underscore is placement's"),
            "::riode::foundation::At::new(\
             ::core::option::Option::Some(0u16),::core::option::Option::None)"
        );
    }

    /// A value the pair does not describe reaches the setter as written, so a coordinate built in
    /// Rust is an ordinary expression and its type error is Rust's own.
    #[test]
    fn a_value_that_is_not_a_pair_passes_through() {
        assert_eq!(
            at(quote! { coordinate }).expect("an expression passes through"),
            "coordinate"
        );
    }

    /// The refusals that exist because the wrong spelling would otherwise be silent.
    #[test]
    fn a_zero_span_and_a_free_span_are_refused() {
        let zero = span(quote! { (0, 2) }).expect_err("a zero covers nothing");
        assert!(zero.to_string().contains("at least one track"), "{zero}");
        let free = span(quote! { (2, _) }).expect_err("a span has no free axis");
        assert!(free.to_string().contains("A free axis is a placement"), "{free}");
        let single = at(quote! { (0) }).expect_err("a single count is not a pair");
        assert!(single.to_string().contains("two counts"), "{single}");
        let negative = at(quote! { (-1, 0) }).expect_err("a coordinate is zero-based");
        assert!(negative.to_string().contains("zero-based"), "{negative}");
    }
}

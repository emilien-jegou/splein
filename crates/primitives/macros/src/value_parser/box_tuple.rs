// Single responsibility: Lowers the parenthesised box-spacing and gap tuples — `p=(8, 16)`,
// `m=(8, 16, _, 36)`, `gap=(8, 16)` — at macro time, where `_` is a word rather than Rust's.

//! The list spelling of a spacing is a string (`p="8pt 16pt"`); the same four sides also have a
//! shape without quotes, and it is the shape that can *skip* one: `p=(8, 16, _, 36)` states three
//! sides and leaves the fourth to whatever else declares it.
//!
//! `_` is why this is read here and not by Rust: `at=(0, _)` already spells placement's free axis
//! that way, so `Expr::Infer` is the marker, and the value becomes an `Option` per side.
//!
//! A value that is not a tuple is passed through untouched — `p={mine}`, `p=8` and
//! `p=Padding::all(8.0)` reach the setter as the expressions they are, so a spacing built in Rust
//! keeps its own type errors.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::discouraged::Speculative;
use syn::parse::ParseStream;
use syn::spanned::Spanned;
use syn::{Expr, LitStr, Path};

use super::model::Value;

/// A property's value: the string a grammar reads, or the tokens of a tuple spelling.
///
/// The fork is what makes one descriptor carry both — `p="8pt 16pt"` and `p=(8, 16)` reach the same
/// grammar, so the two spellings cannot drift. It lives here because the tuple is the reason a value
/// is not simply a literal.
pub(super) fn parse_value(content: ParseStream<'_>) -> syn::Result<Value> {
    let fork = content.fork();
    match fork.parse::<LitStr>() {
        Ok(text) => {
            content.advance_to(&fork);
            Ok(Value::Text(text))
        }
        Err(_) => Ok(Value::Tokens(content.parse()?)),
    }
}

/// A box spacing written as a tuple: `p=(8, 16, 24, 36)`.
///
/// The form follows the count — one value is every side, a pair is vertical then horizontal, three or
/// four name sides — exactly as the string form does, and the expansion to four sides happens here so
/// that both spellings lower through one constructor.
pub(super) fn parse_box_tuple(
    prop: &LitStr,
    ty: &Path,
    input: &TokenStream2,
) -> syn::Result<TokenStream2> {
    let Some(values) = values(prop, input, 4)? else {
        return Ok(input.clone());
    };
    let sides = expand(prop, &values)?;
    let form = form(values.len());
    let sides = sides.map(stated);
    Ok(quote! { #ty::of(#form, [#(#sides),*]) })
}

/// A gap written as a tuple: `gap=(8, 16)` — rows then columns, and two at most.
pub(super) fn parse_gap_tuple(prop: &LitStr, input: &TokenStream2) -> syn::Result<TokenStream2> {
    let Some(values) = values(prop, input, 2)? else {
        return Ok(input.clone());
    };
    for value in &values {
        if value.is_none() {
            return Err(syn::Error::new(
                input.span(),
                format!(
                    "`{}` is a distance between rows and between columns, so both of its values are \
                     written — `_` is a box's word: write `{}` there where four sides belong",
                    prop.value(),
                    "p=(8, 16, _, 36)"
                ),
            ));
        }
    }
    // A gap's two axes are lengths, so a written integer is read as one — the same rule the box
    // tuple follows, and the tuple has no unit to write, so both are points.
    let vertical = values[0].clone();
    let horizontal = values.get(1).cloned().flatten();
    let vertical = quote! { ::riode::foundation::Length::points_value((#vertical) as f32) };
    Ok(match horizontal {
        None => quote! { ::riode::foundation::Gap::both(#vertical) },
        Some(horizontal) => {
            let horizontal = quote! { ::riode::foundation::Length::points_value((#horizontal) as f32) };
            quote! {
                ::riode::foundation::Gap::Split {
                    vertical: #vertical,
                    horizontal: #horizontal,
                }
            }
        }
    })
}

/// The tuple's elements, each stated or `_`, or `None` when the value is not a tuple at all.
fn values(
    prop: &LitStr,
    input: &TokenStream2,
    maximum: usize,
) -> syn::Result<Option<Vec<Option<Expr>>>> {
    let Ok(expression) = syn::parse2::<Expr>(input.clone()) else {
        return Ok(None);
    };
    let Expr::Tuple(tuple) = expression else {
        return Ok(None);
    };
    if tuple.elems.is_empty() || tuple.elems.len() > maximum {
        return Err(syn::Error::new(
            input.span(),
            format!(
                "`{}` takes one to {maximum} values in a tuple — `{}=(8, 16)`",
                prop.value(),
                prop.value()
            ),
        ));
    }
    Ok(Some(
        tuple
            .elems
            .iter()
            .map(|element| match element {
                Expr::Infer(_) => Ok(None),
                other => Ok(Some(other.clone())),
            })
            .collect::<syn::Result<Vec<_>>>()?,
    ))
}

/// CSS's expansion: one value is every side, a pair is vertical then horizontal, three name the
/// bottom and share the horizontal, four run clockwise from the top.
fn expand(prop: &LitStr, values: &[Option<Expr>]) -> syn::Result<[Option<Expr>; 4]> {
    Ok(match values {
        [one] => {
            if one.is_none() {
                return Err(syn::Error::new(
                    prop.span(),
                    format!(
                        "`{}` of one value states every side, so `_` has nothing to skip — write `_` \
                         in a tuple of two to four values",
                        prop.value()
                    ),
                ));
            }
            [one.clone(), one.clone(), one.clone(), one.clone()]
        }
        [y, x] => [y.clone(), x.clone(), y.clone(), x.clone()],
        [top, x, bottom] => [top.clone(), x.clone(), bottom.clone(), x.clone()],
        _ => [values[0].clone(), values[1].clone(), values[2].clone(), values[3].clone()],
    })
}

/// The precedence rank the written form carries — the same three ranks the string form uses, so
/// `p=(8pt, 16pt) px=4` and `p="8pt 16pt" px=4` cannot disagree.
fn form(count: usize) -> TokenStream2 {
    match count {
        1 => quote! { ::riode::foundation::BoxForm::One },
        2 => quote! { ::riode::foundation::BoxForm::Axis },
        _ => quote! { ::riode::foundation::BoxForm::Sides },
    }
}

/// One side of the array: the value the author wrote, or the word that leaves it alone.
///
/// The cast is the one thing a tuple needs that a string does not: `p=(8, 16)` writes integers, and a
/// spacing is a length in points, so the element is read as one. `p=(8.0, 16.0)` casts to itself.
/// One side of a tuple: a number in the layout's space, which is a **distance** — a tuple has no
/// unit spelling, so a share is written in the string form (`p="10% 8pt"`), where a `%` can say what
/// it is a share of.
fn stated(side: Option<Expr>) -> TokenStream2 {
    match side {
        Some(expr) => {
            quote! { ::core::option::Option::Some(::riode::foundation::Inset::distance((#expr) as f32)) }
        }
        None => quote! { ::core::option::Option::None },
    }
}

#[cfg(test)]
mod box_tuple_tests {
    use super::*;
    use proc_macro2::Span;
    use quote::quote;

    fn render(tokens: TokenStream2) -> String {
        tokens.to_string().replace(' ', "")
    }

    fn padding(tokens: TokenStream2) -> syn::Result<String> {
        parse_box_tuple(
            &LitStr::new("p", Span::call_site()),
            &syn::parse_str("::riode::foundation::Padding").expect("a path"),
            &tokens,
        )
        .map(render)
    }

    fn gap(tokens: TokenStream2) -> syn::Result<String> {
        parse_gap_tuple(&LitStr::new("gap", Span::call_site()), &tokens).map(render)
    }

    #[test]
    fn every_arity_expands_and_carries_its_own_rank() {
        let one = padding(quote! { (8,) }).expect("one value");
        assert!(one.contains("BoxForm::One"), "{one}");
        // Every side of a tuple is a *distance*: a tuple has no unit spelling, so a share is written
        // in the string form, where a `%` can say what it is a share of.
        assert_eq!(one.matches("Inset::distance").count(), 4, "{one}");

        let pair = padding(quote! { (8, 16) }).expect("a pair");
        assert!(pair.contains("BoxForm::Axis"), "{pair}");
        assert!(pair.starts_with("::riode::foundation::Padding::of("), "{pair}");

        let four = padding(quote! { (1, 2, 3, 4) }).expect("four values");
        assert!(four.contains("BoxForm::Sides"), "{four}");
        assert!(four.contains("(2)asf32"), "{four}");
    }

    /// `_` is a side nobody wrote, and it survives as `None` rather than as a zero — that is the whole
    /// difference between skipping a side and setting it to nothing.
    #[test]
    fn an_underscore_leaves_its_side_unstated() {
        let skipped = padding(quote! { (8, _, _, 36) }).expect("three stated sides");
        assert_eq!(skipped.matches("Option::None").count(), 2, "{skipped}");
        assert_eq!(skipped.matches("Option::Some").count(), 2, "{skipped}");
    }

    #[test]
    fn a_lone_underscore_states_nothing() {
        let error = padding(quote! { (_,) }).expect_err("nothing to state");
        assert!(error.to_string().contains("nothing to skip"), "{error}");
    }

    #[test]
    fn a_gap_is_two_values_and_refuses_the_word() {
        assert_eq!(
            gap(quote! { (8, 16) }).expect("a pair"),
            "::riode::foundation::Gap::Split{vertical:::riode::foundation::Length::points_value((8)asf32),\
             horizontal:::riode::foundation::Length::points_value((16)asf32),}"
        );
        assert!(gap(quote! { (8,) }).expect("one value").contains("Gap::both"));
        let error = gap(quote! { (8, _) }).expect_err("a gap is written");
        assert!(error.to_string().contains("a box's word"), "{error}");
        let three = gap(quote! { (8, 16, 24) }).expect_err("two at most");
        assert!(three.to_string().contains("one to 2 values"), "{three}");
    }

    /// Anything that is not a tuple reaches the setter as written.
    #[test]
    fn a_value_that_is_not_a_tuple_passes_through() {
        assert_eq!(padding(quote! { mine }).expect("passes through"), "mine");
        assert_eq!(padding(quote! { 8 }).expect("passes through"), "8");
    }
}

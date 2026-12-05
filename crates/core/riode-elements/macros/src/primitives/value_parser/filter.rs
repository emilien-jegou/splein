// Responsibility: Parses the CSS filter-function literal grammar into
// `FilterProp` constructor expressions, at macro time.

use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `filter="saturate 0.5"` → a `FilterProp` (or a chain) expression.
///
/// The CSS filter-function grammar, one constructor per named function:
/// `saturate(s)`, `grayscale` (implies 1), `brightness(b)`, `contrast(c)`,
/// `invert(i)`, `hue-rotate(90deg)` (the hyphen is the CSS spelling,
/// `hue_rotate` accepted too), and `none` — the identity, so `filter="none"`
/// stays a valid value. Comma-separated members chain in order, each its own
/// composite pass, matching CSS `filter: a b`'s left-to-right application.
pub(super) fn parse_filter(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let matrix: syn::Path = syn::parse_str("::riode_primitives::primitives::effects::ColorMatrix")
        .expect("the ColorMatrix path is valid");
    let raw = input.value();
    let trimmed = raw.trim();
    // `none` is the identity *matrix*, not a `FilterProp`: every other branch
    // of this function returns the value the prop's constructor takes, and a
    // branch that returned the prop itself would make `filter="none"` a type
    // error at the setter — and `filter!("none")` a different type from
    // `filter!("saturate 0.5")`.
    if trimmed == "none" {
        return Ok(quote! { #matrix::identity() });
    }

    let number = |arg: &str| -> syn::Result<TokenStream2> {
        let parsed: f32 = arg.trim().parse().map_err(|_| {
            syn::Error::new(
                input.span(),
                format!("`{}=\"{}\"`: `{arg}` is not a number", prop.value(), raw),
            )
        })?;
        finite_number(parsed, input.span(), prop, input)
    };

    let mut members: Vec<ColorMatrixExpr> = Vec::new();
    for piece in trimmed.split(',') {
        let piece = piece.trim();
        let mut words = piece.split_whitespace();
        let name = words.next().unwrap_or_default();
        let arg = words.next();
        if words.next().is_some() {
            return Err(syn::Error::new(
                input.span(),
                format!("`{}=\"{}\"`: `{piece}` has too many words", prop.value(), raw),
            ));
        }
        let member: ColorMatrixExpr = match (name, arg) {
            ("none", None) => ColorMatrixExpr::Named(quote! { identity() }),
            ("grayscale", None) => ColorMatrixExpr::Named(quote! { grayscale() }),
            ("saturate", Some(n)) => {
                let n = number(n)?;
                ColorMatrixExpr::Named(quote! { saturate(#n) })
            }
            ("brightness", Some(n)) => {
                let n = number(n)?;
                ColorMatrixExpr::Named(quote! { brightness(#n) })
            }
            ("contrast", Some(n)) => {
                let n = number(n)?;
                ColorMatrixExpr::Named(quote! { contrast(#n) })
            }
            ("invert", Some(n)) => {
                let n = number(n)?;
                ColorMatrixExpr::Named(quote! { invert(#n) })
            }
            ("hue-rotate" | "hue_rotate", Some(n)) => {
                // The CSS spelling carries a `deg` unit; strip it.
                let n = number(n.trim_end_matches("deg").trim())?;
                ColorMatrixExpr::Named(quote! { hue_rotate(#n) })
            }
            _ => {
                return Err(syn::Error::new(
                    input.span(),
                    format!(
                        "`{}=\"{}\"`: unknown filter function `{name}` or missing argument. Known: saturate n, grayscale, brightness n, contrast n, invert n, hue-rotate ndeg, none",
                        prop.value(),
                        raw
                    ),
                ));
            }
        };
        members.push(member);
    }
    if members.is_empty() {
        return Err(syn::Error::new(
            input.span(),
            format!("`{}=\"{}\"`: an empty filter list", prop.value(), raw),
        ));
    }

    // The attribute's contract is one `ColorMatrix`, so a comma list
    // composes its members here, at macro time — `compose` is the matrix
    // product that applies them left to right, matching CSS `filter: a b`.
    let expr = members
        .into_iter()
        .map(|m| match m {
            ColorMatrixExpr::Named(call) => quote! { #matrix::#call },
            ColorMatrixExpr::Composed(rows) => quote! { #matrix::from_rows([#(#rows),*]) },
        })
        .reduce(|left, right| {
            // Can't multiply unknown macros at macro time when one side is
            // a named constructor: emit a compose call, which `ColorMatrix`
            // evaluates at construction... except a static literal cannot
            // run code. Named constructors are compile-time constants, so
            // fall through to a runtime `compose` call — one multiply, once.
            quote! { #right.compose(&#left) }
        })
        .expect("members checked non-empty");
    Ok(expr)
}

/// A member: either a named constructor call (its arguments already
/// lowered) or a fully composed matrix known at macro time.
enum ColorMatrixExpr {
    Named(TokenStream2),
    #[allow(dead_code)]
    Composed(Vec<f32>),
}

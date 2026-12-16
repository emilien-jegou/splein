// Responsibility: Renders the mask-expression grammar's `Spec` — terms over box/ellipse/band/polygon
// composed by words — into `Mask` calls, at macro time.

use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `mask="box(24) minus band(45, 40)"` → `Mask::new(..).subtract(..)`.
///
/// The grammar is `riode-grammar::mask`'s — the shapes, their arities and the three combinators —
/// the same one `primitives::mask::parse` reads at run time. What lives here is the rendering: the
/// first term opens the `Mask`, each pair folds into it through `union`/`intersect`/`subtract`, and
/// the order is the grammar's.
pub(super) fn parse_mask_expr(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let mask = quote! { ::riode::foundation::Mask };
    let raw = input.value();
    // A holed expression re-reads the same grammar at read time through `try_parse_mask` — the quiet
    // twin of `parse_mask` — and a value that stops parsing cuts nothing, which is the same fallback
    // the checked door takes.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        let parse = quote! { ::riode_primitives::primitives::try_parse_mask };
        let empty = quote! { ::riode_primitives::primitives::empty_mask };
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                #parse(&rendered).unwrap_or_else(|_| #empty())
            }))
        });
    }
    let spec = riode_primitives_grammar::mask::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let first = render_term(prop, input, spec.first)?;
    let mut out = quote! { #mask::new(#first) };
    for (op, term) in spec.rest {
        let term = render_term(prop, input, term)?;
        let method = match op {
            riode_primitives_grammar::mask::Op::Union => quote! { union },
            riode_primitives_grammar::mask::Op::Intersect => quote! { intersect },
            riode_primitives_grammar::mask::Op::Subtract => quote! { subtract },
        };
        out = quote! { #out.#method(#term) };
    }
    Ok(out)
}

/// One mask term as its stage constructor.
fn render_term(
    prop: &LitStr,
    input: &LitStr,
    term: riode_primitives_grammar::mask::Term,
) -> syn::Result<TokenStream2> {
    let boxed = quote! { ::riode_primitives::primitives::MaskBox };
    let ellipse = quote! { ::riode_primitives::primitives::MaskEllipse };
    let band = quote! { ::riode_primitives::primitives::MaskBand };
    let number = |value: f32| finite_number(value, input.span(), prop, input);
    Ok(match term {
        riode_primitives_grammar::mask::Term::Box {
            radius,
            relative,
            feather,
        } => {
            let r = number(radius)?;
            // `box(30%)` and `box(60)` are two constructors, not one with a flag: the percentage is
            // what the author wrote, and the stage stores the unit it was given.
            let placed = if relative {
                quote! { #boxed::relative(#r) }
            } else {
                quote! { #boxed::new(#r) }
            };
            match feather {
                Some(feather) => {
                    let f = number(feather)?;
                    quote! { #placed.feather(#f) }
                }
                None => placed,
            }
        }
        riode_primitives_grammar::mask::Term::Ellipse { feather } => match feather {
            Some(feather) => {
                let f = number(feather)?;
                quote! { #ellipse::new().feather(#f) }
            }
            None => quote! { #ellipse::new() },
        },
        riode_primitives_grammar::mask::Term::Band {
            angle,
            width,
            feather,
        } => {
            let a = number(angle)?;
            let w = number(width)?;
            match feather {
                Some(feather) => {
                    let f = number(feather)?;
                    quote! { #band::new(#a, #w).feather(#f) }
                }
                None => quote! { #band::new(#a, #w) },
            }
        }
        riode_primitives_grammar::mask::Term::Polygon { points } => {
            let polygon = quote! { ::riode_primitives::primitives::MaskPolygon };
            let corners = points
                .iter()
                .map(|point| {
                    let x = number(point.x)?;
                    let y = number(point.y)?;
                    Ok(quote! { (#x, #y) })
                })
                .collect::<syn::Result<Vec<_>>>()?;
            quote! { #polygon::new([#(#corners),*]) }
        }
        riode_primitives_grammar::mask::Term::Stroke { width, points } => {
            let stroke = quote! { ::riode_primitives::primitives::MaskStroke };
            let width = number(width)?;
            let points = points
                .iter()
                .map(|point| {
                    let x = number(point.x)?;
                    let y = number(point.y)?;
                    Ok(quote! { (#x, #y) })
                })
                .collect::<syn::Result<Vec<_>>>()?;
            quote! { #stroke::new(#width, [#(#points),*]) }
        }
        riode_primitives_grammar::mask::Term::Dots {
            pitch,
            radius,
            offset,
        } => {
            let dots = quote! { ::riode_primitives::primitives::MaskDots };
            let p = number(pitch)?;
            let r = number(radius)?;
            match offset {
                Some((x, y)) => {
                    let (x, y) = (number(x)?, number(y)?);
                    quote! { #dots::new(#p, #r).offset(#x, #y) }
                }
                None => quote! { #dots::new(#p, #r) },
            }
        }
        riode_primitives_grammar::mask::Term::Inset { edges, radius } => {
            let inset = quote! { ::riode_primitives::primitives::MaskInset };
            let [top, right, bottom, left] = edges.map(|edge| number(edge));
            let [top, right, bottom, left] = [top?, right?, bottom?, left?];
            match radius {
                Some(radius) => {
                    let radius = number(radius)?;
                    quote! { #inset::new([#top, #right, #bottom, #left]).radius(#radius) }
                }
                None => quote! { #inset::new([#top, #right, #bottom, #left]) },
            }
        }
    })
}

#[cfg(test)]
mod mask_tests {
    use super::*;

    fn mask(value: &str) -> Result<String, syn::Error> {
        parse_mask_expr(
            &LitStr::new("mask", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', ""))
    }

    /// The rendering, asserted as tokens: a `Mask` opened by the first term and folded by each pair,
    /// in the order the grammar gave. The strings are what a call site compiles, so a term that
    /// rendered the wrong constructor fails a test rather than a downstream build.
    #[test]
    fn each_term_renders_its_own_stage() {
        assert_eq!(
            mask("box(24)").expect("a box"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskBox::new(24.0))"
        );
        assert_eq!(
            mask("box(24, 8)").expect("a feathered box"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskBox::new(24.0)\
             .feather(8.0))"
        );
        assert_eq!(
            mask("ellipse").expect("an ellipse"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskEllipse::new())"
        );
        // The two stages that carry a list: the rendering is a literal array, so the count is
        // whatever the author wrote rather than a lane budget.
        assert_eq!(
            mask("stroke(1.5%, 0% 100%, 100% 0%)").expect("a stroke"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskStroke::new(1.5,[(0.0,100.0),(100.0,0.0)]))"
        );
        assert_eq!(
            mask("inset(0 0 18 0, 15)").expect("an inset"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskInset::new([0.0,0.0,18.0,0.0]).radius(15.0))"
        );
        // The lattice is the one term whose phase is optional, so the two spellings are two calls.
        assert_eq!(
            mask("dots(8, 1)").expect("a lattice"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskDots::new(8.0,1.0))"
        );
        assert_eq!(
            mask("dots(8, 1, -13, 7.5)").expect("a phase"),
            "::riode::foundation::Mask::new(::riode_primitives::primitives::MaskDots::new(8.0,1.0).offset(-13.0,7.5))"
        );
    }

    #[test]
    fn the_combinators_fold_left_to_right() {
        let chain = mask("box(4) minus band(45, 40)").expect("a chain");
        assert!(chain.starts_with("::riode::foundation::Mask::new("), "{chain}");
        // The fold is applied to the mask, so the last pair is the outermost call.
        assert!(chain.ends_with(".subtract(::riode_primitives::primitives::MaskBand::new(45.0,40.0))"), "{chain}");
        assert!(mask("box(4) and ellipse").expect("intersect").contains(".intersect("));
        assert!(mask("box(4) plus ellipse").expect("union").contains(".union("));
    }

    /// The vocabulary lives in `riode-grammar`, which tests it exhaustively; what this module owes is
    /// that a failure names the *prop* the author wrote.
    #[test]
    fn a_refusal_names_the_prop() {
        for value in ["blob(4)", "box(4) xor ellipse", "band(45)"] {
            let error = mask(value).expect_err(&format!("`{value}` is refused"));
            assert!(error.to_string().contains("`mask`"), "{error}");
        }
    }

    /// A holed expression re-reads at read time and cuts nothing when it stops parsing — the quiet
    /// twin of the checked door, so a live value cannot assert mid-frame.
    #[test]
    fn a_holed_mask_lowers_to_a_dynamic_cut() {
        let tokens = mask("box({radius}) minus band(45, 40)").expect("a holed mask lowers");
        assert!(tokens.contains("Prop::Dynamic"), "built at read time: {tokens}");
        assert!(tokens.contains("try_parse_mask"), "through the quiet twin: {tokens}");
        assert!(tokens.contains("empty_mask"), "cutting nothing on failure: {tokens}");
    }
}

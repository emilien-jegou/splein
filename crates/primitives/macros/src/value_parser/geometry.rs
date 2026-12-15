// Responsibility: Renders the geometry grammars' specs — shape, transform list — into
// constructor expressions, and parses the mask expression still written here, at macro time.

use super::model::Grammar;
use super::scalar::finite_number;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::ParseStream;
use syn::{Ident, LitStr, Token};

/// `{ <prop>, ; <value> }` — the declaration shape every string grammar here shares.
pub(super) fn parse_two_literal(
    grammar: &Ident,
    content: ParseStream<'_>,
) -> syn::Result<Grammar> {
    let prop: LitStr = content.parse()?;
    content.parse::<Token![,]>()?;
    content.parse::<Token![;]>()?;
    let value: LitStr = content.parse()?;
    Ok(match grammar.to_string().as_str() {
        "shape" => Grammar::Shape { prop, value },
        "mask_expr" => Grammar::MaskExpr { prop, value },
        _ => Grammar::TransformList { prop, value },
    })
}

/// `shape="rounded 4 8 16 8"` → `Shape::corners().tl(4.0).tr(8.0).br(16.0).bl(8.0).call()`.
///
/// The grammar is `riode-grammar::geometry`'s — one word per `Shape` constructor, the `px` suffix
/// and the squircle exponent's default handled there — so the attribute and `Shape::from_str` cannot
/// disagree. What lives here is only the rendering.
pub(super) fn parse_shape(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let shape = quote! { ::riode_primitives::primitives::shapes::Shape };
    let raw = input.value();
    // A holed shape re-reads its own grammar at read time, through `Shape::try_parse` — the quiet
    // twin of the door this function calls — and falls back to the box's own outline, which is what a
    // clip that stopped parsing should look like: the box, unclipped.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                #shape::try_parse(&rendered).unwrap_or_else(|_| #shape::rect())
            }))
        });
    }
    let spec = riode_grammar::geometry::parse_shape(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let number = |value: f32| finite_number(value, input.span(), prop, input);
    Ok(match spec {
        riode_grammar::geometry::Shape::Rect => quote! { #shape::rect() },
        riode_grammar::geometry::Shape::Rounded(radii) => {
            // Four equal radii *are* the uniform form, which the type spells `rounded`; anything
            // else is `corners(tl, tr, br, bl)`.
            if radii.iter().all(|radius| *radius == radii[0]) {
                let r = number(radii[0])?;
                quote! { #shape::rounded(#r) }
            } else {
                let (tl, tr, br, bl) = (
                    number(radii[0])?,
                    number(radii[1])?,
                    number(radii[2])?,
                    number(radii[3])?,
                );
                quote! {
                    #shape::corners()
                        .tl(#tl)
                        .tr(#tr)
                        .br(#br)
                        .bl(#bl)
                        .call()
                }
            }
        }
        riode_grammar::geometry::Shape::Squircle { radius, exponent } => {
            let r = number(radius)?;
            // The classic exponent has its own constructor; any other is the parametric one.
            let classic = riode_grammar::geometry::SQUIRCLE_EXPONENT;
            if (exponent - classic).abs() < f32::EPSILON {
                quote! { #shape::squircle(#r) }
            } else {
                let e = number(exponent)?;
                quote! { #shape::superellipse(#r, #e) }
            }
        }
    })
}

/// `transform="scale 1.2 translate 4pt 8pt"` — ops compose left to right.
///
/// The grammar is `riode-grammar::geometry`'s, the same one `Transform::from_str` reads: it names
/// the ops, fills a one-number `translate`'s y with zero and a one-number `scale`'s second axis.
/// Here each op becomes its constructor, and each later op premultiplies the one before it, which is
/// what "left to right" means for a column-major affine matrix.
pub(super) fn parse_transform_list(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let tf = quote! { ::riode::foundation::Transform };
    let raw = input.value();
    // A holed chain re-reads `transform=`'s grammar at read time through `Transform::from_str`, and a
    // value that stops parsing leaves the box where it sits — the identity, not the last good matrix.
    if let Some(segments) = super::holes::split(&raw, input)? {
        let format = &segments.format;
        let args = segments.args;
        return Ok(quote! {
            ::riode::reactive::prop::Prop::Dynamic(::std::rc::Rc::new(move || {
                let rendered = ::std::format!(#format, #(#args),*);
                <#tf as ::std::str::FromStr>::from_str(&rendered).unwrap_or(#tf::IDENTITY)
            }))
        });
    }
    let ops = riode_grammar::geometry::parse_transform(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    let mut built: Option<TokenStream2> = None;
    for op in ops {
        let op = match op {
            riode_grammar::geometry::TransformOp::Translate { x, y } => {
                let x = finite_number(x, input.span(), prop, input)?;
                let y = finite_number(y, input.span(), prop, input)?;
                quote! { #tf::from_translation(#x, #y) }
            }
            riode_grammar::geometry::TransformOp::Scale { sx, sy } => {
                let sx = finite_number(sx, input.span(), prop, input)?;
                let sy = finite_number(sy, input.span(), prop, input)?;
                quote! { #tf::from_scale(#sx, #sy) }
            }
            riode_grammar::geometry::TransformOp::Rotate { degrees } => {
                let degrees = finite_number(degrees, input.span(), prop, input)?;
                quote! { #tf::from_rotation_degrees(#degrees) }
            }
        };
        built = Some(match built {
            None => op,
            Some(previous) => quote! { #op.multiply(&#previous) },
        });
    }
    built.ok_or_else(|| syn::Error::new(input.span(), "`transform=` is empty"))
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn transform(value: &str) -> Result<TokenStream2, syn::Error> {
        parse_transform_list(
            &LitStr::new("transform", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
    }

    fn shape(value: &str) -> Result<String, syn::Error> {
        parse_shape(
            &LitStr::new("shape", proc_macro2::Span::call_site()),
            &LitStr::new(value, proc_macro2::Span::call_site()),
        )
        .map(|tokens| tokens.to_string().replace(' ', ""))
    }

    #[test]
    fn ops_compose_left_to_right() {
        // translate first, then the uniform scale: the later op is the outer matrix.
        let built = transform("translate 4pt 8pt scale 1.2")
            .expect("a chain")
            .to_string()
            .replace(' ', "");
        assert!(
            built.starts_with("::riode::foundation::Transform::from_scale("),
            "{built}"
        );
        assert!(built.contains("multiply(&::riode::foundation::Transform::from_translation("), "{built}");
        assert!(transform("rotate 12").is_ok());
        assert!(transform("scale 1.2 0.8").is_ok());
        // `skew` is refused by name, and an unknown op names the three that exist.
        assert!(transform("skew 4").is_err(), "skew is refused by name");
        let error = transform("spin 4").expect_err("unknown op refused");
        assert!(error.to_string().contains("`translate`"), "{error}");
        assert!(transform("").is_err(), "an empty list is refused");
    }

    #[test]
    fn a_shape_renders_the_constructor_it_means() {
        assert_eq!(shape("rect").expect("rect"), "::riode_primitives::primitives::shapes::Shape::rect()");
        assert_eq!(
            shape("rounded 8pt").expect("one radius"),
            "::riode_primitives::primitives::shapes::Shape::rounded(8.0)"
        );
        // Four equal radii are the uniform form, which the type spells `rounded`.
        assert_eq!(
            shape("rounded 8pt 8pt 8pt 8pt").expect("four equal radii"),
            "::riode_primitives::primitives::shapes::Shape::rounded(8.0)"
        );
        assert!(shape("rounded 4pt 8pt 16pt 8pt")
            .expect("four radii")
            .contains("::corners(4.0,8.0,16.0,8.0)"));
        assert_eq!(
            shape("squircle 12pt").expect("the classic exponent"),
            "::riode_primitives::primitives::shapes::Shape::squircle(12.0)"
        );
        assert!(shape("squircle 12pt 5")
            .expect("an exponent")
            .contains("::superellipse(12.0,5.0)"));
    }

    /// The vocabulary lives in `riode-grammar`, which tests it exhaustively; what this module owes is
    /// that a failure names the *prop* the author wrote.
    #[test]
    fn a_refusal_names_the_prop() {
        let error = shape("blob").expect_err("not a shape");
        assert!(error.to_string().contains("`shape`"), "{error}");
        assert!(error.to_string().contains("squircle"), "{error}");
    }

    /// A holed shape re-reads through the quiet twin and falls back to the box's own outline; a holed
    /// chain re-reads through `Transform::from_str` and falls back to the identity.
    #[test]
    fn a_holed_geometry_value_lowers_to_a_dynamic_prop() {
        let rounded = shape("rounded {radius}")
            .expect("a holed shape lowers")
            .replace(' ', "");
        assert!(rounded.contains("Prop::Dynamic"), "{rounded}");
        assert!(rounded.contains("try_parse"), "the quiet twin: {rounded}");
        assert!(rounded.contains("Shape::rect()"), "unclipped on failure: {rounded}");

        let moved = transform("translate {x} 0")
            .expect("a holed chain lowers")
            .to_string()
            .replace(' ', "");
        assert!(moved.contains("Prop::Dynamic"), "{moved}");
        assert!(moved.contains("FromStr"), "one parser: {moved}");
        assert!(moved.contains("IDENTITY"), "staying put on failure: {moved}");
    }
}

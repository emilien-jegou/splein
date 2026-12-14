// Responsibility: Routes property values through their owning literal parser.

use riode_vocabulary::Grammar;
use crate::primitives::attr::{attr_method_at, attr_value_tokens, plain_method};
use super::generic::tag_item;
use riode_macro_support::runtime_paths::primitives_path;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use riode_rsx::node::KeyedAttribute;

/// One grammar macro call, in the shape its family takes.
///
/// The arity is the grammar's, not the call site's: a size prop's macro takes the property's own
/// name as well, because one macro serves both axes, while every other grammar takes just its
/// literal. That difference is stated once, in `riode_vocabulary::Grammar`, so this function
/// never has to know which prop it is lowering.
fn property_call(grammar: Grammar, path: TokenStream2, property: &str, value: TokenStream2) -> TokenStream2 {
    let property = format_ident!("{}", property);
    match grammar {
        Grammar::Sized => quote! { #path::#property::__prop!(#property, #value) },
        Grammar::Group | Grammar::Text => quote! { #path::#property::__prop!(#value) },
    }
}

/// Whether the attribute's value is a parenthesised tuple, which is the one shape the tuple spelling
/// reads — and the only one it may read, because every other value is a Rust expression.
fn tuple_shaped(attr: &KeyedAttribute) -> bool {
    matches!(
        crate::primitives::attr::attr_expr(attr),
        Some(syn::Expr::Tuple(_))
    )
}

/// Whether the attribute's value is a string literal, which is the only shape a grammar parses.
fn string_literal(attr: &KeyedAttribute) -> bool {
    matches!(
        crate::primitives::attr::attr_expr(attr),
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(_),
            ..
        }))
    )
}

/// Lowers one attribute through the grammar `path` owns, at the method the attribute resolves to.
fn grammar_call(
    grammar: Grammar,
    path: TokenStream2,
    method: &str,
    attr: &KeyedAttribute,
) -> TokenStream2 {
    property_call(grammar, path, method, attr_value_tokens(attr))
}

/// Refuses an integer colour that carries alpha it cannot carry.
///
/// `fill=0x18181BCC` reads as `#18181B` at full opacity: `Color::from(u32)` keeps 24 bits and
/// forces `a = 1.0`, so the `CC` is painted as *blue*, not as alpha. The string grammar is the one
/// spelling that can say alpha, so the integer form is refused where it is written rather than
/// quietly flattened. Values up to `0xFFFFFF` are unambiguous and keep working.
fn refuse_alpha_digit_color(key: &str, attr: &KeyedAttribute) -> syn::Result<()> {
    if !riode_vocabulary::color_property(key) {
        return Ok(());
    }
    let Some(syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Int(int),
        ..
    })) = crate::primitives::attr::attr_expr(attr)
    else {
        return Ok(());
    };
    let Ok(value) = int.base10_parse::<u64>() else {
        return Ok(());
    };
    if value <= 0xFF_FFFF {
        return Ok(());
    }
    Err(syn::Error::new(
        int.span(),
        format!(
            "`{key}={value:#X}` drops its alpha: an integer colour keeps 24 bits. Write it as a \
             string — `{key}=\"#{value:08X}\"` — or drop the last two digits."
        ),
    ))
}

/// The three spellings the paint slot used to have. `fill` is the slot now (T5.1), and a retired
/// name that reaches the macro must say so rather than fall through to an unknown-method error.
const RETIRED_PAINT_KEYS: [&str; 3] = ["material", "overlay", "effect"];

/// Refuses a retired paint-slot name, naming the one that replaced it.
///
/// These used to be stage arrays and closures in the branch below; no schema row names them any
/// more, so the branch that read them was unreachable — a spelling that looked supported and could
/// not be. An error here is the only place the retirement can be explained while the author is
/// looking at the attribute.
fn refuse_retired_paint_key(key: &str, attr: &KeyedAttribute) -> syn::Result<()> {
    if !RETIRED_PAINT_KEYS.contains(&key) {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        attr,
        format!(
            "`{key}=` is not a prop: the painted slot is `fill=` — `<g fill=\"frosted\">` for a \
             material name, or `<g fill={{Paint::glass(12.0)}}>` for a value"
        ),
    ))
}

pub(super) fn lower(target: &str, key: &str, attr: &KeyedAttribute) -> syn::Result<TokenStream2> {
    refuse_retired_paint_key(key, attr)?;
    refuse_alpha_digit_color(key, attr)?;
    let method = attr_method_at(attr)?;
    crate::primitives::attr::refuse_unbraced_struct_literal(key, attr)?;
    if riode_vocabulary::tags::group_tag(target) {
        let literal = string_literal(attr);
        // `text:` carries the text element's grammar: `text:color="#fff"` parses through
        // `text::syntax::color`, the same parser `<text color="#fff">` uses. One grammar,
        // two tags — a container cannot drift from its own text element.
        if let Some(name) = key.strip_prefix("text:") {
            let has_grammar = literal && riode_vocabulary::text_grammar(name).is_some();
            if has_grammar {
                let primitives = primitives_path();
                return Ok(grammar_call(
                    Grammar::Text,
                    quote! { #primitives::text::syntax },
                    &plain_method(name),
                    attr,
                ));
            }
        }
        // A pair prop carries its meaning in its parentheses, not in a string: `at=(0, _)` writes
        // `_` where placement picks the axis, which is not Rust's `_`, so the grammar reads the
        // tokens whatever shape the value has. It is the one family that does not need quotes.
        if riode_vocabulary::pair(key) || riode_vocabulary::pair(&method) {
            let primitives = primitives_path();
            return Ok(grammar_call(
                Grammar::Group,
                quote! { #primitives::group::syntax },
                &method,
                attr,
            ));
        }
        // A box spacing and a gap also have a *tuple* spelling — `p=(8, 16, _, 36)` — and `_` is a
        // word the grammar reads, not Rust's. Only a tuple is diverted: `p={mine}` and `p=8` stay
        // ordinary values, so a spacing built in Rust keeps its own type errors.
        if (riode_vocabulary::tuple(key) || riode_vocabulary::tuple(&method))
            && tuple_shaped(attr)
        {
            let primitives = primitives_path();
            return Ok(grammar_call(
                Grammar::Group,
                quote! { #primitives::group::syntax },
                &method,
                attr,
            ));
        }
        // A group prop is spelled either as a literal or as a value of its own type; there is no
        // third shape. `material`, `overlay` and `effect` used to be listed here as stage arrays and
        // closures, and no schema row can ever name them — `fill` is the slot now (T5.1) — so the
        // branch that matched them was unreachable code that read like a supported spelling.
        let grammar = riode_vocabulary::group_grammar(key)
            .or_else(|| riode_vocabulary::group_grammar(&method));
        if let Some(grammar) = grammar.filter(|_| literal) {
            let primitives = primitives_path();
            return Ok(grammar_call(
                grammar,
                quote! { #primitives::group::syntax },
                &method,
                attr,
            ));
        }
    }
    // The two colour slots parse their string grammar even when the value is not a literal, and the
    // names here are the *methods*: `selection-fill=` is the spelling, `selection_fill` the row.
    let text_grammar = string_literal(attr) || method == "selection_fill" || method == "caret_fill";
    if riode_vocabulary::tags::text_tag(target) && text_grammar {
        let primitives = primitives_path();
        let grammar = riode_vocabulary::group_grammar(key).unwrap_or(Grammar::Group);
        return Ok(grammar_call(
            grammar,
            quote! { #primitives::text::syntax },
            &method,
            attr,
        ));
    }
    if riode_vocabulary::tags::image_tag(target) {
        if let Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(value),
            ..
        })) = crate::primitives::attr::attr_expr(attr)
        {
            // The row's item, not the spelling: `<img>` and `<image>` are one element, and the
            // grammar modules hang off the item (`img::fit`) rather than off the tag as typed. Naming
            // the tag here made every literal prop on `<image>` a missing module.
            let path = tag_item(target);
            let grammar = riode_vocabulary::group_grammar(key).unwrap_or(Grammar::Group);
            return Ok(property_call(grammar, path, &method, quote! { #value }));
        }
    }
    Ok(attr_value_tokens(attr))
}

// Responsibility: Rust-style keyed `for` in child position — token-level pre-pass that lowers the
// loop to the `<for>` node's own representation.

//! `for item in items key={…} { …children… }` between children, lowered to the *same* `ForNode` a
//! `<for>` tag builds: one keyed-segment representation, one per-item hook scope, one set of
//! generated keys. This is not a Rust iterator loop — it is the reactive keyed list, and the `key=`
//! clause is the item identity the list reconciles on.
//!
//! The shape is read as Rust: the pattern before `in`, then an iterator expression in a `for`-loop
//! position (`Expr::parse_without_eager_brace`, so a struct literal's braces are not the body's),
//! then the body. `key=` is the one word Rust does not have, and it is read exactly as the tag form
//! reads it — a top-level `key` followed by `=` and then a closure, a `.chain`, `_`, or a path.

use super::flow_util;
use super::for_node::{self, ForKey, ForNode};
use proc_macro2::{Delimiter, TokenStream as TokenStream2, TokenTree};
use syn::parse::Parser;

/// Extracts child-position `for` loops, replacing each with the placeholder `<for>` uses.
pub(crate) fn extract(tokens: TokenStream2, out_nodes: &mut Vec<ForNode>) -> TokenStream2 {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::with_capacity(toks.len());
    let mut in_tag = false;
    let mut i = 0;
    while i < toks.len() {
        if let TokenTree::Punct(punct) = &toks[i] {
            match punct.as_char() {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ => {}
            }
        }
        let opens_a_loop = !in_tag && matches!(&toks[i], TokenTree::Ident(word) if word == "for");
        if opens_a_loop {
            match chain(&toks, i) {
                Ok(Some((mut node, next))) => {
                    // The scope id is this list's index: the generated keys carry it, so two loops
                    // never share an identity.
                    node.scope_id = out_nodes.len();
                    out_nodes.push(node);
                    out.push(flow_util::placeholder("for", out_nodes.len() - 1));
                    i = next;
                    continue;
                }
                Ok(None) => {}
                Err(error) => {
                    out.extend(error.to_compile_error());
                    return out.into_iter().collect();
                }
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out.into_iter().collect()
}

/// One loop and where the token cursor stops, or `None` when the shape is not this grammar.
fn chain(toks: &[TokenTree], start: usize) -> syn::Result<Option<(ForNode, usize)>> {
    let from = start + 1;
    let Some(in_at) = flow_util::find_ident_depth0(&toks[from..], "in") else {
        return Ok(None);
    };
    let pattern: TokenStream2 = toks[from..from + in_at].iter().cloned().collect();
    let (index, item) = for_node::parse_pattern(pattern)?;
    let rest = &toks[from + in_at + 1..];
    let (items_tokens, key, body, at) = match key_clause(rest)? {
        Some((items, key, body, at)) => (items, key, body, at),
        None => match derived_body(rest)? {
            Some((items, body, at)) => (items, ForKey::Default, body, at),
            None => return Ok(None),
        },
    };
    let items: syn::Expr = syn::parse2(items_tokens)?;
    Ok(Some((
        ForNode {
            scope_id: 0,
            index,
            item,
            items,
            key,
            body,
        },
        from + in_at + 1 + at,
    )))
}

/// `items key=VALUE { body }` — the clause Rust does not have, read the way `<for>` reads it.
#[allow(clippy::type_complexity)]
fn key_clause(
    rest: &[TokenTree],
) -> syn::Result<Option<(TokenStream2, ForKey, TokenStream2, usize)>> {
    let mut split = rest.len();
    for at in 0..rest.len().saturating_sub(1) {
        if matches!(&rest[at], TokenTree::Ident(_)) && for_node::is_single_eq(rest, at + 1) {
            if !matches!(&rest[at], TokenTree::Ident(word) if word == "key") {
                return Err(syn::Error::new(
                    rest[at].span(),
                    "view!: a `for` takes only `key=` after the items — it contributes rows, not a \
                     node, so style the parent `<col>` instead",
                ));
            }
            split = at;
            break;
        }
    }
    if split == rest.len() {
        return Ok(None);
    }
    let value = rest.get(split + 2).ok_or_else(|| {
        syn::Error::new(
            rest[split].span(),
            "view!: `key=` takes a function of each item — `key={|item| item.id}`, `key={.id}`, or `key=_`",
        )
    })?;
    let key = match value {
        TokenTree::Ident(word) if word == "_" => ForKey::Index,
        TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
            for_node::parse_key(group.stream())?
        }
        _ => {
            return Err(syn::Error::new(
                value.span(),
                "view!: `key=` takes `{…}` — a closure, a `.chain`, or `_`",
            ));
        }
    };
    let Some(TokenTree::Group(body)) = rest.get(split + 3) else {
        return Err(syn::Error::new(
            rest[split].span(),
            "view!: a `for` body is child content — write it in braces, `{ <text>\"x\"</text> }`",
        ));
    };
    if body.delimiter() != Delimiter::Brace {
        return Err(syn::Error::new(
            body.span(),
            "view!: a `for` body is `{ … }`, not a parenthesised or bracketed expression",
        ));
    }
    let items: TokenStream2 = rest[..split].iter().cloned().collect();
    if items.is_empty() {
        return Err(syn::Error::new(
            rest[split].span(),
            "view!: a `for` needs an items expression before `key=`",
        ));
    }
    Ok(Some((items, key, body.stream(), split + 4)))
}

/// `items { body }` — the body is the first brace group whose prefix is an iterator expression.
fn derived_body(rest: &[TokenTree]) -> syn::Result<Option<(TokenStream2, TokenStream2, usize)>> {
    for (at, token) in rest.iter().enumerate() {
        let TokenTree::Group(group) = token else {
            continue;
        };
        if group.delimiter() != Delimiter::Brace {
            continue;
        }
        let items: TokenStream2 = rest[..at].iter().cloned().collect();
        if items.is_empty() {
            continue;
        }
        let parser = syn::Expr::parse_without_eager_brace;
        if Parser::parse2(parser, items.clone()).is_ok() {
            return Ok(Some((items, group.stream(), at + 1)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod child_for_tests {
    use super::*;
    use quote::quote;

    fn extract(tokens: TokenStream2) -> (TokenStream2, Vec<ForNode>) {
        let mut nodes = Vec::new();
        let lowered = super::extract(tokens, &mut nodes);
        (lowered, nodes)
    }

    /// A loop becomes the `<for>` node and leaves its placeholder: one keyed representation.
    #[test]
    fn a_loop_becomes_the_for_node() {
        let (lowered, nodes) = extract(quote! {
            <col>
                for item in rows.get() key={|item| item.id} {
                    <text>"row"</text>
                }
            </col>
        });
        assert_eq!(nodes.len(), 1, "one loop, one node");
        assert!(matches!(nodes[0].key, ForKey::Closure(_)), "the key is a closure");
        assert!(nodes[0].index.is_none(), "a bare pattern binds the item");
        assert!(lowered.to_string().contains("__riode_for_0"), "{lowered}");
    }

    /// `(i, item)` binds the index, and a loop with no `key=` takes the index default the tag takes.
    #[test]
    fn an_index_pattern_and_a_default_key_parse() {
        let (_, nodes) = extract(quote! {
            for (i, item) in rows { <text>"row"</text> }
        });
        assert!(nodes[0].index.is_some(), "the index is bound");
        assert!(matches!(nodes[0].key, ForKey::Default));
    }

    /// `.chain` shorthand and `key=_` are the tag's spellings, read by the same parser.
    #[test]
    fn the_key_shorthands_are_the_tags() {
        let (_, nodes) = extract(quote! { for x in rows key={.id} { <text>"x"</text> } });
        assert!(matches!(nodes[0].key, ForKey::DotChain(_)));
        let (_, nodes) = extract(quote! { for x in rows key=_ { <text>"x"</text> } });
        assert!(matches!(nodes[0].key, ForKey::Index));
    }

    /// A struct literal's braces are a condition's, not the body's.
    #[test]
    fn a_brace_in_the_items_expression_is_not_the_body() {
        let (_, nodes) = extract(quote! {
            for x in rows.iter().filter(|r| { r.visible() }) { <text>"x"</text> }
        });
        assert!(
            nodes[0].body.to_string().contains('x'),
            "the body is the text, not the closure"
        );
    }

    /// A word that is not a loop is left to `riode-rsx`.
    #[test]
    fn a_word_that_is_not_a_loop_is_left_alone() {
        let (lowered, nodes) = extract(quote! { for });
        assert!(nodes.is_empty());
        assert_eq!(lowered.to_string(), "for");
    }
}

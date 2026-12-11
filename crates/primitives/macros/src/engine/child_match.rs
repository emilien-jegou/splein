// Responsibility: Rust-style `match` in child position — token-level pre-pass that lowers the arms
// to the `<match>` node's own representation.

//! `match scrutinee { PAT [if GUARD] => { …children… }, … }` between children, lowered to the *same*
//! `MatchNode` a `<match>` tag with `<case>` arms builds — one runtime representation, one set of
//! arms, and Rust checks the patterns because it is Rust's `match` that expands.
//!
//! The scrutinee is read the way `child_if.rs` reads a condition: a brace body is the first brace
//! group whose prefix parses as an expression in a scrutinee position
//! (`Expr::parse_without_eager_brace`), which is what keeps a closure's braces inside the scrutinee.
//! Inside an arm the header ends at the top-level `=>` — groups are single tokens, so a pattern's
//! `Point { x }` braces are opaque — and a guard's `if` is found by depth-0 ident, the same split
//! `<case>` arms already use: `if` cannot bind in a pattern, so it is unambiguous there.

use super::flow_util;
use super::match_node::{MatchArm, MatchNode};
use proc_macro2::{Delimiter, Spacing, TokenStream as TokenStream2, TokenTree};
use syn::parse::Parser;

/// Extracts child-position `match` expressions, replacing each with the placeholder `<match>` uses.
///
/// Only a bare `match` between elements is ours: inside an opening tag the word is not a child, and
/// inside a group this pass never looks.
pub(crate) fn extract(tokens: TokenStream2, out_nodes: &mut Vec<MatchNode>) -> TokenStream2 {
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
        let opens_a_match =
            !in_tag && matches!(&toks[i], TokenTree::Ident(word) if word == "match");
        if opens_a_match {
            match chain(&toks, i) {
                Ok(Some((node, next))) => {
                    out_nodes.push(node);
                    out.push(flow_util::placeholder("match", out_nodes.len() - 1));
                    i = next;
                    continue;
                }
                // A word that happens to be `match` in a place this pass does not own.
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

/// One `match` expression and where the token cursor stops, or `None` when the shape is not this
/// grammar after all.
fn chain(toks: &[TokenTree], start: usize) -> syn::Result<Option<(MatchNode, usize)>> {
    let Some((scrut, arms, at)) = header(toks, start + 1)? else {
        return Ok(None);
    };
    Ok(Some((MatchNode { scrut, arms }, at)))
}

/// The scrutinee and its arm list: the first brace group whose prefix is a scrutinee expression.
fn header(
    toks: &[TokenTree],
    from: usize,
) -> syn::Result<Option<(syn::Expr, Vec<MatchArm>, usize)>> {
    for (at, token) in toks.iter().enumerate().skip(from) {
        let TokenTree::Group(group) = token else {
            continue;
        };
        if group.delimiter() != Delimiter::Brace {
            continue;
        }
        let prefix: TokenStream2 = toks[from..at].iter().cloned().collect();
        if prefix.is_empty() {
            continue;
        }
        let parser = syn::Expr::parse_without_eager_brace;
        let Ok(scrut) = Parser::parse2(parser, prefix) else {
            continue;
        };
        let arms = arms(group.stream())?;
        return Ok(Some((scrut, arms, at + 1)));
    }
    Ok(None)
}

/// The arm list: `PAT [if GUARD] => { …children… }` repeated, commas optional.
fn arms(block: TokenStream2) -> syn::Result<Vec<MatchArm>> {
    let toks: Vec<TokenTree> = block.into_iter().collect();
    let mut arms: Vec<MatchArm> = Vec::new();
    let mut at = 0;
    while at < toks.len() {
        let Some(arrow) = find_arrow(&toks, at) else {
            return Err(syn::Error::new(
                toks[at].span(),
                "view!: a `match` arm needs `=>` and a `{ … }` body",
            ));
        };
        let (pat, guard) = pattern(&toks[at..arrow])?;
        let Some(TokenTree::Group(body)) = toks.get(arrow + 2) else {
            return Err(syn::Error::new(
                toks[arrow].span(),
                "view!: a `match` arm's body is child content — write it in braces, `=> { <text>\"x\"</text> }`",
            ));
        };
        if body.delimiter() != Delimiter::Brace {
            return Err(syn::Error::new(
                body.span(),
                "view!: a `match` arm's body is `{ … }`, not a parenthesised or bracketed expression",
            ));
        }
        arms.push(MatchArm {
            pat,
            guard,
            body: body.stream(),
        });
        at = arrow + 3;
        // A comma between arms is optional, as it is in Rust after a block body.
        if matches!(toks.get(at), Some(TokenTree::Punct(punct)) if punct.as_char() == ',') {
            at += 1;
        }
    }
    if arms.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: a `match` needs at least one arm — `_ => { … }`",
        ));
    }
    Ok(arms)
}

/// The `=` `>` pair that ends an arm's header, at this level only.
fn find_arrow(toks: &[TokenTree], from: usize) -> Option<usize> {
    let mut at = from;
    while at + 1 < toks.len() {
        if let (TokenTree::Punct(equal), TokenTree::Punct(arrow)) = (&toks[at], &toks[at + 1]) {
            if equal.as_char() == '=' && equal.spacing() == Spacing::Joint && arrow.as_char() == '>' {
                return Some(at);
            }
        }
        at += 1;
    }
    None
}

/// `PAT` or `PAT if GUARD`, split at a depth-0 `if` — `if` cannot bind in a pattern.
fn pattern(header: &[TokenTree]) -> syn::Result<(syn::Pat, Option<syn::Expr>)> {
    let (pat_toks, guard) = match flow_util::find_ident_depth0(header, "if") {
        Some(at) => {
            let guard: TokenStream2 = header[at + 1..].iter().cloned().collect();
            if guard.is_empty() {
                return Err(syn::Error::new(
                    header[at].span(),
                    "view!: `PAT if …` needs a guard expression",
                ));
            }
            (&header[..at], Some(syn::parse2::<syn::Expr>(guard)?))
        }
        None => (header, None),
    };
    if pat_toks.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: a `match` arm needs a pattern — `Status::Loading => { … }` or `_ => { … }`",
        ));
    }
    let tokens: TokenStream2 = pat_toks.iter().cloned().collect();
    let pat = syn::Pat::parse_multi_with_leading_vert.parse2(tokens)?;
    Ok((pat, guard))
}

#[cfg(test)]
mod child_match_tests {
    use super::*;
    use quote::quote;

    fn extract(tokens: TokenStream2) -> (TokenStream2, Vec<MatchNode>) {
        let mut nodes = Vec::new();
        let lowered = super::extract(tokens, &mut nodes);
        (lowered, nodes)
    }

    /// A match becomes the `<match>` node with Rust's own arms, and leaves the placeholder behind.
    #[test]
    fn a_match_becomes_the_match_node() {
        let (lowered, nodes) = extract(quote! {
            <col>
                match status.get() {
                    Status::Loading => { <text>"…"</text> }
                    Status::Ready => { <text>"ready"</text> <text>"!"</text> }
                    _ => { }
                }
            </col>
        });
        assert_eq!(nodes.len(), 1, "one match, one node");
        assert_eq!(nodes[0].arms.len(), 3, "three arms");
        assert!(lowered.to_string().contains("__riode_match_0"), "{lowered}");
    }

    /// A guard is the arm's, not a child-level `if`, and `|` alternatives are one pattern.
    #[test]
    fn guards_alternatives_and_commas_parse() {
        let (_, nodes) = extract(quote! {
            match count.get() {
                0 => { <text>"none"</text> },
                n if n > 5 => { <text>"many"</text> }
                A | B => { <text>"either"</text> }
            }
        });
        assert_eq!(nodes[0].arms.len(), 3);
        assert!(nodes[0].arms[1].guard.is_some(), "the guard is kept");
    }

    /// A closure's braces belong to the scrutinee; the arm list is the next brace group.
    #[test]
    fn a_closure_in_the_scrutinee_does_not_swallow_the_arms() {
        let (_, nodes) = extract(quote! {
            match items.iter().map(|x| { x.id() }).max() {
                Some(_) => { <text>"one"</text> }
                None => { <text>"none"</text> }
            }
        });
        assert_eq!(nodes[0].arms.len(), 2, "both arms found");
    }

    /// A malformed arm is a `view!:` error at its own token — the missing `=>`, and a body that is
    /// not a brace block.
    #[test]
    fn a_malformed_arm_names_its_own_fault() {
        let (lowered, _) = extract(quote! { match x { 0 { } } });
        let text = lowered.to_string();
        assert!(text.contains("compile_error"), "{text}");
        assert!(text.contains("needs `=>`"), "{text}");

        let (lowered, _) = extract(quote! { match x { 0 => (1) } });
        let text = lowered.to_string();
        assert!(text.contains("not a parenthesised"), "{text}");
    }

    /// A bare `match` inside an opening tag is not a child expression.
    #[test]
    fn a_match_inside_a_tag_is_left_alone() {
        let (lowered, nodes) = extract(quote! { <g if @flag { fill="red" } /> });
        assert!(nodes.is_empty());
        assert!(lowered.to_string().contains("fill"), "{lowered}");
    }
}

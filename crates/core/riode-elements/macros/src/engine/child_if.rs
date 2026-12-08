// Responsibility: Rust-style `if` in child position — token-level pre-pass that lowers the chain to
// the `<if>` node's own representation.

//! `if cond { …children… } else if cond { … } else { … }` between children, lowered to the *same*
//! `IfNode` an `<if>` tag builds, so the two spellings have one runtime representation
//! (`ChildSegment::Dynamic`) and one presence contract — never two systems.
//!
//! The shape is Rust's, and it is read as Rust. A chain is a condition, a brace body, and then any
//! number of `else if` / `else`. The condition is whatever
//! [`syn::Expr::parse_without_eager_brace`] accepts — the function rustc itself uses in a `while` or
//! `match` scrutinee position, so `let Some(x) = it.get()` is a condition and an unbraced struct
//! literal is not (its braces would be the body's). The body is the first brace group after a
//! condition that parses, which is the same rule rustc applies, and `else` association is the
//! grammar's answer rather than a scanner's.

use super::flow_util;
use super::if_node::{IfNode, IfPresence};
use proc_macro2::{Delimiter, TokenStream as TokenStream2, TokenTree};

/// Extracts child-position `if` chains, replacing each with the placeholder `<if>` uses.
///
/// Only a bare `if` *between* elements is ours: inside an opening tag the word belongs to the
/// property grammar (`if @selected { fill=… }`), which is recognised by the `@` that follows it, and
/// inside a Rust block or a child expression the braces make it a group this pass never opens.
pub(crate) fn extract(tokens: TokenStream2, out_nodes: &mut Vec<IfNode>) -> TokenStream2 {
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
        let opens_a_chain = !in_tag
            && !followed_by_at(&toks, i + 1)
            && matches!(&toks[i], TokenTree::Ident(word) if word == "if");
        if opens_a_chain {
            match chain(&toks, i) {
                Ok(Some((node, next))) => {
                    out_nodes.push(node);
                    out.push(flow_util::placeholder("if", out_nodes.len() - 1));
                    i = next;
                    continue;
                }
                // Not this grammar after all — a word that happens to be `if` in a place this pass
                // does not own. Leave it to rstml rather than inventing a claim about it.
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

/// One `if … [else if …]* [else …]` chain, and where the token cursor stops.
fn chain(toks: &[TokenTree], start: usize) -> syn::Result<Option<(IfNode, usize)>> {
    let Some((cond, then_body, mut at)) = header(toks, start + 1) else {
        return Ok(None);
    };
    let mut elifs = Vec::new();
    let mut else_body = None;
    while let Some(TokenTree::Ident(word)) = toks.get(at) {
        if word != "else" {
            break;
        }
        at += 1;
        match toks.get(at) {
            Some(TokenTree::Ident(word)) if word == "if" => {
                let Some((cond, body, next)) = header(toks, at + 1) else {
                    return Err(syn::Error::new(
                        toks[at].span(),
                        "view!: `else if` needs a condition and a `{ … }` body",
                    ));
                };
                elifs.push((cond, body));
                at = next;
            }
            Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Brace => {
                else_body = Some(group.stream());
                at += 1;
            }
            _ => {
                // A trailing `else` has no token to point at, so the error points at the word.
                let span = toks.get(at).map_or_else(|| toks[at - 1].span(), TokenTree::span);
                return Err(syn::Error::new(
                    span,
                    "view!: `else` needs a `{ … }` body or another `if`",
                ));
            }
        }
    }
    Ok(Some((
        IfNode {
            cond,
            // The tag form's `presence` attribute has no spelling here: a bare chain is the default
            // contract, and an author who needs `pop` writes the `<if presence="pop">` tag.
            presence: IfPresence::Wait,
            then_body,
            elifs,
            else_body,
        },
        at,
    )))
}

/// The condition and body starting at `from`: the first brace group whose prefix is a condition.
fn header(toks: &[TokenTree], from: usize) -> Option<(syn::Expr, TokenStream2, usize)> {
    for (at, token) in toks.iter().enumerate().skip(from) {
        let TokenTree::Group(group) = token else {
            continue;
        };
        if group.delimiter() != Delimiter::Brace {
            continue;
        }
        let condition: TokenStream2 = toks[from..at].iter().cloned().collect();
        if condition.is_empty() {
            // A leading brace is a block *condition* (`if { … } { … }`), not an empty one.
            continue;
        }
        let parser = syn::Expr::parse_without_eager_brace;
        if let Ok(cond) = syn::parse::Parser::parse2(parser, condition) {
            return Some((cond, group.stream(), at + 1));
        }
    }
    None
}

/// Whether the token after an `if` is the `@` that marks the opening-tag property form.
fn followed_by_at(toks: &[TokenTree], at: usize) -> bool {
    matches!(toks.get(at), Some(TokenTree::Punct(punct)) if punct.as_char() == '@')
}

#[cfg(test)]
mod child_if_tests {
    use super::*;
    use quote::{quote, ToTokens};

    fn extract(tokens: TokenStream2) -> (TokenStream2, Vec<IfNode>) {
        let mut nodes = Vec::new();
        let lowered = super::extract(tokens, &mut nodes);
        (lowered, nodes)
    }

    /// A chain lowers to the `<if>` node and leaves a placeholder where it stood, which is the whole
    /// contract: one representation, two spellings.
    #[test]
    fn a_chain_becomes_the_if_node_and_a_placeholder() {
        let (lowered, nodes) = extract(quote! {
            <g>
                <text>"before"</text>
                if open.get() { <text>"open"</text> } else { <text>"shut"</text> }
            </g>
        });
        assert_eq!(nodes.len(), 1, "one chain, one node");
        assert!(nodes[0].else_body.is_some(), "the else body is kept");
        assert!(lowered.to_string().contains("__riode_if_0"), "{lowered}");
    }

    #[test]
    fn else_if_chain_and_empty_bodies_parse() {
        let (_, nodes) = extract(quote! {
            if a { } else if b { <text>"b"</text> } else if c { } else { }
        });
        assert_eq!(nodes[0].elifs.len(), 2, "both else-ifs are branches");
        assert!(nodes[0].then_body.is_empty(), "an empty body is a body");
        assert!(nodes[0].else_body.as_ref().is_some_and(|b| b.is_empty()));
    }

    /// The condition grammar is rustc's: a block condition, a `let` condition and a closure body
    /// whose braces are *not* the body all resolve to the right brace.
    #[test]
    fn the_body_is_the_first_brace_after_a_real_condition() {
        let (_, nodes) = extract(quote! {
            if { let half = value / 2; half > 1 } { <text>"block"</text> }
        });
        assert!(
            nodes[0].cond.to_token_stream().to_string().contains("half"),
            "a block condition is the condition"
        );

        let (_, nodes) = extract(quote! {
            if let Some(item) = list.first() { <text>"bound"</text> }
        });
        assert_eq!(nodes.len(), 1, "a `let` condition is a condition");

        let (_, nodes) = extract(quote! {
            if items.iter().any(|x| { x.ready() }) { <text>"any"</text> }
        });
        assert!(
            nodes[0].then_body.to_string().contains("any"),
            "the closure's braces are the condition's, not the body's"
        );
    }

    /// The opening-tag property form is `if @name { prop=value }`, and the `@` is what says so.
    #[test]
    fn a_property_condition_is_not_a_child_chain() {
        let (lowered, nodes) = extract(quote! {
            <g if @selected { fill="red" } />
        });
        assert!(nodes.is_empty(), "left to the property grammar");
        assert!(lowered.to_string().contains("@ selected"), "{lowered}");
    }

    /// A malformed chain is a `view!:` error at its own token, not an opaque parser failure and not
    /// text: the message names the construct that is wrong.
    #[test]
    fn a_malformed_chain_names_its_own_fault() {
        let (lowered, nodes) = extract(quote! { if a { } else if });
        assert!(nodes.is_empty(), "nothing is built from a malformed chain");
        let text = lowered.to_string();
        assert!(text.contains("compile_error"), "{text}");
        assert!(text.contains("`else if` needs a condition"), "{text}");

        let (lowered, nodes) = extract(quote! { if a { } else });
        assert!(nodes.is_empty());
        let text = lowered.to_string();
        assert!(text.contains("`else` needs a `{ … }` body"), "{text}");
    }

    /// No body, no chain: the tokens stay as written for rstml to report.
    #[test]
    fn a_word_that_is_not_a_chain_is_left_alone() {
        let (lowered, nodes) = extract(quote! { if });
        assert!(nodes.is_empty());
        assert_eq!(lowered.to_string(), "if");
    }
}

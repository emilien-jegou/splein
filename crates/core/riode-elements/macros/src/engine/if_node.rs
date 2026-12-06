// Responsibility: The `<if>` control-flow node — token-level pre-pass and branch expansion.
//
// The header takes a trailing presence attribute: `<if cond presence>`,
// `presence="wait"`, or `presence="pop"`, deciding how a removal under this
// control composes with the leaver's exit (wait: reflow after the exit lands;
// pop: reflow immediately, the leaver animates out of flow).

use crate::engine::flow_util;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::if_branches::split_branches;
use crate::engine::children::expand_children_vec;

/// The parsed presence mode of an `<if>` header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum IfPresence {
    /// The engine default: exit fully, then reflow.
    #[default]
    Wait,
    /// Reflow immediately; the leaver animates out of flow.
    Pop,
}

/// One extracted `<if>` node: condition + raw RSX bodies per segment.
pub(crate) struct IfNode {
    pub cond: syn::Expr,
    pub presence: IfPresence,
    pub then_body: TokenStream2,
    pub elifs: Vec<(syn::Expr, TokenStream2)>,
    pub else_body: Option<TokenStream2>,
}

/// Extracts top-level `<if>…</if>` ranges, replacing each with a placeholder.
/// Mirrors [`crate::for_node::extract`]; bodies re-enter expansion on splice.
pub(crate) fn extract(tokens: TokenStream2, out_nodes: &mut Vec<IfNode>) -> TokenStream2 {
    let toks: Vec<proc_macro2::TokenTree> = tokens.into_iter().collect();
    let mut out: Vec<proc_macro2::TokenTree> = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if flow_util::is_open(&toks, i, "if") {
            let start = i;
            let prov = flow_util::find_header_end(&toks, start);
            let from = prov.map(|h| h + 1).unwrap_or(start + 2);
            let Some((body_end, close_end)) = flow_util::find_close(&toks, from, "if") else {
                out.extend(toks[start..].iter().cloned());
                break;
            };
            let header_end = flow_util::refine_header_end(&toks, start, body_end, prov, |slice| {
                parse_header_shape(slice).is_ok()
            });
            let Some(header_end) = header_end else {
                out.extend(toks[start..].iter().cloned());
                break;
            };
            let header: Vec<_> = toks[start..=header_end].to_vec();
            let body: TokenStream2 = toks[header_end + 1..body_end].iter().cloned().collect();
            match parse(&header, body) {
                Ok(node) => {
                    let n = out_nodes.len();
                    out_nodes.push(node);
                    out.push(flow_util::placeholder("if", n));
                }
                Err(e) => {
                    out.extend(e.to_compile_error());
                }
            }
            i = close_end + 1;
        } else {
            out.push(toks[i].clone());
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn parse(header: &[proc_macro2::TokenTree], body: TokenStream2) -> syn::Result<IfNode> {
    let ((cond, presence), (then_body, elifs, else_body)) =
        (parse_header_shape(header)?, split_branches(body)?);
    Ok(IfNode {
        cond,
        presence,
        then_body,
        elifs,
        else_body,
    })
}

/// Strips a trailing presence attribute off the header tokens: `presence`
/// (bare, = wait) or `presence = "wait" | "pop"`. Returns the remaining
/// condition tokens and the mode. Anything else is passed through untouched.
fn split_presence(
    toks: &[proc_macro2::TokenTree],
) -> syn::Result<(Vec<proc_macro2::TokenTree>, IfPresence)> {
    let string_value = |t: &proc_macro2::TokenTree| -> Option<String> {
        match t {
            proc_macro2::TokenTree::Literal(l) => {
                let s = l.to_string();
                s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(String::from)
            }
            _ => None,
        }
    };
    // `<if cond presence>`: last token is the bare ident.
    if let Some(proc_macro2::TokenTree::Ident(id)) = toks.last() {
        if id == "presence" {
            return Ok((toks[..toks.len() - 1].to_vec(), IfPresence::Wait));
        }
    }
    // `<if cond presence="pop">`: literal, `=`, ident, from the end.
    if toks.len() >= 3 {
        if let (Some(v), Some(proc_macro2::TokenTree::Punct(p)), Some(proc_macro2::TokenTree::Ident(id))) =
            (toks.last(), toks.get(toks.len() - 2), toks.get(toks.len() - 3))
        {
            if p.as_char() == '=' && id == "presence" {
                if let Some(mode) = match string_value(v).as_deref() {
                    Some("wait") => Some(IfPresence::Wait),
                    Some("pop") => Some(IfPresence::Pop),
                    _ => None,
                } {
                    return Ok((toks[..toks.len() - 3].to_vec(), mode));
                }
                // A `presence=` word that is not wait/pop: refuse loudly rather
                // than parsing the rest as an expression.
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "view!: `<if presence=…>` takes \"wait\" or \"pop\"",
                ));
            }
        }
    }
    Ok((toks.to_vec(), IfPresence::default()))
}

/// Validates/shapes an `<if COND>` header: everything between `if` and `>` is
/// one Rust expression, optionally followed by a trailing presence attribute.
/// Split from [`parse`] so backtracking can probe candidates without bodies.
fn parse_header_shape(header: &[proc_macro2::TokenTree]) -> syn::Result<(syn::Expr, IfPresence)> {
    // Header is `<if COND presence?>`: everything between `if` and `>` up to
    // the presence word is a Rust expr.
    let (cond_toks, presence) = split_presence(&header[2..header.len() - 1])?;
    let cond_ts: TokenStream2 = cond_toks.into_iter().collect();
    if cond_ts.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: `<if>` needs a condition — `<if score.get() >= 90>`",
        ));
    }
    Ok((syn::parse2(cond_ts)?, presence))
}

#[cfg(test)]
mod presence_header_tests {
    use super::{parse_header_shape, IfPresence};
    use quote::quote;

    fn shape(ts: proc_macro2::TokenStream) -> (syn::Expr, IfPresence) {
        let toks: Vec<proc_macro2::TokenTree> = ts.into_iter().collect();
        parse_header_shape(&toks).expect("header parses")
    }

    #[test]
    fn a_bare_presence_word_is_wait() {
        let (_, presence) = shape(quote! { open.get() presence > });
        assert_eq!(presence, IfPresence::Wait);
    }

    #[test]
    fn presence_pop_parses_and_wait_spelled_out() {
        let (_, pop) = shape(quote! { open.get() presence = "pop" > });
        assert_eq!(pop, IfPresence::Pop);
        let (_, wait) = shape(quote! { open.get() presence = "wait" > });
        assert_eq!(wait, IfPresence::Wait);
    }

    #[test]
    fn a_header_without_presence_is_the_default_and_still_one_expr() {
        let (_, presence) = shape(quote! { open.get() > });
        assert_eq!(presence, IfPresence::Wait);
        let (cond, _) = shape(quote! { open.get() > });
        assert!(quote! { #cond }.to_string().contains("get"), "the condition survives without the attr");
    }

    #[test]
    fn an_unknown_presence_value_is_rejected() {
        let toks: Vec<proc_macro2::TokenTree> = quote! { open.get() presence = "maybe" > }.into_iter().collect();
        assert!(parse_header_shape(&toks).is_err(), "\"maybe\" is not a mode");
    }
}

pub(crate) fn expand(node: &IfNode) -> syn::Result<TokenStream2> {
    let cond = &node.cond;
    let mode = match node.presence {
        IfPresence::Wait => quote! { ::riode::__contract::PresenceMode::Wait },
        IfPresence::Pop => quote! { ::riode::__contract::PresenceMode::Pop },
    };
    // Every branch child rides in the presence transport so the engine mounts
    // it under this control tag's removal contract.
    let wrap = |body| {
        quote! { ::riode::__contract::flatten_segments(&{ #body }).into_iter().map(|e| ::riode::__contract::presence_wrap(e, #mode)).collect::<::std::vec::Vec<_>>() }
    };
    let then_v = wrap(expand_children_vec(node.then_body.clone())?);
    let mut out = quote! { if #cond { #then_v } };
    for (c, b) in &node.elifs {
        let v = wrap(expand_children_vec(b.clone())?);
        out = quote! { #out else if #c { #v } };
    }
    if let Some(e) = &node.else_body {
        let v = wrap(expand_children_vec(e.clone())?);
        out = quote! { #out else { #v } };
    } else {
        out = quote! { #out else { ::std::vec![] } };
    }
    Ok(quote! {
        ::riode::__contract::ChildSegment::Dynamic(::std::rc::Rc::new(move || #out))
    })
}

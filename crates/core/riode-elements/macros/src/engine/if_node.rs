// Responsibility: The `<if>` control-flow node — token-level pre-pass and branch expansion.
//
// The header takes a trailing presence attribute: `<if cond presence>`,
// `presence="wait"`, or `presence="pop"`, deciding how a removal under this
// control composes with the leaver's exit (wait: reflow after the exit lands;
// pop: reflow immediately, the leaver animates out of flow).

use crate::engine::flow_util;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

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
            (toks.get(toks.len() - 1), toks.get(toks.len() - 2), toks.get(toks.len() - 3))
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

/// Splits an `<if>` body into then + `<else …>…</else>` ranges.
/// Nested `<if>` ranges are opaque (depth-tallied, like [`flow_util::find_close`]).
///
/// Shape: `THEN (<else>SEG</else> | <else if C>SEG</else>)*` — ranges tile the
/// body exactly; content stranded between `</else>` and the next `<else>` (or
/// `</if>`) is an error, as are `<else if>` after `<else>` and double `<else>`.
type ElseIfBranch = (syn::Expr, TokenStream2);
type SplitBranches = (TokenStream2, Vec<ElseIfBranch>, Option<TokenStream2>);

fn find_else_opens(toks: &[proc_macro2::TokenTree]) -> Vec<usize> {
    let mut opens: Vec<usize> = Vec::new();
    let mut depth = 0i32;
    let mut j = 0;
    while j < toks.len() {
        if flow_util::is_open(toks, j, "if") {
            depth += 1;
            j += 1;
            continue;
        }
        if flow_util::is_close(toks, j, "if") {
            depth -= 1;
            j += 1;
            continue;
        }
        if depth == 0
            && matches!(toks.get(j), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '<')
            && matches!(toks.get(j + 1), Some(proc_macro2::TokenTree::Ident(id)) if id == "else")
            && !matches!(toks.get(j + 2), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '/')
        {
            opens.push(j);
        }
        j += 1;
    }
    opens
}

type ElseBranches = (Vec<(syn::Expr, TokenStream2)>, Option<TokenStream2>);

fn parse_else_branches(
    toks: &[proc_macro2::TokenTree],
    opens: &[usize],
) -> syn::Result<ElseBranches> {
    let mut elifs = Vec::new();
    let mut else_body = None;
    let mut seen_else = false;
    for (idx, open) in opens.iter().enumerate() {
        let open = *open;
        // Open shape: `<else>` or `<else if COND>`.
        let kind = if matches!(toks.get(open + 2), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '>')
        {
            1u8
        } else if matches!(toks.get(open + 2), Some(proc_macro2::TokenTree::Ident(id)) if id == "if")
        {
            0u8
        } else {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "view!: `<if>` children are `<else if …>…</else>` or `<else>…</else>`, not `<else …>`",
            ));
        };
        // Segment bound: next else-open, else end of body.
        let bound = opens.get(idx + 1).copied().unwrap_or(toks.len());
        // Segment starts after the open tag: `<else>` is 3 tokens; elif
        // conditions backtrack to the longest fully-parsing expr.
        let seg_start = if kind == 1 {
            open + 3
        } else {
            elif_cond_end(toks, open + 3, bound)
                .map(|gt| gt + 1)
                .ok_or_else(|| {
                    syn::Error::new(
                        proc_macro2::Span::call_site(),
                        "view!: `<else if …>` needs a condition and closing `>` — `<else if score.get() >= 60>`",
                    )
                })?
        };
        // Balanced `</else>` from the segment start (nested `<if>` elses tally).
        let Some((seg_lt, close_gt)) = flow_util::find_close(toks, seg_start, "else") else {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "view!: `<else…>` needs a matching `</else>`",
            ));
        };
        if seg_lt >= bound {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "view!: `<else…>` needs its `</else>` before the next `<else>`",
            ));
        }
        // Close tag is bare `</else>`: `<`, `/`, `else`, `>` exactly.
        if !matches!(toks.get(close_gt.saturating_sub(1)), Some(proc_macro2::TokenTree::Ident(id)) if id == "else")
        {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "view!: `</else>` takes no attributes",
            ));
        }
        let seg: TokenStream2 = toks[seg_start..seg_lt].iter().cloned().collect();
        if kind == 1 {
            if seen_else {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "view!: `<if>` takes at most one `<else>`, last",
                ));
            }
            seen_else = true;
            else_body = Some(seg);
        } else {
            if seen_else {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "view!: `<else if …>` after `<else>` — move it before",
                ));
            }
            let cond_ts: TokenStream2 = toks[open + 3..seg_start - 1].iter().cloned().collect();
            if cond_ts.is_empty() {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "view!: `<else if>` needs a condition — `<else if score.get() >= 60>`",
                ));
            }
            let cond: syn::Expr = syn::parse2(cond_ts)?;
            elifs.push((cond, seg));
        }
        // Ranges tile: `</else>` must reach the next `<else>` (or body end).
        if close_gt + 1 != bound {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "view!: content between `</else>` and the next `<else>` is not allowed — move it inside a branch",
            ));
        }
    }
    Ok((elifs, else_body))
}

fn split_branches(body: TokenStream2) -> syn::Result<SplitBranches> {
    let toks: Vec<proc_macro2::TokenTree> = body.into_iter().collect();
    let opens = find_else_opens(&toks);
    let then_body: TokenStream2 = toks[..opens.first().copied().unwrap_or(toks.len())]
        .iter()
        .cloned()
        .collect();
    let (elifs, else_body) = parse_else_branches(&toks, &opens)?;
    Ok((then_body, elifs, else_body))
}

/// End (index of closing `>`) of an `<else if COND>`: the last bare-`>`
/// before `bound` whose `cond_start..=cand` parses as one expression.
/// Skips `/>` and `=>`; falls back to the first depth-0 `>` (legacy).
fn elif_cond_end(
    toks: &[proc_macro2::TokenTree],
    cond_start: usize,
    bound: usize,
) -> Option<usize> {
    use proc_macro2::TokenTree::*;
    let mut cands: Vec<usize> = Vec::new();
    let mut depth = 0i32;
    let mut j = cond_start;
    while j < bound.min(toks.len()) {
        match &toks[j] {
            Group(_) => {}
            Punct(p) if p.as_char() == '>' && is_op_cont(toks, j) => {}
            Punct(p) if matches!(p.as_char(), '<' | '(' | '[' | '{') => depth += 1,
            Punct(p) if p.as_char() == '>' && depth == 0 => cands.push(j),
            Punct(p) if matches!(p.as_char(), '>' | ')' | ']' | '}') => depth -= 1,
            _ => {}
        }
        j += 1;
    }
    for cand in cands.into_iter().rev() {
        let ts: TokenStream2 = toks[cond_start..cand].iter().cloned().collect();
        if syn::parse2::<syn::Expr>(ts).is_ok() {
            return Some(cand);
        }
    }
    None
}

fn is_op_cont(toks: &[proc_macro2::TokenTree], j: usize) -> bool {
    matches!(
        toks.get(j + 1),
        Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '=' || p.as_char() == '>'
    )
}

pub(crate) fn expand(node: &IfNode) -> syn::Result<TokenStream2> {
    let cond = &node.cond;
    let mode = match node.presence {
        IfPresence::Wait => quote! { ::riode::internal::presence::PresenceMode::Wait },
        IfPresence::Pop => quote! { ::riode::internal::presence::PresenceMode::Pop },
    };
    // Every branch child rides in the presence transport so the engine mounts
    // it under this control tag's removal contract.
    let wrap = |body| {
        quote! { { #body }.into_iter().map(|e| ::riode::internal::presence::presence_wrap(e, #mode)).collect::<::std::vec::Vec<_>>() }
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
        ::riode::internal::ChildSegment::Dynamic(::std::rc::Rc::new(move || #out))
    })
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

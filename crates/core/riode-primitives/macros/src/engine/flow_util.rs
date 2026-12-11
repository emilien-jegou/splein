// Single responsibility: shared token scanners for the `view!` control-flow
// pre-pass (`if`, `for`, `match` between children).
//
// Each control chain is extracted at the raw `proc_macro2` level before `riode-rsx`
// parses, replaced by a `{__riode_<kind>_N}` placeholder splice, and expanded
// back after codegen via [`splice_with`]. The scanners below are grammar-free:
// opening-tag-end search, depth-0 ident search, brace-strip and splicing.
// Node-specific parsing lives in each node's own module.

use proc_macro2::TokenStream as TokenStream2;

/// Index of the `>` closing the `<tag …>` header starting at `start`.
/// `Group` tokens are opaque (their insides can't contain a bare header `<`/`>`).
///
/// Operator-aware: `>`/`>>`/`>=` and `<`/`<<`/`<=` pairs are skipped, so
/// `>=`/`<=`/shifts in header expressions don't terminate the scan early.
/// A *lone* `<`/`>` comparison (`a < b`) is still ambiguous with tags — use
/// [`refine_header_end`] after the enclosing close is known, or parenthesize.
pub(crate) fn find_header_end(toks: &[proc_macro2::TokenTree], start: usize) -> Option<usize> {
    use proc_macro2::TokenTree::*;
    let mut depth_angle = 0i32;
    let mut j = start;
    while j < toks.len() {
        match &toks[j] {
            Punct(p) if p.as_char() == '<' && next_is(toks, j, &['=', '<']) => j += 1,
            Punct(p) if p.as_char() == '>' && next_is(toks, j, &['=', '>']) => j += 1,
            Punct(p) if p.as_char() == '<' => depth_angle += 1,
            Punct(p) if p.as_char() == '>' => {
                depth_angle -= 1;
                if depth_angle == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

fn next_is(toks: &[proc_macro2::TokenTree], j: usize, chars: &[char]) -> bool {
    matches!(
        toks.get(j + 1),
        Some(proc_macro2::TokenTree::Punct(p)) if chars.contains(&p.as_char())
    )
}

/// First depth-0 `want` ident. `Group` contents are opaque; `<`/`(`/`[`/`{`
/// (and closers) track depth so operators like `>=` (whose `>` is a Punct)
/// never confuse header parsing — callers only invoke this on header slices,
/// where a stray `<`/`>` is already a parse error downstream.
pub(crate) fn find_ident_depth0(toks: &[proc_macro2::TokenTree], want: &str) -> Option<usize> {
    use proc_macro2::TokenTree::*;
    let mut depth = 0i32;
    for (idx, t) in toks.iter().enumerate() {
        match t {
            Group(_) => {}
            Punct(p) if matches!(p.as_char(), '<' | '(' | '[' | '{') => {
                depth += 1;
            }
            Punct(p) if matches!(p.as_char(), '>' | ')' | ']' | '}') => {
                depth -= 1;
            }
            Ident(id) if depth == 0 && id == want => return Some(idx),
            _ => {}
        }
    }
    None
}

/// Strips one `{…}` layer: `key={…}` / header values arrive as a Brace group.
pub(crate) fn unbrace(val_ts: &TokenStream2) -> TokenStream2 {
    let toks: Vec<proc_macro2::TokenTree> = val_ts.clone().into_iter().collect();
    if toks.len() == 1 {
        if let proc_macro2::TokenTree::Group(g) = &toks[0] {
            if g.delimiter() == proc_macro2::Delimiter::Brace {
                return g.stream();
            }
        }
    }
    val_ts.clone()
}

/// Builds a `{placeholder}` splice group for side-table index `n` of `kind`
/// (`"for"` | `"if"` | `"match"`).
pub(crate) fn placeholder(kind: &str, n: usize) -> proc_macro2::TokenTree {
    let ident = quote::format_ident!(
        "__riode_{}_{}",
        kind,
        n,
        span = proc_macro2::Span::call_site()
    );
    proc_macro2::TokenTree::Group(proc_macro2::Group::new(
        proc_macro2::Delimiter::Brace,
        quote::quote! { #ident },
    ))
}

/// Resolves one placeholder ident to expansion tokens.
pub(crate) type Resolver<'a> =
    &'a dyn Fn(&str, usize, proc_macro2::Span) -> syn::Result<TokenStream2>;

/// Walks generated code, replacing every `{__riode_<kind>_N}` ident via
/// `resolve(kind, n, span)`. Unknown prefixes pass through untouched.
pub(crate) fn splice_with(out: TokenStream2, resolve: Resolver) -> syn::Result<TokenStream2> {
    let toks: Vec<proc_macro2::TokenTree> = out.into_iter().collect();
    Ok(splice_stream(toks, resolve)?.into_iter().collect())
}

fn splice_stream(
    toks: Vec<proc_macro2::TokenTree>,
    resolve: Resolver,
) -> syn::Result<Vec<proc_macro2::TokenTree>> {
    use proc_macro2::TokenTree::*;
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        match t {
            Ident(id) => {
                let name = id.to_string();
                if let Some(rest) = name.strip_prefix("__riode_") {
                    let mut parts = rest.splitn(2, '_');
                    // Placeholder shape is `__riode_<kind>_<n>` where kind has no
                    // underscore; anything else is user code — pass through.
                    let (kind, n) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    if let Ok(n) = n.parse::<usize>() {
                        if matches!(kind, "for" | "if" | "match" | "attr") {
                            let expanded = resolve(kind, n, id.span())?;
                            out.extend(expanded);
                            continue;
                        }
                    }
                    out.push(Ident(id));
                } else {
                    out.push(Ident(id));
                }
            }
            Group(g) => {
                let inner: Vec<proc_macro2::TokenTree> = g.stream().into_iter().collect();
                let inner = splice_stream(inner, resolve)?;
                let stream: TokenStream2 = inner.into_iter().collect();
                out.push(Group(proc_macro2::Group::new(g.delimiter(), stream)));
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

/// Whether an identifier names a control-flow placeholder (`__riode_for_N`,
/// `__riode_if_N`, `__riode_match_N`). Attr placeholders (`__riode_attr_N`)
/// resolve to plain elements and are not control flow.
pub(crate) fn is_control_placeholder(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("__riode_") else {
        return false;
    };
    let Some((kind, n)) = rest.split_once('_') else {
        return false;
    };
    matches!(kind, "for" | "if" | "match") && n.parse::<usize>().is_ok()
}

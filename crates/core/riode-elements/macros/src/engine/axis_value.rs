// Responsibility: Rewrites `@name` inside an attribute value into the tag's typed axis read.

//! `w={@progress * 300.0}` cannot be parsed as it stands: `@name` is a *name* in this grammar
//! (`rstml::NodeName::Exposed`), not an expression, so an attribute value that mentions an axis
//! fails before any lowering runs. This pass runs on the token stream ahead of the parser and
//! substitutes, per tag and before anything else looks at the value:
//!
//! ```text
//! <g w={@progress * 300.0} />
//! //  ↓
//! <g w={{ let __axes = __axes.clone();
//!         ::riode::dsl::axis::__riode_axis_live(move || {
//!             <group::AxisGroup as AxesGroup>::with(__axes).progress().get() * 300.0
//!         }) }} />
//! ```
//!
//! Two names in that expansion matter downstream:
//!
//! - `__riode_axis_live` marks the value as **live**, which is why the value is never a snapshot:
//!   what it reads is asked again when the prop resolves. The scan looks for the marker to decide
//!   that the tag needs its axes handle bound at all.
//! - the handle (`__axes`, or `__caxes` for a component tag) is the one the tag itself minted, so
//!   the read sees the very store the router writes and the body publishes into.
//!
//! The read is the *declaration's* accessor, as in a condition, so the type comes from the signature
//! rather than from an annotation at the call site. A tag with no axes gets a `compile_error!` at
//! the name, which is the same refusal a condition gives.

use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

use crate::engine::flow_util;
use crate::engine::generic::{is_component_tag, is_group_tag};

/// The marker the value scan looks for, and the function the substitution calls.
pub(crate) const LIVE_MARKER: &str = "__riode_axis_live";

/// Rewrites every `@name` that sits inside a tag's attribute values.
pub(crate) fn rewrite(tokens: TokenStream) -> TokenStream {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out = Vec::with_capacity(toks.len());
    let mut index = 0;
    while index < toks.len() {
        if is_tag_open(&toks, index) {
            let Some(header_end) = flow_util::find_header_end(&toks, index) else {
                out.extend(toks[index..].iter().cloned());
                break;
            };
            let mut header = toks[index..=header_end].to_vec();
            rewrite_header(&mut header);
            out.extend(header);
            index = header_end + 1;
            continue;
        }
        out.push(toks[index].clone());
        index += 1;
    }
    out.into_iter().collect()
}

/// A `<Tag` opening: a `<` that is not a close, a `<=`, or a comparison's left side.
fn is_tag_open(toks: &[TokenTree], i: usize) -> bool {
    match (toks.get(i), toks.get(i + 1)) {
        (Some(TokenTree::Punct(p)), Some(TokenTree::Ident(_))) if p.as_char() == '<' => {
            // `a < b` inside an expression is not a tag: a tag's name is followed by a space, `/`
            // or `>` while a comparison is followed by punctuation or an operator.
            !matches!(
                toks.get(i + 2),
                Some(TokenTree::Punct(p)) if p.as_char() == '='
            ) && p.spacing() != proc_macro2::Spacing::Joint
        }
        _ => false,
    }
}

/// Rewrites one tag's header: `@name` inside the value groups only.
fn rewrite_header(header: &mut [TokenTree]) {
    let Some(TokenTree::Ident(tag)) = header.get(1).cloned() else {
        return;
    };
    let tag = tag.to_string();
    // A body that splatted a group (`@=axes`) has its interface *in scope* as a value, so the read
    // is a method on that value and no type has to be named. Everything else reads through the
    // handle the tag mints for itself.
    let splat = splat_binding(header);
    let handle = if is_component_tag(&tag) {
        quote::format_ident!("__caxes")
    } else if let Some(group) = &splat {
        group.clone()
    } else if is_group_tag(&tag) {
        quote::format_ident!("__axes")
    } else {
        // A tag that declares no axes: the name cannot resolve, and saying so here is what keeps
        // the failure about the axis instead of about a stray `@` in an expression.
        rewrite_header_without_axes(header, &tag);
        return;
    };
    let through_splat = splat.is_some() && !is_component_tag(&tag);
    rewrite_attr_list(header, &tag, &handle, through_splat);
}

/// Walks one attribute list — a tag's header tail, or the body of an `if @axis { … }` arm.
///
/// A brace group at a value position holds a value; any other brace group in an attribute list is
/// an arm body or a bundle spread, and an arm body is the same list one level in, so it recurses.
fn rewrite_attr_list(items: &mut [TokenTree], tag: &str, handle: &Ident, through_splat: bool) {
    for i in 0..items.len() {
        let Some(TokenTree::Group(group)) = items.get(i).cloned() else {
            continue;
        };
        if group.delimiter() != Delimiter::Brace {
            continue;
        }
        if !is_value_position(items, i) {
            let mut inner: Vec<TokenTree> = group.stream().into_iter().collect();
            rewrite_attr_list(&mut inner, tag, handle, through_splat);
            items[i] = TokenTree::Group(Group::new(
                Delimiter::Brace,
                inner.into_iter().collect(),
            ));
            continue;
        }
        let Some(replaced) = rewrite_value(group.stream(), tag, handle, through_splat) else {
            continue;
        };
        items[i] = TokenTree::Group(Group::new(Delimiter::Brace, replaced));
    }
}

/// The `@=name` splat in a header: the group value in scope, which answers `@name` itself.
fn splat_binding(header: &[TokenTree]) -> Option<Ident> {
    let mut i = 0;
    while i + 2 < header.len() {
        let is_splat = matches!(&header[i], TokenTree::Punct(p) if p.as_char() == '@')
            && matches!(&header[i + 1], TokenTree::Punct(p) if p.as_char() == '=');
        if is_splat {
            if let Some(TokenTree::Ident(group)) = header.get(i + 2) {
                return Some(group.clone());
            }
        }
        i += 1;
    }
    None
}

/// A `{…}` that follows `=` in a tag header holds a value, not a child.
fn is_value_position(header: &[TokenTree], group_index: usize) -> bool {
    let mut i = group_index;
    while i > 0 {
        i -= 1;
        match &header[i] {
            TokenTree::Punct(p) if p.as_char() == '=' => {
                // `==`, `!=`, `<=`, `>=` end in `=` but do not assign.
                let prev_is_op = i > 0
                    && matches!(&header[i - 1], TokenTree::Punct(prev) if prev.as_char() == '!' || prev.as_char() == '<' || prev.as_char() == '>' || prev.as_char() == '=');
                return !prev_is_op;
            }
            TokenTree::Punct(_) | TokenTree::Ident(_) | TokenTree::Group(_) => continue,
            _ => return false,
        }
    }
    false
}

/// One value expression: nested tags first, then the axis reads, then the live wrapper.
fn rewrite_value(
    value: TokenStream,
    tag: &str,
    handle: &Ident,
    through_splat: bool,
) -> Option<TokenStream> {
    // A value may carry nested RSX (`head={<Strip/>}`), whose own `@name`s belong to *its* tag.
    let nested = rewrite(value);
    let (substituted, found) = substitute_reads(nested, tag, handle, through_splat);
    let live = quote::format_ident!("{}", LIVE_MARKER);
    found.then(|| {
        quote::quote! {{
            let #handle = ::core::clone::Clone::clone(&#handle);
            ::riode::dsl::axis::#live(move || #substituted)
        }}
    })
}

/// Replaces each `@name` with the tag's accessor read, answering whether anything was replaced.
fn substitute_reads(
    tokens: TokenStream,
    tag: &str,
    handle: &Ident,
    through_splat: bool,
) -> (TokenStream, bool) {
    let toks: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::with_capacity(toks.len());
    let mut found = false;
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Punct(p) if p.as_char() == '@' => {
                // `@name` or `@my-name` — the kebab spelling joins with `_`, exactly as an
                // attribute key does, so `@my-flag` and `@my_flag` are one axis.
                let Some(TokenTree::Ident(first)) = toks.get(i + 1).cloned() else {
                    out.push(toks[i].clone());
                    i += 1;
                    continue;
                };
                let mut name = first.to_string();
                let mut end = i + 2;
                while matches!(toks.get(end), Some(TokenTree::Punct(dash)) if dash.as_char() == '-')
                {
                    let Some(TokenTree::Ident(next)) = toks.get(end + 1) else {
                        break;
                    };
                    name = format!("{name}_{next}");
                    end += 2;
                }
                let method = quote::format_ident!("{}", name);
                let group = if through_splat {
                    // The splatted group is a value in scope, and it is its own accessor surface.
                    quote::quote! { #handle }
                } else if is_component_tag(tag) {
                    let tag_ident = quote::format_ident!("{}", tag);
                    quote::quote! {
                        <<#tag_ident as ::riode::dsl::AxesAccess>::Group as ::riode::dsl::axis::AxesGroup>::with(#handle.clone())
                    }
                } else {
                    let elements = riode_macro_support::runtime_paths::elements_path();
                    quote::quote! {
                        <#elements::group::AxisGroup as ::riode::dsl::axis::AxesGroup>::with(#handle.clone())
                    }
                };
                let read: TokenStream = quote::quote! { #group.#method().get() };
                out.extend(read);
                found = true;
                i = end;
            }
            TokenTree::Group(g) => {
                let (inner, nested) = substitute_reads(g.stream(), tag, handle, through_splat);
                found |= nested;
                out.push(TokenTree::Group(Group::new(g.delimiter(), inner)));
                i += 1;
            }
            other => {
                out.push(other.clone());
                i += 1;
            }
        }
    }
    (out.into_iter().collect(), found)
}

/// The same rewrite for a tag that declares no axes: every `@name` in a value becomes a
/// `compile_error!` at the name, so the message is about the axis rather than about an expression.
fn rewrite_header_without_axes(header: &mut [TokenTree], tag: &str) {
    for i in 0..header.len() {
        let Some(TokenTree::Group(group)) = header.get(i).cloned() else {
            continue;
        };
        if group.delimiter() != Delimiter::Brace || !is_value_position(header, i) {
            continue;
        }
        let toks: Vec<TokenTree> = group.stream().into_iter().collect();
        let has_axis = toks
            .windows(2)
            .any(|pair| matches!((&pair[0], &pair[1]), (TokenTree::Punct(p), TokenTree::Ident(_)) if p.as_char() == '@'));
        if !has_axis {
            continue;
        }
        let message = format!("view!: `<{tag}>` declares no axes, so `@` in a value has no read");
        let literal = syn::LitStr::new(&message, Span::call_site());
        let replaced: TokenStream = quote::quote! { ::core::compile_error!(#literal) };
        header[i] = TokenTree::Group(Group::new(Delimiter::Brace, replaced));
    }
}

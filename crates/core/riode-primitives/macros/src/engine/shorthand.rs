// Responsibility: Lowers `name={{ field: value, … }}` into the shorthand macro owned by that name.

//! The object shorthand is the one attribute value RSTML cannot parse: `prop={{ field: value }}`
//! is `= {` followed by a block whose body is not Rust. Rewriting it here keeps the shorthand syntax
//! without teaching the macro engine any setting of any primitive.
//!
//! All this knows is the shape: an attribute whose value is a brace group holding a single brace
//! group is a field list, and the attribute's own name selects the macro that reads it. The fields,
//! their aliases and their types live in the primitive that owns the attribute
//! (`riode_primitives::props::shorthand::<name>!`), so a new primitive with a new shorthand is a
//! macro in that primitive and nothing here.

use proc_macro2::{Delimiter, Group, Ident, TokenStream as TokenStream2, TokenTree};

/// Rewrites every `name={{ … }}` in a tag header into `name={ shorthand::name!(…) }`.
pub(super) fn rewrite(tokens: TokenStream2) -> syn::Result<TokenStream2> {
    let input: Vec<TokenTree> = tokens.into_iter().collect();
    let mut output = Vec::with_capacity(input.len());
    let mut index = 0;

    while index < input.len() {
        if is_tag_open(&input, index) {
            if let Some(end) = crate::engine::flow_util::find_header_end(&input, index) {
                let mut header = input[index..=end].to_vec();
                rewrite_header(&mut header)?;
                output.extend(header);
                index = end + 1;
                continue;
            }
        }
        output.push(input[index].clone());
        index += 1;
    }

    Ok(output.into_iter().collect())
}

fn is_tag_open(tokens: &[TokenTree], index: usize) -> bool {
    matches!(tokens.get(index), Some(TokenTree::Punct(p)) if p.as_char() == '<')
        && matches!(tokens.get(index + 1), Some(TokenTree::Ident(tag)) if super::generic::is_group_tag(&tag.to_string()))
        && !matches!(tokens.get(index + 2), Some(TokenTree::Punct(p)) if p.as_char() == '/')
}

/// Walks one tag header's attributes, rewriting the ones written as an object literal.
///
/// The header is the token run between the tag name and the closing `>`, so `index` starts past
/// `<tag` and the scan is for `ident = group` triples, exactly as the parser will see them.
fn rewrite_header(header: &mut [TokenTree]) -> syn::Result<()> {
    let mut index = 2;
    while index + 2 < header.len() {
        let name = match &header[index] {
            TokenTree::Ident(name) => Some(name.clone()),
            _ => None,
        };
        let is_assignment =
            matches!(header.get(index + 1), Some(TokenTree::Punct(p)) if p.as_char() == '=');
        let Some(name) = name.filter(|_| is_assignment) else {
            index += 1;
            continue;
        };
        if let Some(fields) = object_literal(header.get(index + 2)) {
            let mut replacement = Group::new(Delimiter::Brace, shorthand_call(&name, fields));
            replacement.set_span(header[index + 2].span());
            header[index + 2] = TokenTree::Group(replacement);
        }
        index += 3;
    }
    Ok(())
}

/// A field list, parsed only to be *recognised*: what the fields are is the primitive's business.
struct Fields;

impl syn::parse::Parse for Fields {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        while !input.is_empty() {
            let _: Ident = input.parse()?;
            let _: syn::Token![:] = input.parse()?;
            let _: syn::Expr = input.parse()?;
            if input.is_empty() {
                break;
            }
            let _: syn::Token![,] = input.parse()?;
        }
        Ok(Self)
    }
}

/// The fields of a `{{ … }}` value, or `None` when the value is an ordinary brace group.
///
/// The shape alone is not enough to tell a shorthand from an expression: `attr={{ move |_| { … } }}`
/// is a block holding a block, and treating it as a field list broke a view that wrote a click
/// handler that way. So the inner group must also *parse* as `field: value, …`, which is a
/// statement about syntax only — the fields themselves still belong to the primitive.
fn object_literal(token: Option<&TokenTree>) -> Option<TokenStream2> {
    let TokenTree::Group(outer) = token? else {
        return None;
    };
    if outer.delimiter() != Delimiter::Brace {
        return None;
    }
    let inner: Vec<TokenTree> = outer.stream().into_iter().collect();
    match inner.as_slice() {
        [TokenTree::Group(fields)] if fields.delimiter() == Delimiter::Brace => {
            let stream = fields.stream();
            syn::parse2::<Fields>(stream.clone()).ok().map(|_| stream)
        }
        _ => None,
    }
}

/// `::riode_primitives::props::shorthand::<name>!(<fields>)`, in a block so it is one expression.
fn shorthand_call(name: &Ident, fields: TokenStream2) -> TokenStream2 {
    quote::quote! { ::riode_primitives::props::shorthand::#name!(#fields) }
}

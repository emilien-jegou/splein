// Responsibility: The `view!` text-interpolation lowering — holed literals become tracked computed strings.

use riode_macro_support::holes;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

/// Lowers a `view!` text node's string content.
///
/// Hole-free literals stay `&str` — static text keeps its zero-cost path.
/// A literal with `{ident}` holes becomes a tracked `Computed<String>`:
/// one hole per in-scope ident (a bare literal has no argument list, so a
/// positional hole is refused naming the remedy), each read through
/// `FmtRead` so a `Signal` or `Computed` hole re-triggers the string.
///
/// Deliberately *not* `use_memo`: generated text can be built where no component body is
/// running (a child list flattens its rows at reconcile time), and a hook would either panic
/// there or spend a slot in a scope it does not belong to. A fresh derivation owned by the
/// element it feeds is the correct lifetime for a generated string.
pub(crate) fn text_child(content: &str) -> TokenStream2 {
    let Some(found) = holes::holes(content) else {
        return quote! { #content };
    };
    let (pieces, _) = holes::pieces(content);
    let literal = holes::join_pieces(&pieces, &found);
    let mut args = Vec::new();
    for hole in &found {
        if hole.is_positional() {
            return syn::Error::new(
                proc_macro2::Span::call_site(),
                "a positional hole `{}` has no argument at a view! site: name the hole — \
                 `{name}` — so it captures the ident in scope",
            )
            .to_compile_error();
        }
        let ident = match syn::parse_str::<syn::Ident>(&hole.name) {
            Ok(ident) => ident,
            Err(_) => {
                return syn::Error::new(
                    proc_macro2::Span::call_site(),
                    format!("`{}` is not a valid hole name", hole.name),
                )
                .to_compile_error()
            }
        };
        args.push(quote! { (&#ident).fmt_read() });
    }
    quote! {
        ::riode::reactive::Cx::expect_current().computed(move || {
            use ::riode::reactive::fmt::FmtRead as _;
            ::std::format!(#literal, #(#args),*)
        })
    }
}

// Responsibility: Checks the `timeline=` grammar while compiling, through the same parser the
// engine resolves — the value stays a string, because the band is only resolvable against a
// measured box.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `timeline="view entry 0% cover 40%"` → the same literal, already checked.
///
/// A check rather than a lowering, for the reason `phases` is: the phases resolve against the
/// box's own height and the viewport's, which do not exist while an attribute is expanded. There
/// is nothing to render early — only to refuse early.
///
/// What expansion buys is everything the run-time parse used to discover at startup: that the
/// source word is `view`, that there are at most two edges, that each is one of four phases, and
/// that a percentage is a number between 0 and 100. A typo in `timeline="view middle"` is now a
/// build error at the literal.
pub(super) fn parse_timeline(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    riode_grammar::timeline::parse(&raw).map_err(|error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    })?;
    Ok(quote! { #input })
}

// Responsibility: Checks the `exit=`/`enter=` phase grammar while compiling, through the same
// parser the element runs — the value itself stays a string, because half of it is the element.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

/// `exit="opacity 0 y -20 ease 0.15 out"` → the same literal, already checked.
///
/// This is the one grammar whose build-time job is a *check* rather than a
/// lowering, and the reason is precise: a phase declaration carries its
/// transition implicitly — it is the element's own `transition=` (or the
/// phase's default), which is not known while the attribute is expanded. So the
/// value cannot be fully evaluated here, and rendering a half-built
/// `ExitDeclaration` would move the decision to a second place.
///
/// What expansion buys is the part that used to arrive at startup: the
/// vocabulary, the argument positions, the "targets nothing" rule. A typo in
/// `exit="opacity oops"` is now a build error at the literal, and the runtime
/// parse (same crate, same words) can only fail for a `&str` that never went
/// through this function.
pub(super) fn parse_phases(prop: &LitStr, input: &LitStr) -> syn::Result<TokenStream2> {
    let raw = input.value();
    let failed = |error: riode_grammar::Error| {
        syn::Error::new(
            input.span(),
            format!("invalid value for `{}`: `{raw}`: {error}", prop.value()),
        )
    };
    // `from=` reads the same words as `exit=`/`enter=`, through the scrubbed rule: the band is
    // the timing, so a duration or a stagger is refused at the literal instead of being dropped.
    if prop.value() == "from" {
        riode_grammar::phases::parse_scrubbed(&raw).map_err(failed)?;
    } else {
        riode_grammar::phases::parse(&raw).map_err(failed)?;
    }
    Ok(quote! { #input })
}

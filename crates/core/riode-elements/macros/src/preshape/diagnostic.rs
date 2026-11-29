// Responsibility: Selecting the span a diagnostic should point at, and emitting the warning there.

use proc_macro::{Diagnostic, Level, Span};

/// Warn on the span of the literal the author wrote.
///
/// A diagnostic on `Span::call_site()` blames the whole invocation, which for a
/// `view!` that emits `bake_src!` is the entire element. Attaching it to the
/// asset path keeps the arrow on the `src="..."` that is actually wrong.
pub(crate) fn warn(span: Span, message: &str) {
    Diagnostic::spanned(span, Level::Warning, message).emit();
}

/// Span of the first token the macro was invoked with.
///
/// For `include_image!("a.png", 4, 4)` and for the `bake_src!("a.png")` that a
/// `view!` emits, that token is the asset path literal — whose span survives the
/// outer expansion, so the diagnostic lands on the user's own text.
pub(crate) fn input_span(input: &proc_macro::TokenStream) -> Span {
    input
        .clone()
        .into_iter()
        .next()
        .map(|token| token.span())
        .unwrap_or_else(Span::call_site)
}

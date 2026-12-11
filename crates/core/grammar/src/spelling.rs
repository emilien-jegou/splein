// Responsibility: How an attribute name is spelled — the one `-`/`_` rule both macro halves and the
// messages they emit read.

//! An attribute is written kebab: `tab-index`, `pointer-down`, `on:pointer-down`. The underscore is
//! the *Rust* spelling of the same word — the field, the setter, the member — so a conversion between
//! the two exists wherever a Rust name is shown to an author: a refusal that names the attribute, an
//! accepted spelling compared against a table row, a generated error for a claim.
//!
//! It lives here, beside [`namespace`](crate::namespace), for that module's reason: the rule is
//! grammar rather than table, it belongs to no consumer, and both the proc macros and core can link
//! it. A second `replace('_', "-")` written at a call site is how an error message starts teaching
//! the spelling it just refused.

/// The kebab spelling of a Rust name: `tab_index` is `tab-index`.
///
/// The conversion is whole-name, so a namespaced name needs no special case: only the separators
/// between words change, and the colon was already the spelling — `on:pointer_down` is
/// `on:pointer-down`, `text:font_family` is `text:font-family`.
pub fn kebab(name: &str) -> String {
    name.replace('_', "-")
}

/// The kebab spelling, when the name is written the Rust way; `None` when it already is one.
///
/// This is the *refusal* half: a caller that is deciding whether to complain about an underscored
/// name asks this, so "already correct" and "should have been written `…`" are one question with one
/// answer. A flat `on_click` answers `on-click` and never `on:click` — nothing at the call site knows
/// a namespace the author did not write, and turning a flat prop into a namespaced one is a
/// declaration's business, not a spelling suggestion's.
pub fn kebab_spelling(name: &str) -> Option<String> {
    name.contains('_').then(|| kebab(name))
}

#[cfg(test)]
#[path = "spelling_tests.rs"]
mod spelling_tests;

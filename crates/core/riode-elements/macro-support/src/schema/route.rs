// Responsibility: Which grammar macro a string literal lowers through, and how that macro is called.

// The one decision the lowering pass still made by name lookup. The table it consults lives in
// `props.rs`; the *answer* lives here, so the macro crate asks a question with a shape instead of
// re-deriving one from two booleans and a private enum.
//
// The shape carries the arity because the two families do not call the same way: a container
// grammar macro takes its value, while a size prop's macro takes the property's own name as well
// (`w::__prop!(w, value)`), since one macro serves both axes. That difference is a fact about the
// prop crate's macros, so it belongs where every other fact about the property does.

/// The grammar macro a literal lowers through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grammar {
    /// A container attribute with a grammar: `group::syntax::<method>::__prop!(value)`.
    Group,
    /// A container size prop: `group::syntax::<method>::__prop!(<method>, value)`.
    Sized,
    /// The text element's grammar, on `<text>` or behind `text:`: `text::syntax::<method>::__prop!(value)`.
    Text,
}

/// How a container attribute's string literal lowers, or `None` when it is handed over as a value.
///
/// Two sources, one answer: the table's `LITERAL` flag, and the size vocabulary, which is not a row
/// because `w`/`h` are spoken by every tag rather than by a container.
pub fn group_grammar(name: &str) -> Option<Grammar> {
    if super::props::literal(name) {
        return Some(Grammar::Group);
    }
    super::sizes::size(name).map(|_| Grammar::Sized)
}

/// The same question for the text element's grammar, reached as `<text color="…">` or
/// `text:color="…"` on a container.
pub fn text_grammar(name: &str) -> Option<Grammar> {
    super::props::text_literal(name).then_some(Grammar::Text)
}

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

/// The words a property's literal is written from, in the order an editor should offer them.
///
/// Empty for the properties whose value is not a closed vocabulary: a length (`w="120pt"`), a colour, a
/// `fill` grammar, or a value the caller hands over as an expression. That emptiness is the answer — a
/// completion list built from a guess is worse than none — and it is why this asks the grammar crate
/// for the words rather than carrying a copy: `justify="centre"` cannot be offered while
/// [`riode_grammar::place`] demands `center`.
pub fn words(name: &str) -> Vec<&'static str> {
    let name = name.replace('-', "_");
    match name.as_str() {
        // A size and a track share the closed half of their vocabularies without sharing a reading:
        // `fold` is a size and not a track, which is the grammar's call, not this table's.
        "w" | "h" => riode_grammar::sizing::KEYWORDS.to_vec(),
        "cols" | "rows" | "auto_cols" | "auto_rows" => riode_grammar::track::KEYWORDS.to_vec(),
        "justify" | "content" => riode_grammar::place::DISTRIBUTIONS.to_vec(),
        "items" | "self_align" => riode_grammar::place::ALIGNMENTS.to_vec(),
        // One value per axis or one word for both, so both tables are the value's vocabulary.
        "place" | "self_place" => riode_grammar::place::ALIGNMENTS
            .iter()
            .chain(riode_grammar::place::DISTRIBUTIONS)
            .copied()
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod route_tests;

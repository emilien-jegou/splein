// Responsibility: A grammar failure — the byte offset the parser stopped at and the sentence
// naming what was expected — shared by the compile-time and run-time renderers.

use std::fmt;

/// A failed grammar parse.
///
/// The offset is the reason this type exists rather than a `String`: the macro
/// crate is the only place that can point at the author's literal, and a
/// parser that returns only a sentence throws away the one thing the caller
/// cannot reconstruct (which token was wrong).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    at: usize,
    message: String,
}

impl Error {
    /// A failure at byte `at` of the parsed string, with `message` saying what
    /// the grammar expected there.
    pub fn new(at: usize, message: impl Into<String>) -> Self {
        Self {
            at,
            message: message.into(),
        }
    }

    /// The byte offset in the parsed string where the parser stopped.
    pub fn at(&self) -> usize {
        self.at
    }

    /// The sentence naming what was expected — no snippet, no input echo: the
    /// caller has the input.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.message, self.at)
    }
}

impl std::error::Error for Error {}

/// A grammar parse result.
pub type Result<T> = std::result::Result<T, Error>;

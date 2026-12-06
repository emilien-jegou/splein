// Single responsibility: Stable identity key for element diffing and state preservation.

/// Stable identifier for element reconciliation and persistent state diffing.
///
/// The field is private because an identity is the one value in the tree that is *compared to
/// decide what is the same thing*: a reconciliation pass matches keys positionally (`for`, `<if>`,
/// presence) and per key (`use_signal_keyed`). Keeping the representation closed means the day a key
/// needs an invariant — a normalisation, a reserved prefix for engine-generated keys — it has one
/// place to live, and no code that pattern-matched on the string to reach it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key(String);

impl Key {
    /// Constructs a new identity key from a string slice.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The key as the string it is, for display, tracing and log lines.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<S: Into<String>> From<S> for Key {
    /// Converts a string-like type into a reconciliation Key.
    fn from(s: S) -> Self {
        Self(s.into())
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

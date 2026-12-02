// Responsibility: The element size-prop vocabulary: `w` and `h`.

/// The size literal props a group accepts. Two of them; no table, no
/// generator — the vocabulary is short enough to spell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SizeProperty {
    W,
    H,
}

impl SizeProperty {
    pub(crate) const ALL: &'static [Self] = &[Self::W, Self::H];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::W => "w",
            Self::H => "h",
        }
    }

    pub(crate) const fn supports_conditional_layout(self) -> bool {
        true
    }

    pub(crate) const fn conditional_setter(self) -> Option<&'static str> {
        Some(self.name())
    }
}

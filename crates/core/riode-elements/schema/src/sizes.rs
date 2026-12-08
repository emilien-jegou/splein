// Responsibility: The size-prop vocabulary — `w` and `h` — which every tag speaks, so it is no table row.

// Two names; no generator, no table. They live here rather than in the macro crate because three
// questions are asked of them and the macro crate answered all three by hand: whether a name is one
// of them, whether it may be written conditionally, and what setter that write lowers to.
//
// `w`/`h` are also the reason `Grammar` has a `Sized` arm: one grammar macro serves both axes, so it
// takes the property's name as an argument.

/// A size literal prop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Size {
    W,
    H,
}

impl Size {
    pub const ALL: &'static [Self] = &[Self::W, Self::H];

    pub const fn name(self) -> &'static str {
        match self {
            Self::W => "w",
            Self::H => "h",
        }
    }

    pub const fn supports_conditional_layout(self) -> bool {
        true
    }

    pub const fn conditional_setter(self) -> Option<&'static str> {
        Some(self.name())
    }

    /// Whether the plain setter composes an arm itself (`GroupElement::gated`).
    ///
    /// `w` and `h` do, since 2026-12-16: the slot is the arm, so `if @open { w=320 }` is `w(320)` under
    /// a gate and there is no `w_when` twin.
    pub const fn gated(self) -> bool {
        true
    }
}

/// The size prop this name is, when it is one.
pub fn size(name: &str) -> Option<Size> {
    Size::ALL
        .iter()
        .copied()
        .find(|property| property.name() == name.replace('-', "_"))
}

// Single responsibility: The display prop — whether a box takes part in flow.

use super::LayoutPresence;

/// Whether a box takes part in its parent's flow: `flow` (the default) occupies
/// its slot, `none` contributes no footprint. The prop-boundary word for the
/// layout question; the engine answers it internally with [`LayoutPresence`].
/// Whether a hidden box is *drawn* is a separate fact — `visible` (a paint
/// question), never a display value (T5.4).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Display {
    /// Occupies its slot in the parent's flow.
    #[default]
    Flow,
    /// Contributes no footprint, as if the view had collapsed to nothing.
    None,
}

impl Display {
    /// Whether the box contributes any footprint to its parent.
    #[inline(always)]
    pub fn occupies_space(self) -> bool {
        self == Self::Flow
    }
}

impl From<Display> for LayoutPresence {
    fn from(d: Display) -> Self {
        match d {
            Display::Flow => LayoutPresence::Present,
            Display::None => LayoutPresence::Absent,
        }
    }
}

impl From<LayoutPresence> for Display {
    fn from(p: LayoutPresence) -> Self {
        match p {
            LayoutPresence::Present => Display::Flow,
            LayoutPresence::Absent => Display::None,
        }
    }
}

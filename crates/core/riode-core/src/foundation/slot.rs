// Responsibility: The two physical facts a box states about its place in a tracked parent — how many
// tracks it covers, and where it starts.

//! A container's tracks are `cols` and `rows`; a box's place among them is a **slot**, and it is
//! physical the whole way down: `span=(cols, rows)` counts columns then rows, `at=(col, row)` names a
//! column then a row, whichever way the parent flows. The parent's direction decides which of the two
//! is its main axis when the placement runs — never the meaning of the pair, because a coordinate that
//! silently became the other axis under `if compact { col }` would be a lie the solver then has to
//! respect.
//!
//! Both facts are optional in the only way that matters: a box states nothing (`Slot::AUTO`) and
//! placement chooses entirely, states one axis (`at=(0, _)`) and pins that one, or states both. The
//! absence is a value — `None`, not a zero — because the row placement picks for `at=(0, _)` is not
//! the row it picks for `at=(0, 0)`.

use super::alignment::Direction;

/// How many tracks a box covers, physically: columns then rows.
///
/// Default `1 × 1`, which is every box that states nothing. The pair is never collapsed to a scalar:
/// a flow-relative `span=3` would mean three columns in a `<row>` and three rows in a `<col>`, and a
/// layout that re-reads an author's number under a different axis has two meanings for one spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub cols: u16,
    pub rows: u16,
}

impl Default for Span {
    /// The unstated span is one cell — the same value as [`Span::ONE`]. A derived `Default` gave
    /// `0 × 0`, which is a box covering no cells: the placement refused it, correctly, and every box
    /// built without stating a span was refused with it.
    fn default() -> Self {
        Self::ONE
    }
}

impl Span {
    /// The one-cell span, the default for every box.
    pub const ONE: Self = Self { cols: 1, rows: 1 };

    /// The span written `(cols, rows)`.
    #[must_use]
    pub const fn new(cols: u16, rows: u16) -> Self {
        Self { cols, rows }
    }

    /// The span as `(main, cross)` for a container flowing `dir`, each at least one track.
    ///
    /// A zero is not a span — a box occupying nothing would take part in no division and appear
    /// nowhere — so both are floored at one, which is also what a reader assumes of `span=(0, 2)`.
    #[must_use]
    pub fn along(self, dir: Direction) -> (usize, usize) {
        let (cols, rows) = (usize::from(self.cols).max(1), usize::from(self.rows).max(1));
        match dir {
            Direction::Horizontal => (cols, rows),
            Direction::Vertical => (rows, cols),
        }
    }
}

/// Where a box starts, physically zero-based: `(col, row)`.
///
/// `None` on an axis is "placement chooses", written `_`. It is deliberately not `Some(0)` with a
/// flag beside it: `at=(0, _)` and `at=(0, 0)` are different intentions — pin the column, or pin the
/// cell — and one value that meant both would leave the placement guessing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct At {
    pub col: Option<u16>,
    pub row: Option<u16>,
}

impl At {
    /// Both axes to placement — the default.
    pub const AUTO: Self = Self {
        col: None,
        row: None,
    };

    /// The coordinate written `(col, row)`, either side `_`.
    #[must_use]
    pub const fn new(col: Option<u16>, row: Option<u16>) -> Self {
        Self { col, row }
    }

    /// Whether neither axis is pinned.
    #[must_use]
    pub fn is_auto(self) -> bool {
        self.col.is_none() && self.row.is_none()
    }

    /// The coordinate as `(main, cross)` for a container flowing `dir`.
    #[must_use]
    pub fn along(self, dir: Direction) -> (Option<usize>, Option<usize>) {
        let col = self.col.map(usize::from);
        let row = self.row.map(usize::from);
        match dir {
            Direction::Horizontal => (col, row),
            Direction::Vertical => (row, col),
        }
    }
}

/// A box's declared place in its parent's tracks: the area it covers, and where that area starts.
///
/// One value rather than two style fields, because the two are read together by one pass and a box
/// that states neither is the overwhelming majority — an absent `Slot` and an all-default one are the
/// same fact, so there is one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub span: Span,
    pub at: At,
}

impl Default for Slot {
    /// The unstated slot, which is [`Slot::AUTO`]: one cell, no coordinate. A derived `Default` gave a
    /// `0 × 0` span, and every box built through `GroupElement::default()` — which is `group()` — was
    /// then a box covering no cells, reported by the placement as a slot its container could not hold.
    fn default() -> Self {
        Self::AUTO
    }
}

impl Slot {
    /// Nothing stated: one cell, placed by the parent.
    pub const AUTO: Self = Self {
        span: Span::ONE,
        at: At::AUTO,
    };

    /// Whether the box occupies exactly one cell and states no coordinate, so placement may ignore
    /// it entirely — the fast path for the ordinary child.
    #[must_use]
    pub fn is_auto(self) -> bool {
        self.span == Span::ONE && self.at.is_auto()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The doc above promises "an absent slot and an all-default one are the same fact", and the two
    /// derived defaults broke that promise: `Span::default()` was `0 × 0`, so every box built through
    /// `Default` covered no cells, and the placement reported it as a slot its parent could not hold.
    #[test]
    fn the_unstated_slot_is_the_default_one() {
        assert_eq!(Slot::default(), Slot::AUTO);
        assert_eq!(Span::default(), Span::ONE);
        assert!(Slot::default().is_auto());
        assert_eq!(At::default(), At::AUTO, "both axes to placement");
    }
}

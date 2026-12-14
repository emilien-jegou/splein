// Responsibility: The domain a property's number belongs to — the one fact that decides what a
// written length may say.

//! A number in the DSL is never just a number. Which of three things it is, is a fact about the
//! **property**, and the three are not interchangeable:
//!
//! - a **distance** is arranged: the layout resolves it before any geometry exists, so it is points,
//!   and `pt` is its unit. `p`, `gap`, `left`, `fs`.
//! - a **painted** length is resolved late, against the scale the surface reports, so a device
//!   pixel is meaningful and `px` is allowed beside `pt`. `stroke`, `outline`.
//! - an **allocation** is not a length at all: a size or a track is a *share* of the space, so
//!   `w="240pt"` and `cols="220pt | fill"` name no unit and mean the same box on every display. This is
//!   the deliberate exemption [`riode_grammar::length::allocation`] is named after.
//!
//! The classification is not cosmetic, because it is what the unit rule rests on: a written length
//! that is arranged states its unit, and a device unit is refused there where a painted length accepts
//! it. Two properties that should agree cannot disagree silently while they share one door chosen by
//! whoever wrote the grammar, which is the drift this type exists to make visible.
//!
//! What reads it today: the census probe (`length_census_tests.rs`), which refuses a measurable
//! property whose representation is not recorded, and `dsl-inventory.json`, so an editor and the
//! reference page can show the domain beside the property. What it does not do yet: choose the door.
//! [`Extent::plain_bare`] is the *plain scalar* answer, and a grammar with a nuance of its own keeps
//! it — `ls` reads a bare number as points while being a distance, and `lh` is a multiplier before it
//! is a length. Making the door property-driven is the item the census sizes, not this one.

/// What a property's number measures.
///
/// Four answers, and the fourth is a real one: most properties carry no measurement at all (`fill`,
/// `justify`, `tab_index`), and saying so is what lets a reader ask *does this name a length* and get
/// a truthful no instead of a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Extent {
    /// Not a measurement: a word, a colour, a handle, an index.
    #[default]
    NotAMeasurement,
    /// A size or a track — a share of the space, so a bare number is points and needs no unit.
    Allocation,
    /// A distance the layout resolves before geometry: bare is points, `px` is refused.
    Distance,
    /// A length resolved when the surface paints it: bare is one device pixel, `px` and `pt` both.
    Paint,
}

impl Extent {
    /// Whether this property's number names a length at all.
    pub const fn measures(self) -> bool {
        !matches!(self, Self::NotAMeasurement)
    }

    /// Whether the layout resolves this value before any geometry exists.
    ///
    /// The one question a scalar length grammar has to ask, because it produces points: an arranged
    /// value is points by definition, and a painted one is resolved against the surface instead, so
    /// reading it as points would convert a device pixel behind the author's back. An allocation and a
    /// distance are arranged alike — the difference between them is *what the space is for*, which is a
    /// fact for a reader and a census, never a licence for a number to arrive without a unit.
    pub const fn arranged(self) -> bool {
        matches!(self, Self::Allocation | Self::Distance)
    }

    /// The word a reader and an editor use, and the one `dsl-inventory.json` writes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotAMeasurement => "none",
            Self::Allocation => "allocation",
            Self::Distance => "distance",
            Self::Paint => "paint",
        }
    }
}

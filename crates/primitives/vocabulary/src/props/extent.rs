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
//!   `w="240"` and `cols="220 | fill"` name no unit and mean the same box on every display. This is
//!   the deliberate exemption [`riode_grammar::length::allocation`] is named after.
//!
//! The classification is not cosmetic, because it is what the unit rule rests on: a written length
//! states its unit *unless* it is an allocation, and a distance refuses `px` where a painted length
//! accepts it. Two properties that should agree cannot disagree silently while they share one door
//! chosen by whoever wrote the grammar, which is the drift this type exists to make visible.
//!
//! What reads it today: the census probe (`length_census_tests.rs`), which refuses a measurable
//! property whose representation is not recorded, and `dsl-inventory.json`, so an editor and the
//! reference page can show the domain beside the property. What it does not do yet: choose the door.
//! [`Extent::plain_bare`] is the *plain scalar* answer, and a grammar with a nuance of its own keeps
//! it — `ls` reads a bare number as points while being a distance, and `lh` is a multiplier before it
//! is a length. Making the door property-driven is the item the census sizes, not this one.

use riode_grammar::length::Bare;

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

    /// The door a *plain scalar* reading of this property takes, when it takes one.
    ///
    /// The property's own grammar may have a nuance this cannot express — [`Self`] states which
    /// domain a value is in, and a grammar is free to read a bare number the way its vocabulary
    /// means it. Where there is no nuance, this is the door, and it is stated once rather than
    /// re-chosen by each grammar that happens to parse the property.
    pub const fn plain_bare(self) -> Option<Bare> {
        match self {
            Self::NotAMeasurement => None,
            Self::Allocation => Some(Bare::Points),
            Self::Distance => Some(Bare::Stated),
            Self::Paint => Some(Bare::Pixels),
        }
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

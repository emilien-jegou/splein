// Responsibility: Parses and converts the combined cross/main-axis placement value.

use super::{Alignment, Distribution};

/// The `place=` vocabulary: cross-axis first, main-axis second.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Place {
    /// Cross-axis alignment (`items=`).
    pub items: Alignment,
    /// Main-axis distribution (`justify=`).
    pub justify: Distribution,
}

impl Place {
    /// One value sets both axes; cross-only words fall back to `Start` on the main axis.
    pub fn single(value: &str) -> Option<Self> {
        let items = super::parse_alignment(value)?;
        let justify = super::parse_justify(value).unwrap_or(Distribution::Start);
        Some(Self { items, justify })
    }

    /// Two values, `<cross> <main>` as in CSS `place-content`.
    pub fn pair(value: &str) -> Option<Self> {
        let (cross, main) = value.split_once(' ')?;
        Some(Self {
            items: super::parse_alignment(cross)?,
            justify: super::parse_justify(main)?,
        })
    }
}

impl std::str::FromStr for Place {
    type Err = String;

    /// Parses the same vocabulary accepted by `place=`.
    fn from_str(s: &str) -> Result<Self, String> {
        let spec = riode_grammar::place::parse(s).map_err(|error| error.to_string())?;
        Ok(Self {
            items: alignment_from(spec.items),
            justify: distribution_from(spec.justify),
        })
    }
}

impl From<&str> for Place {
    fn from(value: &str) -> Self {
        match value.parse::<Self>() {
            Ok(place) => place,
            Err(message) => {
                debug_assert!(false, "invalid place `{value}`: {message}");
                Self::default()
            }
        }
    }
}

pub(super) fn alignment_from(alignment: riode_grammar::place::Alignment) -> Alignment {
    match alignment {
        riode_grammar::place::Alignment::Start => Alignment::Start,
        riode_grammar::place::Alignment::Center => Alignment::Center,
        riode_grammar::place::Alignment::End => Alignment::End,
        riode_grammar::place::Alignment::Stretch => Alignment::Stretch,
        riode_grammar::place::Alignment::Baseline => Alignment::Baseline,
        riode_grammar::place::Alignment::BaselineLast => Alignment::BaselineLast,
    }
}

pub(super) fn distribution_from(distribution: riode_grammar::place::Distribution) -> Distribution {
    match distribution {
        riode_grammar::place::Distribution::Start => Distribution::Start,
        riode_grammar::place::Distribution::Center => Distribution::Center,
        riode_grammar::place::Distribution::End => Distribution::End,
        riode_grammar::place::Distribution::SpaceBetween => Distribution::SpaceBetween,
        riode_grammar::place::Distribution::Around => Distribution::Around,
        riode_grammar::place::Distribution::Evenly => Distribution::Evenly,
    }
}

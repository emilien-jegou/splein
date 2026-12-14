// Responsibility: The typographic axes a text run states as something other than one scalar of
// logical pixels.
// Single responsibility: The tracking length and the variable-font axis list, with the parsing
// their two spellings need.

use super::fonts::FontVariation;
use riode_core::foundation::Length;

/// Tracking between characters: a length, or a fraction of the font size.
///
/// The two are not the same quantity with a different label. `Absolute` is a gap the designer chose
/// independently of the type size, which is what a wordmark wants; `Em` scales with it, which is
/// what a heading and its body share when both are tracked the same *proportionally*. Resolving
/// `em` at shaping time is why this is an enum and not a bare `f32`: the size it multiplies is
/// only known once the run reaches the shaper.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum LetterSpacing {
    /// A distance, in points or device pixels, independent of the type size.
    Absolute(Length),
    /// A multiple of the font size, resolved against it when the run is shaped.
    Em(f32),
}

impl Default for LetterSpacing {
    fn default() -> Self {
        Self::Absolute(Length::ZERO)
    }
}

impl LetterSpacing {
    /// The gap in logical pixels, for a resolved font size.
    ///
    /// A non-finite value states nothing, so it lands on zero rather than propagating a NaN into
    /// shaping: an authored `ls` is a styling preference, never a reason to shape nothing.
    pub fn resolve(self, size: f32) -> f32 {
        let safe_size = if size.is_finite() && size > 0.0 {
            size
        } else {
            14.0
        };
        match self {
            // A device pixel is resolved here, where the run is shaped: a tracking of `1px` is one
            // pixel of the surface, so it is less than a point on a HiDPI display and exactly one on
            // a ordinary one. This is the same boundary every other painted length resolves at.
            Self::Absolute(value) => value.resolve().get(),
            Self::Em(value) if value.is_finite() => value * safe_size,
            _ => 0.0,
        }
    }

    /// Tracking in logical points.
    pub fn points(points: f32) -> Self {
        Self::Absolute(Length::from(points))
    }

    /// Tracking in device pixels.
    pub fn device(pixels: f32) -> Self {
        Self::Absolute(Length::pixels(pixels))
    }
}

impl From<f32> for LetterSpacing {
    fn from(value: f32) -> Self {
        Self::points(value)
    }
}

impl From<i32> for LetterSpacing {
    fn from(value: i32) -> Self {
        Self::points(value as f32)
    }
}

impl From<u32> for LetterSpacing {
    fn from(value: u32) -> Self {
        Self::points(value as f32)
    }
}

impl From<&str> for LetterSpacing {
    /// Parses `"0.05em"` (relative), `"1.5pt"` or `"1px"` (absolute).
    ///
    /// `em` is the one suffix that is not a unit of the length model: it is a fraction of the type
    /// size, which is why it survives without one. `pt` and `px` are the two units every other length
    /// takes, and the device one keeps its meaning here too — it is resolved when the run is shaped.
    /// An unparseable token lands on zero, which is the only value that can never be wrong.
    fn from(src: &str) -> Self {
        let token = src.trim();
        if let Some(em) = token.strip_suffix("em") {
            if let Ok(value) = em.trim().parse::<f32>() {
                return Self::Em(value);
            }
        }
        match riode_core::foundation::Measure::parse(token, riode_core::foundation::Bare::Stated) {
            Ok(measure) => Self::Absolute(measure.into()),
            Err(_) => Self::Absolute(Length::ZERO),
        }
    }
}

riode_core::impl_from_string_via_str!(LetterSpacing);

/// A variable-font axis list, in the spelling CSS `font-variation-settings` uses:
/// `"opsz 32, wght 320"`.
///
/// A list rather than one value because the axes are independent — a display face is often
/// `opsz` *and* `wght` — and because shaping takes them as one slice. A token whose tag is not
/// four ASCII bytes is skipped rather than refused: it names an axis no font has, and the run
/// should still shape with the axes that are spelled correctly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variations(pub Vec<FontVariation>);

impl Variations {
    /// Parses a comma- or whitespace-separated `tag value` list.
    pub fn parse(src: &str) -> Self {
        let mut axes = Vec::new();
        for entry in src.split(',') {
            let mut tokens = entry.split_whitespace();
            let (Some(tag), Some(value)) = (tokens.next(), tokens.next()) else {
                continue;
            };
            let Ok(value) = value.trim_end_matches(';').parse::<f32>() else {
                continue;
            };
            if let Some(axis) = FontVariation::named(tag.trim_end_matches(':'), value) {
                axes.push(axis);
            }
        }
        Self(axes)
    }

    /// The axes as shaping consumes them.
    pub fn as_slice(&self) -> &[FontVariation] {
        &self.0
    }
}

impl From<&str> for Variations {
    fn from(src: &str) -> Self {
        Self::parse(src)
    }
}

impl From<Vec<FontVariation>> for Variations {
    fn from(axes: Vec<FontVariation>) -> Self {
        Self(axes)
    }
}

impl<const N: usize> From<[FontVariation; N]> for Variations {
    fn from(axes: [FontVariation; N]) -> Self {
        Self(axes.to_vec())
    }
}

riode_core::impl_from_string_via_str!(Variations);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn em_tracks_the_size_and_a_stated_length_does_not() {
        assert_eq!(LetterSpacing::from("0.05em").resolve(40.0), 2.0);
        assert_eq!(LetterSpacing::from("0.05em").resolve(20.0), 1.0);
        assert_eq!(LetterSpacing::from("1.5pt").resolve(40.0), 1.5);
        // A written length names its unit here as everywhere else, so `1.5` is no tracking rather
        // than one and a half points.
        assert_eq!(LetterSpacing::from("1.5").resolve(20.0), 0.0);
        assert_eq!(LetterSpacing::from(2).resolve(20.0), 2.0);
        // A device unit is one of the two lengths tracking takes, and it keeps what it was: `1.5px`
        // is not `1.5pt`, and which of them applies is decided where the run is shaped.
        assert_eq!(LetterSpacing::from("1.5px"), LetterSpacing::device(1.5));
        assert_eq!(LetterSpacing::from("1.5pt"), LetterSpacing::points(1.5));
    }

    #[test]
    fn a_tracking_gap_that_states_nothing_is_zero() {
        assert_eq!(LetterSpacing::from("wide").resolve(16.0), 0.0);
        assert_eq!(LetterSpacing::Em(f32::NAN).resolve(16.0), 0.0);
        // A size that cannot multiply still resolves against the shaper's own default.
        assert_eq!(LetterSpacing::Em(0.5).resolve(0.0), 7.0);
    }

    #[test]
    fn the_axis_list_is_tag_and_value_pairs() {
        let parsed = Variations::parse("opsz 32, wght 320");
        assert_eq!(parsed.as_slice().len(), 2);
        assert_eq!(parsed.as_slice()[0].tag, *b"opsz");
        assert_eq!(parsed.as_slice()[0].value, 32.0);
        assert_eq!(parsed.as_slice()[1].value, 320.0);
    }

    #[test]
    fn a_token_that_cannot_be_an_axis_is_skipped() {
        // A two-letter tag names no axis, and a missing value leaves nothing to set.
        assert!(Variations::parse("op 32, wght").as_slice().is_empty());
        assert_eq!(Variations::parse("wght: 320").as_slice().len(), 1);
    }
}

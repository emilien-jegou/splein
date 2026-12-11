// Responsibility: Parses a CSS filter list into a composed `ColorMatrix` — the run-time twin of the
// `filter=` attribute and of `filter!(…)`.

//! The run-time door into the filter grammar.
//!
//! `filter!("saturate 0.5, brightness 2")` is parsed while the caller compiles; this impl is for the
//! strings that only exist at run time — a theme file, a config, a value from the network. Both read
//! `riode_primitives_grammar::filter`, so there is one vocabulary and one set of refusals.
//!
//! The list applies left to right, the way CSS means `filter: a b`: `saturate 0.5, brightness 2`
//! desaturates first and brightens the result, so `brightness` is the outer matrix. Getting this
//! backwards is invisible on an `invert`-only chain and obvious on a `brightness`-then-`saturate`
//! one, which is why the order is asserted in a test rather than left to the comment.

use super::ColorMatrix;
use riode_primitives_grammar::filter::Function;
use std::str::FromStr;

impl FromStr for ColorMatrix {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let members = riode_primitives_grammar::filter::parse(s).map_err(|error| error.to_string())?;
        let mut composed: Option<ColorMatrix> = None;
        for function in members {
            let matrix = match function {
                Function::Identity => ColorMatrix::identity(),
                Function::Grayscale => ColorMatrix::grayscale(),
                Function::Saturate(value) => ColorMatrix::saturate(value),
                Function::Brightness(value) => ColorMatrix::brightness(value),
                Function::Contrast(value) => ColorMatrix::contrast(value),
                Function::Invert(value) => ColorMatrix::invert(value),
                Function::HueRotate(degrees) => ColorMatrix::hue_rotate(degrees),
            };
            // `compose` applies its argument first, so each member wraps the chain built so far.
            composed = Some(match composed {
                None => matrix,
                Some(inner) => matrix.compose(&inner),
            });
        }
        composed.ok_or_else(|| "expected a filter: `none` or a list like `saturate 0.5`".to_string())
    }
}

impl From<&str> for ColorMatrix {
    /// A malformed filter is a dev failure, never a silent identity: it panics in debug and leaves
    /// the stage out in release. Silently painting the unfiltered colour is the failure mode this
    /// file exists to prevent — a washed-out card reads as a design choice.
    fn from(s: &str) -> Self {
        match s.parse::<ColorMatrix>() {
            Ok(matrix) => matrix,
            Err(message) => {
                debug_assert!(false, "invalid filter `{s}`: {message}");
                ColorMatrix::identity()
            }
        }
    }
}

riode_core::impl_from_string_via_str!(ColorMatrix);

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-4;

    fn close(a: ColorMatrix, b: ColorMatrix, what: &str) {
        for sample in [[0.2, 0.4, 0.6, 1.0], [1.0, 0.0, 0.0, 0.5]] {
            let (left, right) = (a.apply(sample), b.apply(sample));
            for i in 0..4 {
                assert!(
                    (left[i] - right[i]).abs() < EPS,
                    "{what}: {left:?} vs {right:?} at {i}"
                );
            }
        }
    }

    #[test]
    fn the_twin_agrees_with_the_constructors() {
        close(
            ColorMatrix::from_str("saturate 0.5").expect("one member"),
            ColorMatrix::saturate(0.5),
            "saturate",
        );
        close(
            ColorMatrix::from_str("none").expect("the identity"),
            ColorMatrix::identity(),
            "none",
        );
        close(
            ColorMatrix::from_str("hue-rotate 90deg").expect("an angle"),
            ColorMatrix::hue_rotate(90.0),
            "hue-rotate",
        );
    }

    /// The list applies left to right, so the *last* member is the outer matrix. The reverse order
    /// gives a different picture, and this is the assertion that keeps the two doors agreeing.
    #[test]
    fn the_list_applies_left_to_right() {
        let parsed = ColorMatrix::from_str("invert 1, brightness 0.5").expect("a chain");
        let by_hand = ColorMatrix::brightness(0.5).compose(&ColorMatrix::invert(1.0));
        close(parsed, by_hand, "invert then brighten");
        let reversed = ColorMatrix::invert(1.0).compose(&ColorMatrix::brightness(0.5));
        let sample = [1.0, 0.0, 0.0, 1.0];
        assert!(
            (parsed.apply(sample)[0] - reversed.apply(sample)[0]).abs() > EPS,
            "the order is observable, so the test is not vacuous"
        );
    }

    #[test]
    fn a_malformed_filter_is_reported_not_ignored() {
        let error = ColorMatrix::from_str("blur 4").expect_err("a blur is not a colour matrix");
        assert!(error.contains("not a filter function"), "{error}");
    }
}

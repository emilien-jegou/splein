mod imports {
    pub(super) use crate::foundation::uniform::write_lanes;
}

pub mod rounded_rect;
pub mod squircle;

pub use rounded_rect::{RoundedRect, ROUNDED_RECT_WGSL};
pub use squircle::{Squircle, SQUIRCLE_WGSL};

// Ergonomic builder aliases: Shape::rounded(r), Shape::squircle(r), Shape::rect(), etc.
pub struct Shape;

#[bon::bon]
impl Shape {
    pub fn rect() -> riode_core::foundation::ShapeContainer {
        riode_core::foundation::ShapeContainer::new(RoundedRect::rect())
    }

    pub fn rounded(r: f32) -> riode_core::foundation::ShapeContainer {
        riode_core::foundation::ShapeContainer::new(RoundedRect::rounded(r))
    }

    #[builder]
    pub fn corners(tl: f32, tr: f32, br: f32, bl: f32) -> riode_core::foundation::ShapeContainer {
        riode_core::foundation::ShapeContainer::new(
            RoundedRect::corners()
                .tl(tl)
                .tr(tr)
                .br(br)
                .bl(bl)
                .call(),
        )
    }

    /// Standard iOS-style squircle (superellipse corner with exponent $n = 4.0$).
    pub fn squircle(r: f32) -> riode_core::foundation::ShapeContainer {
        riode_core::foundation::ShapeContainer::new(Squircle::new(r))
    }

    /// Squircle with parametric exponent $n$ (2.0 = circle, 4.0 = classic squircle, 5.0+ = flatter sides).
    pub fn superellipse(r: f32, exponent: f32) -> riode_core::foundation::ShapeContainer {
        riode_core::foundation::ShapeContainer::new(Squircle::with_exponent(r, exponent))
    }

    /// The `shape=` grammar, read as a value — the twin of `shape="…"` and of `shape!`.
    ///
    /// The parser is `riode_grammar::geometry`'s, so the words, the `px` suffix and the squircle
    /// exponent's default are one answer for both doors. It is an inherent function rather than
    /// `FromStr` because the value it returns — `ShapeContainer` — is `riode-core`'s type and this
    /// crate owns the passes, so the parse has to happen here: an `impl FromStr for ShapeContainer`
    /// in core could not name `RoundedRect`.
    ///
    /// A malformed shape is a dev failure, never a silent rectangle: it panics in debug and draws
    /// the box unclipped in release. The loud half is the point — a clip that vanished reads as a
    /// layout bug.
    pub fn parse(input: &str) -> riode_core::foundation::ShapeContainer {
        match Self::try_parse(input) {
            Ok(container) => container,
            Err(message) => {
                debug_assert!(false, "invalid shape `{input}`: {message}");
                Self::rect()
            }
        }
    }

    /// The same parse, answering instead of asserting.
    ///
    /// The two doors differ only in what a bad string does. `parse` is the checked path — the
    /// attribute already refused the literal while compiling — so a failure there is a dev bug and
    /// says so loudly. This one is for a *live* value: a `{hole}` in `shape="…"` re-reads its text
    /// every time the signal changes, and a value that stops parsing should fall back to the box's
    /// own outline rather than assert in the middle of a frame.
    pub fn try_parse(input: &str) -> Result<riode_core::foundation::ShapeContainer, String> {
        Ok(match riode_grammar::geometry::parse_shape(input) {
            Ok(riode_grammar::geometry::Shape::Rect) => Self::rect(),
            Ok(riode_grammar::geometry::Shape::Rounded(radii)) => {
                match radii.iter().all(|radius| *radius == radii[0]) {
                    true => Self::rounded(radii[0]),
                    false => Self::corners()
                        .tl(radii[0])
                        .tr(radii[1])
                        .br(radii[2])
                        .bl(radii[3])
                        .call(),
                }
            }
            Ok(riode_grammar::geometry::Shape::Squircle { radius, exponent }) => {
                let classic = riode_grammar::geometry::SQUIRCLE_EXPONENT;
                match (exponent - classic).abs() < f32::EPSILON {
                    true => Self::squircle(radius),
                    false => Self::superellipse(radius, exponent),
                }
            }
            Err(error) => return Err(error.to_string()),
        })
    }
}

#[cfg(test)]
mod shape_grammar_tests {
    use super::*;

    /// The twin and the constructor form build the same pass list, so a shape declared in a theme
    /// file is the shape the attribute would have drawn.
    #[test]
    fn the_twin_agrees_with_the_constructors() {
        let passes = |container: riode_core::foundation::ShapeContainer| container.passes.len();
        assert_eq!(
            passes(Shape::parse("rounded 8pt")),
            passes(Shape::rounded(8.0))
        );
        assert_eq!(
            passes(Shape::parse("squircle 12pt")),
            passes(Shape::squircle(12.0))
        );
        assert_eq!(
            passes(Shape::parse("squircle 12pt 5")),
            passes(Shape::superellipse(12.0, 5.0))
        );
        // A radius written in a string states its unit; the constructor does not have to.
        assert!(Shape::try_parse("rounded 8").is_err());
        // `rect` still carries one pass — the rectangle the clip reads — so it is compared to the
        // constructor, not to zero.
        assert_eq!(passes(Shape::parse("rect")), passes(Shape::rect()));
    }
}

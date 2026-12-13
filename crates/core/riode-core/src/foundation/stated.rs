// Responsibility: A stated dimension and the unit it was stated in — the one door that decides whether
// a number is layout (`pt`) or paint (`px`).

use super::units::Px;

/// The unit a length was written in, kept instead of thrown away.
///
/// Two units, and the difference is not a scale factor: `pt` is a **layout** unit, the space boxes are
/// arranged in, and it is the same number on every display. `px` is a **device** unit, one pixel of the
/// surface, and it is therefore only meaningful for things that are painted rather than laid out — a
/// stroke, a rule, a focus ring's edge. A `px` on a width would make a box's size a function of the
/// display, so [`Measure::layout`] refuses it rather than converting it.
///
/// Resolution needs one number, the device scale factor: `1px` is `1 / dsf` pt, which is what makes a
/// one-pixel rule one pixel at every scale. It deliberately does *not* need the supersample dial, so
/// nothing about a layout changes when that dial turns.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Measure {
    /// A layout unit: unchanged by the display.
    Points(Px),
    /// A device unit: one surface pixel.
    Pixels(Px),
}

/// What a bare number means, which is the property's own answer rather than the type's.
///
/// A `w=8` is a layout length and a `stroke=1` is one pixel, so the parser cannot decide alone and the
/// caller states its kind. Two variants rather than a bool because the two call sites read differently
/// at the point they appear, and `parse("8")` with no argument would be the guess this whole file exists
/// to avoid.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Bare {
    /// The property is laid out, so a bare number is `pt`.
    Layout,
    /// The property is painted, so a bare number is `px`.
    Paint,
}

/// Why a stated dimension was rejected.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MeasureError {
    /// The number was not a finite, non-negative length.
    NotALength,
    /// The suffix was neither `pt` nor `px`.
    UnknownUnit,
    /// A device unit on a property that is laid out.
    DeviceUnitOnLayout,
}

impl Measure {
    /// No length at all.
    pub const ZERO: Self = Self::Points(Px::ZERO);

    /// Reads a value the way a property's value grammar does: a bare number takes `bare`, a `pt` or
    /// `px` suffix overrides it.
    ///
    /// The suffix is only ever *after* a number, which is what keeps the unit names free for the
    /// properties that already use them — `px=8` is horizontal padding and `p="8px"` is a value, and a
    /// reader never has to disambiguate. One string may carry both kinds (`p="12pt 8px"`), which is the
    /// case that proves the rule.
    pub fn parse(value: &str, bare: Bare) -> Result<Self, MeasureError> {
        let text = value.trim();
        let (number, unit) = split_unit(text);
        let number: f32 = number.parse().map_err(|_| MeasureError::NotALength)?;
        let length = Px::new(number).ok_or(MeasureError::NotALength)?;
        match unit {
            "" => Ok(match bare {
                Bare::Layout => Self::Points(length),
                Bare::Paint => Self::Pixels(length),
            }),
            "pt" => Ok(Self::Points(length)),
            "px" => Ok(Self::Pixels(length)),
            _ => Err(MeasureError::UnknownUnit),
        }
    }

    /// The value in the layout's own space, for a property that is arranged rather than painted.
    ///
    /// `None` for a device unit: this is the refusal the model rests on, and the caller reports it
    /// naming the property rather than silently converting, because `w="8px"` is a question about the
    /// display asked in a place that is authored once per viewport.
    pub fn layout(self) -> Option<Px> {
        match self {
            Self::Points(points) => Some(points),
            Self::Pixels(_) => None,
        }
    }

    /// The value in layout points, resolving a device unit against `dsf`.
    ///
    /// The paint path's question, and the only place the scale factor is consulted. A `dsf` that is not
    /// a positive finite number resolves as `1.0` rather than as a division by zero, which is the same
    /// fallback the engine applies to a surface that reports nonsense.
    pub fn points(self, dsf: f32) -> f32 {
        let scale = if dsf.is_finite() && dsf > 0.0 { dsf } else { 1.0 };
        match self {
            Self::Points(points) => points.get(),
            Self::Pixels(pixels) => pixels.get() / scale,
        }
    }

    /// The value in surface pixels, resolving a layout unit against `dsf`.
    ///
    /// One surface pixel is `1 / dsf` pt, so a `1px` rule is exactly one pixel of the surface and a
    /// `1pt` rule is one pixel at `@1x` and one and a half at `@1.5`. Neither is snapped here; aligning
    /// what is painted to the device grid is the sink's job, and it happens after this.
    pub fn pixels(self, dsf: f32) -> f32 {
        let scale = if dsf.is_finite() && dsf > 0.0 { dsf } else { 1.0 };
        match self {
            Self::Points(points) => points.get() * scale,
            Self::Pixels(pixels) => pixels.get(),
        }
    }

    /// Whether this dimension is a device unit.
    pub fn is_device(self) -> bool {
        matches!(self, Self::Pixels(_))
    }
}

/// Splits `"12px"` into `("12", "px")` without a regex, keeping the suffix case-sensitive.
///
/// A leading sign is part of the number so a negative length reaches [`Px::new`] and is refused there,
/// where the message can name the real problem, instead of becoming an `UnknownUnit` here. Any other
/// tail is a unit the format does not have — `8%` and `8em` both land on [`MeasureError::UnknownUnit`],
/// which is a truer sentence than "that is not a number" about a string that plainly starts with one.
fn split_unit(text: &str) -> (&str, &str) {
    let split = text
        .find(|character: char| !matches!(character, '0'..='9' | '.' | '-' | '+'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    (number.trim(), unit.trim())
}

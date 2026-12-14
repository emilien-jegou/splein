// Responsibility: The length grammar — a number and the unit it was written in, and the two
// resolutions that are deliberately not the same division.

//! `pt` is a **layout** unit and `px` is a **device** unit, and the difference is not a scale factor.
//!
//! A layout unit is the space boxes are arranged in: `16pt` is sixteen points on every display, and a
//! view that states it is authored once. A device unit is one pixel of the surface, so it is only
//! meaningful for something *painted* — a stroke, a rule, a focus ring's edge — and it is resolved
//! late, against the scale the surface reports.
//!
//! That asymmetry is the whole model, and it is why a bare number cannot have one meaning: `w=8` is a
//! layout length and `stroke=1` is one pixel. [`Bare`] is the caller stating which, because the parser
//! cannot know and a default would be the guess this module exists to remove.
//!
//! A bare number is a *short form of the attribute*: `gap=8`, `w=240`, `stroke=1`. Written **inside a
//! string**, a length always states its unit (`"8pt"`, `"12px 0"`, `"240pt"`) — the string is the form
//! a reader meets out of context, and `"8"` there would be a number whose unit is a fact about the
//! property. There is no exemption: a size and a track state `pt` exactly as a padding does, because
//! an allocation is space the layout is arranged in too.
//!
//! A device unit on a laid-out property is **refused**, never converted: see [`layout`].
//!
//! Resolution needs one number, the device scale factor — `1px` is `1 / dsf` points — and not the
//! supersample dial, so turning that dial cannot invalidate a layout.

use super::error::{Error, Result};
use super::Finite;

/// `Result` here is the grammar's own, which carries no error type: a length's refusals are a closed
/// set, and the door at the bottom of this module is what turns one into a sentence.
type Parsed<T> = core::result::Result<T, MeasureError>;

/// The unit a length was written in, kept instead of thrown away.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Measure {
    /// A layout unit: unchanged by the display.
    Points(Finite),
    /// A device unit: one surface pixel.
    Pixels(Finite),
}

/// What a bare number means inside a string, which is the property's own answer rather than the
/// type's.
///
/// Two answers, because there are two kinds of property and no third:
///
/// - a **laid-out** value states its unit — `"8"` is refused, `"8pt"` is a length. That covers a
///   distance (`p`, `gap`), a size (`w`, `clamp`'s bound) and a track alike: all three are space the
///   layout is arranged in, and none of them is what the string's reader can guess.
/// - a **painted** value is resolved against the surface, so a bare number is one device pixel and
///   `"1"`, `"1px"` and `"1pt"` are three different hairlines.
///
/// Variants rather than a bool, because `parse("8")` with no argument would be exactly the guess this
/// module avoids. The unquoted spelling (`gap=8`, `w=240`) is the short form and keeps the property's
/// own unit, so nothing is lost — see [`refusal`]'s `NoUnit` sentence.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Bare {
    /// The property is laid out: a written length must state its unit, `"8"` is refused.
    Stated,
    /// The property is painted, so a bare number is `px`.
    Pixels,
}

/// Why a stated dimension was rejected.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MeasureError {
    /// The number was not a finite, non-negative length.
    NotALength,
    /// The number stated no unit, and this property requires one.
    NoUnit,
    /// The suffix was neither `pt` nor `px`.
    UnknownUnit,
    /// A device unit on a property that is laid out.
    DeviceUnitOnLayout,
}

/// A computed number of points.
///
/// The door for a payload that holds a length the author did not spell — a theme's width, a computed
/// inset. It is *points* because that is what a computed number always was, and a device unit cannot
/// be computed: it is a spelling, not a value. A non-finite number is no length at all, which is the
/// same answer [`Measure::parse`] gives it.
impl From<f32> for Measure {
    fn from(points: f32) -> Self {
        Self::Points(Finite::new(points).unwrap_or(Finite::constant(0.0)))
    }
}

impl Measure {
    /// No length at all.
    pub const ZERO: Self = Self::Points(Finite::constant(0.0));

    /// Reads a value the way a property's value grammar does: a value with no unit takes `bare`, and
    /// a `pt` or `px` suffix overrides it.
    ///
    /// The suffix is only ever *after* a number, which is what keeps the unit names free for the
    /// properties that already use them — `px=8` is horizontal padding and `p="8px"` is a value, and a
    /// reader never has to disambiguate. One string may carry both kinds (`p="12pt 8px"`), which is
    /// the case that proves the rule.
    pub fn parse(value: &str, bare: Bare) -> Parsed<Self> {
        let text = value.trim();
        let (number, unit) = split_unit(text);
        let number: f32 = number.parse().map_err(|_| MeasureError::NotALength)?;
        // A spelling is finite; whether it may be *negative* is the property's rule, not the unit's.
        // `-8` is an offset in a `Place` and a nonsense width, and this module has no property to ask,
        // so the sign is carried and the door that consumes the length decides.
        let length = Finite::new(number).ok_or(MeasureError::NotALength)?;
        match unit {
            "" => Ok(match bare {
                Bare::Stated => return Err(MeasureError::NoUnit),
                Bare::Pixels => Self::Pixels(length),
            }),
            "pt" => Ok(Self::Points(length)),
            "px" => Ok(Self::Pixels(length)),
            _ => Err(MeasureError::UnknownUnit),
        }
    }

    /// The value in the layout's own space, for a property that is arranged rather than painted.
    ///
    /// `None` for a device unit: this is the refusal the model rests on, and the caller reports it
    /// naming the property rather than silently converting.
    pub fn laid_out(self) -> Option<Finite> {
        match self {
            Self::Points(points) => Some(points),
            Self::Pixels(_) => None,
        }
    }

    /// The value in layout points, resolving a device unit against `dsf`.
    ///
    /// A `dsf` that is not a positive finite number resolves as `1.0` rather than as a division by
    /// zero, which is the same fallback the engine applies to a surface that reports nonsense.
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
    /// `1pt` rule is one pixel at `@1x` and one and a half at `@1.5`. Nothing is snapped here;
    /// aligning what is painted to the device grid happens after this, at the sink.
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

/// A laid-out length in points, or the unit-level reason it is not one.
///
/// The one rule every arranged property shares: a written length states its unit, and a device unit is
/// refused *here*, before the grammar sees it, because the property is arranged rather than painted.
/// A grammar that has its own sentence about what a length is in its vocabulary passes its wording to
/// [`refusal`]; it does not get a say in the rule.
pub fn arranged(token: &str) -> core::result::Result<f32, MeasureError> {
    match Measure::parse(token, Bare::Stated)? {
        Measure::Points(points) => Ok(points.get()),
        Measure::Pixels(_) => Err(MeasureError::DeviceUnitOnLayout),
    }
}

/// A laid-out length in points, or the unit-level reason it is not one.
///
/// The door for a grammar that has its own sentence about what a length *is* in its vocabulary — `a
/// track`, `a shadow offset` — and therefore cannot use [`layout`]'s generic wording. What it does
/// not get a say in is the two rules: a written length states its unit, and a device unit is refused
/// here, before the grammar sees it, because these properties are arranged rather than painted.
pub fn laid_out(token: &str) -> core::result::Result<f32, MeasureError> {
    arranged(token)
}

/// The sentence a length refusal becomes, in the author's words.
///
/// One spelling so that every grammar refusing a device unit says the same thing — a reader who
/// meets this message once has met it everywhere.
pub fn refusal(error: MeasureError, token: &str, what: &str) -> Error {
    let token = token.trim();
    match error {
        MeasureError::NotALength => Error::new(
            0,
            format!("`{token}` is not {what}: expected a number, e.g. `8pt`"),
        ),
        MeasureError::NoUnit => Error::new(
            0,
            format!(
                "`{token}` states no unit, and a length written in a string always names one: \
                 write `{token}pt` (`{token}px` where the property is painted). The unquoted \
                 spelling states the property's own unit already, so `{token}` there needs nothing"
            ),
        ),
        MeasureError::UnknownUnit => Error::new(
            0,
            format!(
                "`{token}` is not {what}: the units are `pt` (points, laid out) and `px` (device \
                 pixels, painted)"
            ),
        ),
        MeasureError::DeviceUnitOnLayout => Error::new(
            0,
            format!(
                "`{token}` is a device unit and {what} is laid out: write it in `pt` (`8pt`), \
                 because a size here would follow the display. `px` belongs to what is painted, \
                 such as a stroke's width"
            ),
        ),
    }
}

/// One token as a spacing side: points, device pixels, or a share of the containing block.
///
/// The door for a property whose resolved size depends on the box that contains it — a padding, a
/// margin — and the three units are one function because `p="10pt 1px 5%"` is one declaration.
///
/// A share is not an unresolved distance: it is a different kind of answer, and the type it produces
/// says so. `px` is a device unit here on purpose — the owner's rule is that every unit is legal on
/// every property, and a spacing resolves it at the same boundary every other arranged length does.
pub fn share(token: &str, what: &str) -> Result<super::box_spacing::Side> {
    let text = token.trim();
    if let Some(ratio) = text.strip_suffix('%') {
        let ratio: f32 = ratio
            .trim()
            .parse()
            .map_err(|_| refusal(MeasureError::NotALength, text, what))?;
        if !ratio.is_finite() {
            return Err(refusal(MeasureError::NotALength, text, what));
        }
        return Ok(super::box_spacing::Side::Percent(ratio / 100.0));
    }
    // `parse` with `Bare::Stated` requires a unit and accepts either one; a *bare* number is refused
    // there, which is the rule for a length written in a string.
    match Measure::parse(text, Bare::Stated).map_err(|error| refusal(error, text, what))? {
        Measure::Points(points) => Ok(super::box_spacing::Side::Points(points.get())),
        Measure::Pixels(pixels) => Ok(super::box_spacing::Side::Pixels(pixels.get())),
    }
}

/// One token as a length, as a value grammar reads it, with a sentence when it is not one.
///
/// `what` names the thing in the author's words (`a width`, `a padding`) so the message can say which
/// property was wrong without this module knowing any property's name.
pub fn parse(token: &str, bare: Bare, what: &str) -> Result<Measure> {
    Measure::parse(token, bare).map_err(|error| refusal(error, token, what))
}

/// A laid-out length in points — the door every layout grammar reads through.
///
/// This is the one place the model says **no**: `w="8px"` would make a box's size a function of the
/// display, and the layout is authored once per viewport. The refusal names the fix rather than
/// converting silently, because a converted `8px` is a box that is wrong on exactly the machines its
/// author owns.
pub fn layout(token: &str, what: &str) -> Result<f32> {
    laid_out(token).map_err(|error| refusal(error, token, what))
}

/// Splits `"12px"` into `("12", "px")` without a regex, keeping the suffix case-sensitive.
///
/// A leading sign is part of the number, so a negative length reaches the check above and is refused
/// there, where the message can name the real problem, instead of becoming an `UnknownUnit` here. Any
/// other tail is a unit this grammar does not have — `8%` and `8em` both land on
/// [`MeasureError::UnknownUnit`], which is a truer sentence than "that is not a number" about a string
/// that plainly starts with one.
fn split_unit(text: &str) -> (&str, &str) {
    let split = text
        .find(|character: char| !matches!(character, '0'..='9' | '.' | '-' | '+'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    (number.trim(), unit.trim())
}

#[cfg(test)]
#[path = "length_tests.rs"]
mod tests;

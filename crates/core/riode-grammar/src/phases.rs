// Responsibility: The presence-phase grammar — `exit=`/`enter=` — parsed once into a `Spec` that
// the proc macro validates against and core renders as an `ExitDeclaration`.

//! Where a node goes when it leaves, and how it gets there.
//!
//! The vocabulary is `name value` pairs plus two timing words:
//!
//! ```text
//! exit="opacity 0 y -20 ease 0.15 out stagger 0.04"
//! ```
//!
//! - `opacity <0..1>`, `x <px>`, `y <px>`, `scale <factor>` — the final value
//!   of one axis. `scale` is the factor the box is drawn at, about its own
//!   centre; `0.9` is a card that pops in slightly small, `1.04` one that
//!   settles from a touch too big.
//! - `ease <secs> [curve]` — this phase's own duration, overriding the
//!   element's `transition=`; the curve is `linear`, `in`, `out` or `inout`
//!   and defaults to `linear`.
//! - `stagger <secs>` — a per-child delay the engine applies by child index.
//!
//! A declaration that targets nothing is not a declaration: `exit=""`,
//! `exit="ease 0.2"` and `exit="nonsense 1"` are all errors. Unknown words and
//! unparseable numbers are errors too — the old parser answered `None` and the
//! node silently did nothing, which is the failure mode this crate exists to
//! remove.

use super::error::{Error, Result};
use super::{text, Finite};
use super::transition::Ease;

/// The curves the `ease` word accepts, and the CSS ease each one means.
///
/// Deliberately four: the phase grammar is a short declaration, not the whole
/// transition vocabulary — `ease 0.2` already covers what a presence phase
/// needs, and `ease 0.2 out` is the only refinement authors reach for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Constant rate.
    Linear,
    /// Slow start.
    In,
    /// Slow end — the default shape a leave wants.
    Out,
    /// Slow at both ends.
    InOut,
}

impl Curve {
    /// The accepted words, for an error message.
    pub const VOCABULARY: &'static str = "`linear`, `in`, `out` or `inout`";

    /// A curve from its word, case-insensitive.
    pub fn parse(word: &str) -> Option<Self> {
        match text::normalize(word).as_str() {
            "linear" => Some(Self::Linear),
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            "inout" => Some(Self::InOut),
            _ => None,
        }
    }

    /// The transition curve this phase word means.
    pub fn ease(self) -> Ease {
        match self {
            Self::Linear => Ease::Linear,
            Self::In => Ease::InCubic,
            Self::Out => Ease::OutCubic,
            Self::InOut => Ease::InOutCubic,
        }
    }
}

/// Where each exitable axis lands, as the grammar writes it. `None` leaves that
/// axis alone.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Targets {
    /// Final alpha, clamped to `0.0..=1.0`.
    pub opacity: Option<Finite>,
    /// Final x offset in logical px, relative to where the node sat.
    pub x: Option<Finite>,
    /// Final y offset in logical px, relative to where the node sat.
    pub y: Option<Finite>,
    /// Final draw scale about the box's own centre. `None` — or `Some(1.0)` —
    /// leaves the size alone.
    pub scale: Option<Finite>,
}

impl Targets {
    /// Whether the declaration targets anything at all.
    pub fn is_empty(&self) -> bool {
        self.opacity.is_none() && self.x.is_none() && self.y.is_none() && self.scale.is_none()
    }
}

/// A parsed phase declaration.
///
/// The phase's *transition* is not part of the spec: it is the element's own
/// `transition=` (or the phase's default) resolved when the element is built,
/// which is a fact of the element, not of this string.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Spec {
    /// The axes the phase drives.
    pub targets: Targets,
    /// The phase's own duration and curve, from `ease <secs> [curve]`.
    pub ease: Option<(Finite, Curve)>,
    /// Per-child delay in seconds, from `stagger <secs>`.
    pub stagger: Option<Finite>,
}

/// The words that are not axes.
const TIMING: [&str; 2] = ["ease", "stagger"];

/// The axis words, for an error message.
const AXES: [&str; 4] = ["`opacity`", "`x`", "`y`", "`scale`"];

/// Parses one phase declaration.
///
/// Whitespace separated, so a token is a word and the next token is its
/// argument; the two timing words are recognised first because their argument
/// is optional-ish (`ease` takes one or two).
pub fn parse(input: &str) -> Result<Spec> {
    let tokens = text::tokens(input, &[]);
    let mut spec = Spec {
        targets: Targets::default(),
        ease: None,
        stagger: None,
    };
    let mut at = 0;
    while at < tokens.len() {
        let (offset, word) = tokens[at];
        let normalized = text::normalize(word);
        at += 1;
        match normalized.as_str() {
            "ease" => {
                let (arg_offset, arg) = tokens
                    .get(at)
                    .copied()
                    .ok_or_else(|| Error::new(offset, "`ease` needs a duration, e.g. `ease 0.2`"))?;
                at += 1;
                let secs = text::seconds(arg).ok_or_else(|| {
                    Error::new(arg_offset, format!("`{arg}` is not a duration"))
                })?;
                // A zero-length phase is not a glide, and the engine's own
                // builder refuses nothing — so the grammar is where `ease 0`
                // becomes the smallest real duration.
                let secs = secs.at_least(f32::EPSILON);
                // An optional curve follows, but only if it *is* a curve: a
                // bare `ease 0.2 out y 20` must not eat the axis word.
                let mut curve = Curve::Linear;
                if let Some((_, next)) = tokens.get(at) {
                    if let Some(parsed) = Curve::parse(next) {
                        curve = parsed;
                        at += 1;
                    }
                }
                spec.ease = Some((secs, curve));
            }
            "stagger" => {
                let (arg_offset, arg) = tokens.get(at).copied().ok_or_else(|| {
                    Error::new(offset, "`stagger` needs a duration, e.g. `stagger 0.04`")
                })?;
                at += 1;
                // A duration, not a bare number: `nan` and `inf` are refused by
                // the type, and a negative delay is refused here because it is
                // the one order the engine cannot apply by child index.
                let secs = text::seconds(arg)
                    .ok_or_else(|| Error::new(arg_offset, format!("`{arg}` is not a duration")))?;
                if secs < 0.0 {
                    return Err(Error::new(arg_offset, "`stagger` cannot be negative"));
                }
                spec.stagger = Some(secs);
            }
            axis => {
                let (arg_offset, arg) = tokens.get(at).copied().ok_or_else(|| {
                    Error::new(offset, format!("`{axis}` needs a value, e.g. `{axis} 0`"))
                })?;
                at += 1;
                let value = text::number(arg)
                    .ok_or_else(|| Error::new(arg_offset, format!("`{arg}` is not a number")))?;
                match axis {
                    "opacity" => spec.targets.opacity = Some(value.clamp(0.0, 1.0)),
                    "x" => spec.targets.x = Some(value),
                    "y" => spec.targets.y = Some(value),
                    "scale" => {
                        // A factor of zero or less collapses the box to nothing
                        // and then through itself: no author means that, and the
                        // renderer would draw a degenerate quad instead of
                        // saying so.
                        if value <= 0.0 {
                            return Err(Error::new(
                                arg_offset,
                                format!("`scale {value}` is not a draw size: expected a factor above 0, e.g. `scale 0.9`"),
                            ));
                        }
                        spec.targets.scale = Some(value);
                    }
                    _ => {
                        return Err(Error::new(
                            offset,
                            format!(
                                "`{word}` is not a phase axis: expected {} or a timing word ({})",
                                AXES.join(", "),
                                TIMING.join(", ")
                            ),
                        ))
                    }
                }
            }
        }
    }
    if spec.targets.is_empty() {
        return Err(Error::new(
            0,
            "the declaration targets nothing: write at least one of `opacity`, `x`, `y`, `scale`",
        ));
    }
    Ok(spec)
}

/// The same words, read as a *scrubbed* declaration (`from=`).
///
/// `from=` is the enter's twin with the clock replaced by scroll position, so the two timing words
/// have nothing left to time: `ease 0.2` would name a duration the band overrules, and `stagger`
/// a per-child delay no child ever waits out. Refused rather than ignored, because a declaration
/// that reads as if it did something and does nothing is the failure mode this crate exists to
/// remove.
///
/// One rule, two readers: the proc macro refuses the literal while compiling, and
/// `ScrollTimeline::parse` refuses the same words at run time.
pub fn parse_scrubbed(input: &str) -> Result<Targets> {
    let spec = parse(input)?;
    if let Some((secs, _)) = spec.ease {
        return Err(Error::new(
            0,
            format!("`ease {secs}` has nothing to time here: the scroll position is the timing"),
        ));
    }
    if let Some(secs) = spec.stagger {
        return Err(Error::new(
            0,
            format!("`stagger {secs}` has nothing to stagger here: the scroll position drives it"),
        ));
    }
    Ok(spec.targets)
}

#[cfg(test)]
#[path = "phases_tests.rs"]
mod tests;

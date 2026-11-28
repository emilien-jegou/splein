// Responsibility: Names the classes of input a paint chain's output depends on, so a cache
// re-checks exactly those and nothing guesses on its behalf.

use super::pass::Pass;
use std::fmt;
use std::sync::Arc;

/// What can invalidate the pixels a chain produced, as names.
///
/// A cross-frame cache has to answer one question — "may I show last frame's pixels?" — and the
/// honest answer is a set of *inputs* to re-check, not a fixed list of comparisons in whichever
/// cache happens to be asking. Today that list lives in the retained-composite cache and is
/// spelled out there; every kind of paint then inherits whatever that cache happened to assume,
/// and a pass that samples something new has no way to say so.
///
/// The set is **derived, never authored**: [`Chain::invalidation`] folds it out of what the
/// passes already declare about their [`Needs`](super::Needs) and their blend. A second
/// declaration beside `needs()` would be duplication that can disagree with the first, which is
/// the failure mode this type exists to remove rather than to reproduce.
///
/// [`Chain::invalidation`]: super::Chain::invalidation
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Invalidation(u8);

impl Invalidation {
    /// Nothing can invalidate the output. No chain returns this: a chain always depends on its
    /// own parameters at least.
    pub const NONE: Self = Self(0);
    /// The layer's own content: what its children and its non-composite phases drew.
    pub const CONTENT: Self = Self(1 << 0);
    /// The passes' own uniforms — the parameters a material was authored with.
    pub const PARAMS: Self = Self(1 << 1);
    /// The parent capture: the pixels behind the layer, as sampled by the chain.
    pub const CAPTURE: Self = Self(1 << 2);
    /// The scale its content was rasterised at: glyph atlases and sampling density both move
    /// with it, so the same content at another scale is not the same pixels.
    pub const SCALE: Self = Self(1 << 3);

    /// Every class there is, for a cache that wants to be conservative.
    pub const EVERYTHING: Self = Self(0b1111);

    /// The classes whose invalidation a *chain that does not sample outward* still has: its own
    /// content, its parameters, and the scale they were evaluated at.
    pub const OWN: Self = Self(0b1011);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Stable bit signature, for keys that store the mask rather than the type.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The names in the mask, in class order. For diagnostics: a failing cache says *what* it
    /// depended on, so the next reader does not have to decode a bitfield.
    pub fn names(self) -> Vec<&'static str> {
        const NAMES: [(Invalidation, &str); 4] = [
            (Invalidation::CONTENT, "content"),
            (Invalidation::PARAMS, "params"),
            (Invalidation::CAPTURE, "capture"),
            (Invalidation::SCALE, "scale"),
        ];
        NAMES
            .iter()
            .filter(|(class, _)| self.contains(*class))
            .map(|(_, name)| *name)
            .collect()
    }
}

impl fmt::Display for Invalidation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.names().join("+"))
    }
}

/// The classes a shared pass vector contributes.
pub fn of_passes(passes: &[Arc<dyn Pass>]) -> Invalidation {
    passes
        .iter()
        .fold(Invalidation::NONE, |acc, pass| acc.union(of_pass(&**pass)))
    }

/// The classes one pass contributes: its parameters always, its content when it reads the
/// layer's own texture, and the capture when it samples the parent or blends against it.
///
/// Free rather than a `Pass` method so that a pass cannot under-report: the answer is read off
/// the same declarations the engine already executes from.
pub fn of_pass(pass: &(impl Pass + ?Sized)) -> Invalidation {
    let needs = pass.needs();
    let mut invalidation = Invalidation::PARAMS;
    if needs.content {
        invalidation = invalidation.union(Invalidation::CONTENT);
    }
    if needs.backdrop.is_some() || !pass.blend_mode().is_normal() {
        invalidation = invalidation.union(Invalidation::CAPTURE);
    }
    invalidation
}

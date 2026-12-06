// Responsibility: The scroll-timeline band — where a box sits in its travel through the viewport,
// and which slice of that travel drives a motion.

//! The geometry half of a scroll-driven motion, with no node and no paint in it.
//!
//! A box travelling through a viewport has one number that matters: how far across it is, `0.0`
//! when its start edge meets the viewport's end edge and `1.0` when its end edge leaves the
//! viewport's start edge. Three phases sit inside that crossing, and their boundaries are
//! derivable from two lengths alone:
//!
//! ```text
//! 0 ──────── entry ──────── a ─────── contain ─────── b ──────── exit ──────── 1
//!   box starts entering      fully in                 starts leaving      fully out
//! ```
//!
//! with `a = height / (viewport + height)` and `b = viewport / (viewport + height)`. A box taller
//! than the viewport never is entirely inside, so `a` and `b` cross and `contain` collapses to the
//! single point where the box fills the viewport.
//!
//! One implementation, two readers: the engine's timeline step and the
//! [`viewport_progress`](crate::dsl::ElementRef::viewport_progress) hook both take their number
//! from [`crossing`], so a scrub declared on an element and a progress read in Rust can never
//! disagree about where the box is.

use riode_grammar::timeline::{Edge, Phase};

/// How far a box has crossed the viewport, `0.0..=1.0`.
///
/// `rect_y` and `rect_h` are the box's position and height in window coordinates — the honest
/// rectangle, which already includes any scrolling ancestor's offset — and `viewport_h` is the
/// height of the window or of the clip the motion is measured against.
pub fn crossing(rect_y: f32, rect_h: f32, viewport_h: f32) -> f32 {
    let span = (viewport_h + rect_h).max(1.0);
    ((viewport_h - rect_y) / span).clamp(0.0, 1.0)
}

/// The slice of a crossing that drives one motion: a `timeline=` declaration, resolved.
///
/// The band is an interval, not a direction: `view exit 100% entry 0%` covers the whole crossing
/// exactly as `view` does, because which edge an author wrote first says nothing about where the
/// motion goes.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TimelineRange {
    /// The edge the motion starts at.
    pub start: Edge,
    /// The edge it reaches its full pose at.
    pub end: Edge,
}

impl TimelineRange {
    /// The whole crossing — the band a declaration that names no phase means.
    pub const FULL: Self = Self {
        start: Edge {
            phase: Phase::Cover,
            percent: Some(0.0),
        },
        end: Edge {
            phase: Phase::Cover,
            percent: Some(100.0),
        },
    };

    /// A range from its parsed declaration.
    pub fn new(spec: riode_grammar::timeline::Spec) -> Self {
        Self {
            start: spec.start,
            end: spec.end,
        }
    }

    /// The `(low, high)` ends of the band along the crossing, for a box of `rect_h` in a
    /// `viewport_h`.
    pub fn band(&self, rect_h: f32, viewport_h: f32) -> (f32, f32) {
        let span = (viewport_h + rect_h).max(1.0);
        let phi = PhaseBounds {
            inside: rect_h / span,
            leaving: viewport_h / span,
        };
        let start = self.start.resolve(phi.phase(self.start.phase), 0.0);
        let end = self.end.resolve(phi.phase(self.end.phase), 100.0);
        (start.min(end), start.max(end))
    }

    /// The motion's fraction at a crossing of `progress`.
    ///
    /// Clamped at both ends, like CSS: past the band the motion holds its last pose, and a band
    /// with no width — a phase that collapsed, an edge written twice — is a step rather than a
    /// division by zero.
    pub fn at(&self, progress: f32, rect_h: f32, viewport_h: f32) -> f32 {
        let (low, high) = self.band(rect_h, viewport_h);
        if high - low <= f32::EPSILON {
            return if progress >= high { 1.0 } else { 0.0 };
        }
        ((progress - low) / (high - low)).clamp(0.0, 1.0)
    }
}

impl Default for TimelineRange {
    fn default() -> Self {
        Self::FULL
    }
}

/// The two phase boundaries of one box, as fractions of its crossing.
#[derive(Copy, Clone, Debug)]
struct PhaseBounds {
    /// Where `entry` ends and `contain` begins.
    inside: f32,
    /// Where `contain` ends and `exit` begins.
    leaving: f32,
}

impl PhaseBounds {
    /// The `(from, to)` bounds of one phase.
    fn phase(self, phase: Phase) -> (f32, f32) {
        match phase {
            Phase::Cover => (0.0, 1.0),
            Phase::Entry => (0.0, self.inside),
            // A box taller than the viewport is never entirely inside it: `inside` is past
            // `leaving`, and the phase is the single point where it fills the viewport.
            Phase::Contain => (self.inside.min(self.leaving), self.leaving),
            Phase::Exit => (self.leaving, 1.0),
        }
    }
}

#[cfg(test)]
#[path = "scroll_range_tests.rs"]
mod tests;
